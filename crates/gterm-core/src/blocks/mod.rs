//! Block tracking: groups terminal output into selectable, copyable blocks.
//!
//! Primary source: OSC 133 lifecycle events emitted by the injected shell
//! integration (invariant #4 in AGENTS.md). Fallback: prompt heuristics for
//! shells without integration.

use crate::grid::Grid;
use crate::style::GitInfo;
use crate::term::TermEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockState {
    Running,
    Finished,
    Failed,
    /// Heuristic blocks have no exit code.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSource {
    Osc,
    Heuristic,
    /// The living interactive SSH session region (D2): opened when the
    /// session starts, closed when it ends, never rerunnable.
    Session,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub id: u64,
    /// The typed command, as shown on the prompt line.
    pub command: String,
    pub exit_code: Option<i32>,
    /// Inclusive absolute line range covered by the block (prompt line .. last
    /// output line).
    pub start_abs: u64,
    pub end_abs: u64,
    /// Snapshot of command + output taken when the block closed. Survives
    /// scrollback eviction.
    pub text: Option<String>,
    /// Lines occupied by the typed command (1, or more when it wrapped).
    pub cmd_lines: u32,
    pub state: BlockState,
    pub source: BlockSource,
    pub git: Option<GitInfo>,
    /// Working directory reported by the shell at the block's prompt.
    pub cwd: Option<String>,
    /// Rerun is offered for exec blocks; an interactive session block is a
    /// living terminal region, not a command that can be replayed (D2/D5).
    pub rerun_enabled: bool,
}

impl Block {
    /// The one copy decision (issue #6): 'Copy output' comes from the
    /// block snapshot when it was retained (invariant #2), else from the
    /// current grid's still-living portion of the block's line range,
    /// skipping the evicted prefix. The `cmd_lines.max(1)` stored command
    /// lines (typed command, wrapped included) never copy. Empty only when
    /// every line of the block is gone — never a panic on partial eviction.
    pub fn copy_output(&self, grid: &Grid) -> String {
        match &self.text {
            Some(t) => Self::split_region(t, self.cmd_lines),
            None => {
                let mut lines: Vec<String> = Vec::new();
                let cmd = self.cmd_lines.max(1) as u64;
                let mut abs = self.start_abs + cmd;
                while abs <= self.end_abs {
                    // Evicted lines (ring dropped them) are skipped, not
                    // fatal — the still-living portion is what copies.
                    if let Some(l) = grid.line(abs) {
                        lines.push(l.text().trim_end().to_string());
                    }
                    abs += 1;
                }
                lines.join("\n")
            }
        }
    }

    /// 'Copy output' when the block carries a stored snapshot: the text
    /// past the first `cmd_lines.max(1)` storage lines. Pure snapshot read.
    pub fn output_from_snapshot(&self) -> String {
        match &self.text {
            Some(t) => Self::split_region(t, self.cmd_lines),
            // No retained region: nothing to serve from the snapshot; the
            // grid-side decision lives in `copy_output`.
            None => String::new(),
        }
    }

    /// Shared region split: drop the first `cmd_lines.max(1)` storage lines
    /// (the typed command, wrapped included) and return the rest.
    fn split_region(text: &str, cmd_lines: u32) -> String {
        let cmd = cmd_lines.max(1) as usize;
        let consumed = text
            .split_inclusive('\n')
            .take(cmd)
            .map(|l| l.len())
            .sum::<usize>();
        let rest = if consumed < text.len() {
            &text[consumed..]
        } else {
            ""
        };
        rest.strip_suffix('\n').unwrap_or(rest).to_string()
    }
}

/// How many lines to look back when the shell integration never emits OSC 133
/// and we must rely on heuristics.
const HEURISTIC_MAX_LINES: u64 = 5000;

