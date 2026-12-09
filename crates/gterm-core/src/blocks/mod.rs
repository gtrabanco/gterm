//! Block tracking: groups terminal output into selectable, copyable blocks.
//!
//! Primary source: OSC 133 lifecycle events emitted by the injected shell
//! integration (invariant #4 in AGENTS.md). Fallback: prompt heuristics for
//! shells without integration.

use crate::grid::Grid;
use crate::term::TermEvent;
use crate::style::GitInfo;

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
    pub state: BlockState,
    pub source: BlockSource,
    pub git: Option<GitInfo>,
}

impl Block {
    /// Output portion only (everything after the command line).
    pub fn output_text(&self) -> String {
        match &self.text {
            Some(t) => {
                let mut lines = t.lines();
                let first = lines.next().unwrap_or("");
                if first.trim_end() == self.command.trim_end() {
                    lines.collect::<Vec<_>>().join("\n")
                } else {
                    // Command line got wrapped or differs; drop first line anyway.
                    lines.collect::<Vec<_>>().join("\n")
                }
            }
            None => String::new(),
        }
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
    /// Heuristic mode: last prompt-looking line that became a block boundary.
    heuristic_prompt_abs: Option<u64>,
    saw_osc: bool,
}

struct OpenBlock {
    id: u64,
    start_abs: u64,
    command: String,
    git: Option<GitInfo>,
    source: BlockSource,
}

impl BlockTracker {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            blocks: Vec::new(),
            open: None,
            last_git: None,
            heuristic_prompt_abs: None,
            saw_osc: false,
        }
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn saw_osc(&self) -> bool {
        self.saw_osc
    }

    /// The id the next block will get; lets callers correlate external
    /// events (e.g. SSH exec) with the block created from them.
    pub fn peek_next_id(&self) -> u64 {
        self.next_id
    }

    /// Feed terminal events plus the grid state they correspond to. Must be
    /// called with events in order, after the bytes were fed to the `Term`.
    pub fn on_events(&mut self, events: &[TermEvent], grid: &Grid) {
        for ev in events {
            match ev {
                TermEvent::PromptStart(meta) => {
                    self.saw_osc = true;
                    self.last_git = meta.clone();
                    // A prompt start closes any running OSC block (shell
                    // restarted without 133;D, e.g. crash): close as unknown.
                    if let Some(open) = self.open.take() {
                        self.close_block(open, None, grid);
                    }
                    self.heuristic_prompt_abs = Some(grid.cursor_abs());
                }
                TermEvent::CommandStart(_) => {
                    self.saw_osc = true;
                    if self.open.is_none() {
                        self.open = Some(OpenBlock {
                            id: self.next_id,
                            start_abs: self
                                .heuristic_prompt_abs
                                .unwrap_or_else(|| grid.cursor_abs()),
                            command: String::new(),
                            git: self.last_git.clone(),
                            source: BlockSource::Osc,
                        });
                        self.next_id += 1;
                    }
                }
                TermEvent::OutputStart => {
                    // Command text is now fixed on screen: read the prompt
                    // line content from the grid.
                    if let Some(open) = &mut self.open {
                        if open.command.is_empty() {
                            open.command = Self::typed_command(grid, open.start_abs);
                        }
                    }
                }
                TermEvent::CommandFinished(code) => {
                    if let Some(open) = self.open.take() {
                        self.close_block(open, Some(*code), grid);
                    }
                }
                TermEvent::Title(_) | TermEvent::Cwd(_) => {}
            }
        }
        // Heuristic pass only when integration is absent.
        if !self.saw_osc {
            self.heuristic_pass(grid);
        }
    }

    /// Extract the typed command starting on the prompt line. Typed input can
    /// wrap onto following lines before Enter; at 133;C time the cursor marks
    /// the end of the typed region (on a fresh line after Enter, or mid-line
    /// while still typing).
    fn typed_command(grid: &Grid, start_abs: u64) -> String {
        let cursor = grid.cursor();
        let mut end = grid.cursor_abs();
        if cursor.col == 0 {
            // Enter already pressed: the fresh line is not part of the command.
            end = end.saturating_sub(1);
        }
        let mut parts: Vec<String> = Vec::new();
        let mut abs = start_abs;
        while abs <= end {
            let Some(line) = grid.line(abs) else { break };
            let mut s = if abs < end {
                line.text_raw()
            } else {
                line.text()
            };
            let first = parts.is_empty();
            if first || crate::heuristics::looks_like_prompt(&s) {
                if let Some(pos) = crate::heuristics::prompt_marker_pos(&s) {
                    s = s[pos..].to_string();
                }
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

    fn close_block(&mut self, open: OpenBlock, exit: Option<i32>, grid: &Grid) {
        // At 133;D time the cursor sits on the line where the next prompt will
        // print; the block ends at the last non-blank line before it.
        let mut end = grid.cursor_abs().min(grid.last_abs());
        while end > open.start_abs
            && grid.line(end).map_or(true, |l| l.text().trim().is_empty())
        {
            end -= 1;
        }
        let start = open.start_abs.min(end);
        let text = grid.text_range(start, end);
        let state = match exit {
            Some(0) => BlockState::Finished,
            Some(c) if c != 0 => BlockState::Failed,
            None => BlockState::Unknown,
            Some(_) => BlockState::Unknown,
        };
        // Trailing blank lines in the snapshot look sloppy when copied.
        let text = text.map(|t| t.trim_end_matches('\n').to_string());
        self.blocks.push(Block {
            id: open.id,
            command: open.command,
            exit_code: exit,
            start_abs: start,
            end_abs: end,
            text,
            state,
            source: open.source,
            git: open.git,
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
            if let Some(prev) = self.heuristic_prompt_abs {
                if abs > prev {
                    let open = OpenBlock {
                        id: self.next_id,
                        start_abs: prev,
                        command: Self::heuristic_command(grid, prev),
                        git: None,
                        source: BlockSource::Heuristic,
                    };
                    self.next_id += 1;
                    // The new prompt line belongs to no block yet.
                    self.close_heuristic(open, abs - 1, grid);
                }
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
            state: BlockState::Unknown,
            source: BlockSource::Heuristic,
            git: None,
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