pub struct BlockTracker {
    next_id: u64,
    blocks: Vec<Block>,
    /// Current open block, if any.
    open: Option<OpenBlock>,
    /// Last git metadata seen on a prompt start.
    last_git: Option<GitInfo>,
    /// Last cwd metadata seen on a prompt start.
    last_cwd: Option<String>,
    /// Prompt line recorded at the last OSC 133;A dispatch.
    last_prompt_abs: Option<u64>,
    /// Heuristic mode: last prompt-looking line that became a block boundary.
    heuristic_prompt_abs: Option<u64>,
    saw_osc: bool,
    /// Heuristic fallback gate (D2): off while an interactive session owns
    /// the grid. Defaults on so every existing caller brackets as before.
    bracketing_enabled: bool,
    /// Whether a DECSET 1049/47/1047 alternate screen is currently up (S4).
    alt_screen: bool,
}

struct OpenBlock {
    id: u64,
    start_abs: u64,
    command: String,
    /// Grid end of the typed command when the shell hook did not report it
    /// (bare 133;B): cursor position recorded at B dispatch time.
    cmd_end_hint: u64,
    needs_extraction: bool,
    git: Option<GitInfo>,
    cwd: Option<String>,
    source: BlockSource,
}

impl BlockTracker {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            blocks: Vec::new(),
            open: None,
            last_git: None,
            last_cwd: None,
            last_prompt_abs: None,
            heuristic_prompt_abs: None,
            saw_osc: false,
            bracketing_enabled: true,
            alt_screen: false,
        }
    }

    /// Whether the prompt-heuristic fallback may bracket new blocks. OSC 133
    /// blocks are unaffected by this gate (invariant #3).
    pub fn bracketing_enabled(&self) -> bool {
        self.bracketing_enabled
    }

    /// Whether the grid is on an alternate screen right now (vim, htop). The
    /// remote alt-screen arrives through the same session pipe as the local
    /// one (S4) and blocks stay suspended while it is up.
    pub fn alt_screen(&self) -> bool {
        self.alt_screen
    }

    /// Suspend or restore the heuristic fallback. Additive: defaults to true
    /// on `new`. The app disables it while an interactive SSH session is open
    /// so remote prompt-looking output cannot create fake blocks (D2).
    pub fn set_bracketing_enabled(&mut self, enabled: bool) {
        self.bracketing_enabled = enabled;
        if enabled {
            // Resume scanning after the suspended window: the lines that
            // arrived while off are one living region, not heuristic blocks.
            self.heuristic_prompt_abs = None;
        }
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn saw_osc(&self) -> bool {
        self.saw_osc
    }

    /// Id of the currently open block, if any. Callers use it to correlate
    /// external facts (e.g. wall-clock timestamps) with the block that is
    /// being built.
    pub fn open_block_id(&self) -> Option<u64> {
        self.open.as_ref().map(|o| o.id)
    }

    /// First line of the live prompt zone (the idle prompt the user is
    /// typing on), when no block is open. The app renders this region as the
    /// pinned input box.
    pub fn prompt_zone(&self) -> Option<u64> {
        if self.open.is_none() {
            self.last_prompt_abs
        } else {
            None
        }
    }

    /// The id the next block will get; lets callers correlate external
    /// events (e.g. SSH exec) with the block created from them.
    pub fn peek_next_id(&self) -> u64 {
        self.next_id
    }

    /// Feed terminal events plus the grid they were parsed against. Event
    /// positions are recorded at dispatch time inside the parser, so this is
    /// safe to call with batched chunks.
    pub fn on_events(&mut self, events: &[TermEvent], grid: &Grid) {
        for ev in events {
            match ev {
                TermEvent::PromptStart {
                    git,
                    cwd,
                    prompt_abs,
                } => {
                    self.saw_osc = true;
                    self.last_git = git.clone();
                    self.last_cwd = cwd.clone();
                    // A prompt start closes a still-running block (shell
                    // restarted without 133;D, e.g. crash): close as unknown.
                    if let Some(open) = self.open.take() {
                        self.close_block(open, None, *prompt_abs, grid);
                    }
                    self.last_prompt_abs = Some(*prompt_abs);
                }
                TermEvent::CommandStart {
                    cmd,
                    cursor_abs,
                    cursor_col,
                } => {
                    self.saw_osc = true;
                    if self.open.is_none() {
                        self.open = Some(OpenBlock {
                            id: self.next_id,
                            start_abs: self.last_prompt_abs.unwrap_or(*cursor_abs),
                            command: cmd.clone(),
                            cmd_end_hint: if *cursor_col == 0 {
                                cursor_abs.saturating_sub(1)
                            } else {
                                *cursor_abs
                            },
                            needs_extraction: cmd.is_empty(),
                            git: self.last_git.clone(),
                            cwd: self.last_cwd.clone(),
                            source: BlockSource::Osc,
                        });
                        self.next_id += 1;
                    }
                }
                TermEvent::OutputStart => {
                    // Bare 133;B (no command payload): recover the typed
                    // command from the grid using the recorded positions.
                    if let Some(open) = &mut self.open
                        && open.needs_extraction
                    {
                        open.command = Self::typed_command(grid, open.start_abs, open.cmd_end_hint);
                        open.needs_extraction = false;
                    }
                }
                TermEvent::CommandFinished { code, cursor_abs } => {
                    if let Some(open) = self.open.take() {
                        self.close_block(open, Some(*code), *cursor_abs, grid);
                        // The consumed prompt line belongs to the closed
                        // block now; the next 133;A opens a fresh zone.
                        self.last_prompt_abs = None;
                    }
                }
                TermEvent::AltScreen(up) => self.alt_screen = *up,
                TermEvent::Title(_) | TermEvent::Cwd(_) => {}
            }
        }
        // Heuristic pass only when integration is absent and the gate is on.
        if !self.saw_osc && self.bracketing_enabled {
            self.heuristic_pass(grid);
        }
    }

    /// Extract the typed command from the grid between recorded positions.
    /// Used only when the shell hook reports no command payload.
    fn typed_command(grid: &Grid, start_abs: u64, end_abs: u64) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut abs = start_abs;
        while abs <= end_abs {
            let Some(line) = grid.line(abs) else { break };
            let mut s = if abs < end_abs {
                line.text_raw()
            } else {
                line.text()
            };
            let first = parts.is_empty();
            if (first || crate::heuristics::looks_like_prompt(&s))
                && let Some(pos) = crate::heuristics::prompt_marker_pos(&s)
            {
                s = s[pos..].to_string();
            }
            parts.push(s);
            abs += 1;
        }
        parts.join("")
    }

    /// Heuristic-mode command: everything after the prompt marker on that
    /// single line (the cursor is far past it by close time).
    fn heuristic_command(grid: &Grid, line_abs: u64) -> String {
        match grid.line(line_abs) {
            Some(l) => {
                let text = l.text();
                match crate::heuristics::prompt_marker_pos(&text) {
                    Some(pos) => text[pos..].to_string(),
                    None => text,
                }
            }
            None => String::new(),
        }
    }

    /// Opens the single living session block (D2): called when an interactive
    /// session starts, with the prompt line the session was typed on as the
    /// block's start. Returns the block id. Rerun is disabled for it.
    pub fn open_session_block(&mut self, command: &str, grid: &Grid) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let start_abs = self
            .last_prompt_abs
            .unwrap_or_else(|| grid.cursor_abs().saturating_sub(1));
        // Same calibration as CommandStart (INV-004): the hint is the LAST
        // row the typed command occupies, not the blank row below it —
        // otherwise cmd_lines overcounts by one and copy would eat the
        // session's first output line.
        let cursor_abs = grid.cursor_abs();
        let cmd_end_hint = if cursor_abs == start_abs {
            cursor_abs
        } else {
            cursor_abs.saturating_sub(1)
        };
        self.open = Some(OpenBlock {
            id,
            start_abs,
            command: command.to_string(),
            cmd_end_hint,
            needs_extraction: false,
            git: self.last_git.clone(),
            cwd: self.last_cwd.clone(),
            source: BlockSource::Session,
        });
        id
    }

    /// Closes the living session block at the current cursor line (D2): the
    /// session region becomes one copyable block whose text is snapshotted
    /// at close time. No-op when no session block is open.
    pub fn close_session_block(&mut self, grid: &Grid) {
        if let Some(open) = self.open.take()
            && open.source == BlockSource::Session
        {
            let end = grid.cursor_abs().min(grid.last_abs());
            self.close_block(open, None, end, grid);
            self.last_prompt_abs = None;
        }
    }

    /// Close a block. `end_hint` is the absolute line recorded when the
    /// closing event dispatched (133;D or the next 133;A); trailing blank
    /// lines below the real output are trimmed.
    fn close_block(&mut self, open: OpenBlock, exit: Option<i32>, end_hint: u64, grid: &Grid) {
        let mut end = end_hint.min(grid.last_abs());
        while end > open.start_abs && grid.line(end).is_none_or(|l| l.text().trim().is_empty()) {
            end -= 1;
        }
        let start = open.start_abs.min(end);
        let text = grid
            .text_range(start, end)
            .map(|t| t.trim_end_matches('\n').to_string());
        let state = match exit {
            Some(0) => BlockState::Finished,
            Some(_) => BlockState::Failed,
            None => BlockState::Unknown,
        };
        self.blocks.push(Block {
            id: open.id,
            command: open.command,
            exit_code: exit,
            start_abs: start,
            end_abs: end,
            text,
            cmd_lines: ((open.cmd_end_hint.saturating_sub(start) + 1).max(1)) as u32,
            state,
            source: open.source,
            git: open.git,
            cwd: open.cwd,
            rerun_enabled: open.source != BlockSource::Session,
        });
    }

    /// Fallback block bracketing for shells without OSC 133:
    /// when a new prompt-looking line appears, everything from the previous
    /// prompt line up to (not including) this one becomes a block.
    fn heuristic_pass(&mut self, grid: &Grid) {
        let last = grid.last_abs();
        let look_from = self
            .heuristic_prompt_abs
            .map(|p| p + 1)
            .unwrap_or(last.saturating_sub(HEURISTIC_MAX_LINES));
        // Scan only the tail to keep this cheap.
        let scan_start = last.saturating_sub(HEURISTIC_MAX_LINES).max(look_from);
        for abs in scan_start..=last {
            let Some(line) = grid.line(abs) else { continue };
            let text = line.text();
            if !crate::heuristics::looks_like_prompt(&text) {
                continue;
            }
            // New prompt line found at `abs`. Close the previous region.
            if let Some(prev) = self.heuristic_prompt_abs
                && abs > prev
            {
                let open = OpenBlock {
                    id: self.next_id,
                    start_abs: prev,
                    command: Self::heuristic_command(grid, prev),
                    cmd_end_hint: abs - 1,
                    needs_extraction: false,
                    git: None,
                    cwd: None,
                    source: BlockSource::Heuristic,
                };
                self.next_id += 1;
                // The new prompt line belongs to no block yet.
                self.close_heuristic(open, abs - 1, grid);
            }
            self.heuristic_prompt_abs = Some(abs);
        }
    }

    fn close_heuristic(&mut self, open: OpenBlock, end_abs: u64, grid: &Grid) {
        let end = end_abs.min(grid.last_abs());
        let start = open.start_abs.min(end);
        let text = grid
            .text_range(start, end)
            .map(|t| t.trim_end_matches('\n').to_string());
        self.blocks.push(Block {
            id: open.id,
            command: open.command,
            exit_code: None,
            start_abs: start,
            end_abs: end,
            text,
            cmd_lines: 1,
            state: BlockState::Unknown,
            source: BlockSource::Heuristic,
            git: None,
            cwd: None,
            rerun_enabled: true,
        });
    }
}

impl Default for BlockTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
