//! One terminal session (a tab): its PTY or SSH connection, parser, block
//! tracker and per-session UI state. Background threads push bytes through
//! channels; the UI thread only drains and renders (invariant #4).

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use gterm_core::{
    Block, BlockTracker, Config, GitInfo, Layout, LayoutMetrics, MouseMode, PtyResponse, Term,
    TermEvent,
};
use gterm_pty::{PtyPipe, PtySession};
use gterm_ssh::{SshClient, SshEvent, SshOp};

/// Max PTY bytes parsed per `drain` call: an endless producer (yes, a
/// runaway build) cannot lock the UI thread; the rest waits in the bounded
/// pipe and is picked up next frame.
const DRAIN_BUDGET_BYTES: usize = 1024 * 1024;
/// Terminal answers (DSR/DA) forwarded to the PTY per drain call.
const MAX_PTY_RESPONSES_PER_DRAIN: usize = 64;
/// Time cap for one drain call: a pathological byte stream cannot hold the
/// UI thread beyond this, whatever the byte budget says.
const DRAIN_TIME_BUDGET: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Local,
    Ssh,
}

pub struct Session {
    pub id: u64,
    pub kind: SessionKind,
    pub term: Term,
    pub tracker: BlockTracker,
    pub pty: Option<PtySession>,
    out_pipe: PtyPipe,
    pub ssh: Option<SshClient>,
    ssh_rx: Option<Receiver<SshEvent>>,
    /// Pixel offset scrolled up from the bottom of the block stack.
    pub scroll: f32,
    /// Manual text selection: (abs_line_a, abs_line_b), inclusive.
    pub selection: Option<(u64, u64)>,
    /// Selected block (click on a card).
    pub selection_blocks: Option<u64>,
    durations: HashMap<u64, Duration>,
    starts: HashMap<u64, Instant>,
    /// Status strings produced by the background connection (toasts).
    pending_status: Vec<String>,
    /// Set when the parser consumed bytes (repaint hint).
    took_output: bool,
    /// When this session was created (runaway-respawn detection).
    pub opened_at: Instant,
    /// Line editor for ssh tabs (exec channels take whole commands).
    pub ssh_input: String,
    /// Cursor position inside `ssh_input` (char offset).
    pub ssh_cursor: usize,
    /// Index walking global history with ↑ while on an ssh tab.
    pub ssh_history_idx: Option<usize>,
    pub alt_screen: bool,
    pub dead: bool,
    pub last_git: Option<GitInfo>,
    /// Working directory as a plain path (OSC 7 URI decoded, or 133;A cwd).
    pub cwd: String,
    pub user_at_host: String,
    /// "zsh 5.9" style chip, filled by a background job.
    pub shell_info: Option<String>,
    pub ssh_block_ids: HashSet<u64>,
    /// Block ids the user starred (⌘B).
    pub bookmarks: HashSet<u64>,
    /// Upload in flight: (sent, total).
    pub ssh_progress: Option<(u64, u64)>,
    /// Handshake lifecycle, rendered persistently (connecting…, failed)
    /// instead of a 4-second toast that outlives its message on slow links.
    pub ssh_state: crate::ui::ssh_state::SshConnectionState,
}

impl Session {
    pub fn new_local(
        config: &Config,
        id: u64,
        cols: u16,
        rows: u16,
        user_at_host: &str,
    ) -> Result<Self, String> {
        let (pty, pipe) = PtySession::spawn(
            &config.shell,
            cols,
            rows,
            config.scrollback,
            config.blank_prompt,
        )?;
        Ok(Self::build(
            id,
            SessionKind::Local,
            cols,
            rows,
            config.scrollback,
            Some(pty),
            pipe,
            None,
            user_at_host.to_string(),
            std::env::var("HOME").unwrap_or_else(|_| "/".to_string()),
        ))
    }

    /// Opens an SSH session tab. `Err` carries the resolve error message.
    pub fn new_ssh(
        id: u64,
        cols: u16,
        rows: u16,
        scrollback: usize,
        dest: &str,
    ) -> Result<Self, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        let cfg_path = std::path::Path::new(&home).join(".ssh").join("config");
        let cfg_text = std::fs::read_to_string(&cfg_path).unwrap_or_default();
        let cfg = gterm_ssh::SshConfig::parse(&cfg_text);
        let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
        let target = gterm_ssh::resolve(dest, &cfg, &user)?;
        let (tx, rx) = channel();
        let client = SshClient::start(target, tx);
        let mut s = Self::build(
            id,
            SessionKind::Ssh,
            cols,
            rows,
            scrollback,
            None,
            PtyPipe::new(1024),
            Some(client),
            dest.to_string(),
            format!("~ ({dest})"),
        );
        s.ssh_rx = Some(rx);
        s.pending_status.push(format!("connecting to {dest}"));
        Ok(s)
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        id: u64,
        kind: SessionKind,
        cols: u16,
        rows: u16,
        scrollback: usize,
        pty: Option<PtySession>,
        out_pipe: PtyPipe,
        ssh: Option<SshClient>,
        user_at_host: String,
        cwd: String,
    ) -> Self {
        Self {
            term: Term::new(cols as usize, rows as usize, scrollback),
            tracker: BlockTracker::new(),
            pty,
            out_pipe,
            ssh,
            ssh_rx: None,
            id,
            kind,
            scroll: 0.0,
            selection: None,
            selection_blocks: None,
            durations: HashMap::new(),
            starts: HashMap::new(),
            pending_status: Vec::new(),
            took_output: false,
            opened_at: Instant::now(),
            ssh_input: String::new(),
            ssh_cursor: 0,
            ssh_history_idx: None,
            alt_screen: false,
            dead: false,
            last_git: None,
            cwd,
            user_at_host,
            shell_info: None,
            ssh_block_ids: HashSet::new(),
            bookmarks: HashSet::new(),
            ssh_progress: None,
            ssh_state: if kind == SessionKind::Ssh {
                crate::ui::ssh_state::SshConnectionState::Connecting
            } else {
                crate::ui::ssh_state::SshConnectionState::Connected
            },
        }
    }

    pub fn write_pty(&self, data: &[u8]) {
        Self::pty_trace("in", data);
        if let Some(p) = &self.pty {
            let _ = p.write(data);
        }
    }

    /// Bytes queued in the PTY pipe (diagnostics).
    pub fn pipe_queued(&self) -> usize {
        self.out_pipe.queued()
    }

    pub fn resize_pty(&self, cols: u16, rows: u16) {
        if let Some(p) = &self.pty {
            let _ = p.resize(cols, rows);
        }
    }

    /// Byte-level PTY trace when GTERM_PTY_TRACE=1: appends direction (`in` =
/// towards the shell, `out` = from it), byte count and an escaped head of
/// each chunk to /tmp/gterm-pty.log. Off by default; the fastest way to see
/// whether a child's output (ssh, vim) ever reaches the parser or dies
/// between process, pipe and render.
fn pty_trace(dir: &str, chunk: &[u8]) {
    use std::io::Write;
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("GTERM_PTY_TRACE").is_some()) {
        return;
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/gterm-pty.log")
    else {
        return;
    };
    let head: String = chunk
        .iter()
        .take(80)
        .map(|b| match b {
            b'\\' => "\\\\".to_string(),
            b'\n' => "\\n".to_string(),
            b'\r' => "\\r".to_string(),
            b'\x1b' => "\\e".to_string(),
            0x20..=0x7e => (*b as char).to_string(),
            _ => format!("\\x{b:02x}"),
        })
        .collect();
    let _ = writeln!(f, "[{dir} {:>6}] {head}", chunk.len());
    let _ = f.flush();
}

/// Drain background channels into the parser, within a per-call byte
    /// budget so an endless producer cannot lock the UI thread. Returns the
    /// commands that finished this frame (autosuggestion history).
    pub fn drain(&mut self) -> Vec<String> {
        let mut history = Vec::new();
        match self.kind {
            SessionKind::Local => {
                let started = Instant::now();
                let mut budget: usize = DRAIN_BUDGET_BYTES;
                let mut forwarded = 0usize;
                loop {
                    let Some(chunk) = self.out_pipe.recv() else {
                        break;
                    };
                    Self::pty_trace("out", &chunk);
                    if chunk.is_empty() {
                        // EOF marker: the reader thread finished.
                        self.dead = true;
                        break;
                    }
                    budget = budget.saturating_sub(chunk.len());
                    history.extend(self.advance(&chunk));
                    // Forward DSR/DA answers the parser produced, capped so
                    // a querying program can never make us write forever.
                    for PtyResponse(bytes) in self.term.take_responses() {
                        if forwarded < MAX_PTY_RESPONSES_PER_DRAIN {
                            self.write_pty(&bytes);
                            forwarded += 1;
                        }
                    }
                    if budget == 0 || started.elapsed() > DRAIN_TIME_BUDGET {
                        break;
                    }
                }
            }
            SessionKind::Ssh => self.drain_ssh(&mut history),
        }
        self.alt_screen = self.term.grid().in_alt_screen();
        history
    }

    fn advance(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut history = Vec::new();
        self.took_output = true;
        self.term.advance(bytes);
        let events = self.term.take_events();
        // One event at a time so timestamps land on the exact block id.
        for ev in events {
            match &ev {
                TermEvent::Cwd(uri) => {
                    if let Some(path) = osc7_path(uri) {
                        self.cwd = path;
                    }
                }
                TermEvent::PromptStart { cwd, git, .. } => {
                    if let Some(c) = cwd {
                        self.cwd = c.clone();
                    }
                    if let Some(g) = git {
                        self.last_git = Some(g.clone());
                    }
                }
                TermEvent::CommandStart { .. } => {
                    if let Some(id) = self.tracker.open_block_id() {
                        self.starts.entry(id).or_insert_with(Instant::now);
                    }
                }
                TermEvent::CommandFinished { .. } => {
                    history.extend(self.close_timing());
                }
                TermEvent::AltScreen(on) => {
                    self.alt_screen = *on;
                }
                _ => {}
            }
            self.tracker.on_events(&[ev], self.term.grid());
        }
        history
    }

    /// Attach the wall-clock duration to the last closed block and collect
    /// its command for history.
    fn close_timing(&mut self) -> Vec<String> {
        let mut history = Vec::new();
        let blocks = self.tracker.blocks();
        if let Some(b) = blocks.last() {
            if let Some(t0) = self.starts.remove(&b.id) {
                self.durations.insert(b.id, t0.elapsed());
            }
            if !b.command.trim().is_empty() {
                history.push(b.command.clone());
            }
        }
        history
    }

    fn drain_ssh(&mut self, history: &mut Vec<String>) {
        if let Some(rx) = self.ssh_rx.take() {
            self.ssh_rx = self.pump_ssh(rx, history);
        }
    }

    fn pump_ssh(
        &mut self,
        rx: Receiver<SshEvent>,
        history: &mut Vec<String>,
    ) -> Option<Receiver<SshEvent>> {
        loop {
            match rx.try_recv() {
                Ok(SshEvent::ExecStarted(cmd)) => {
                    // Synthetic prompt line so the tracker brackets the
                    // command + output like a local block.
                    self.ssh_block_ids.insert(self.tracker.peek_next_id());
                    let line = format!("\r\n\x1b[90mssh $\x1b[0m {}\r\n", cmd);
                    self.term.advance(line.as_bytes());
                    let prompt_abs = self.term.grid().cursor_abs().saturating_sub(1);
                    self.tracker.on_events(
                        &[
                            TermEvent::PromptStart {
                                git: self.last_git.clone(),
                                cwd: None,
                                prompt_abs,
                            },
                            TermEvent::CommandStart {
                                cmd: cmd.clone(),
                                cursor_abs: prompt_abs,
                                cursor_col: 0,
                            },
                            TermEvent::OutputStart,
                        ],
                        self.term.grid(),
                    );
                    if let Some(id) = self.tracker.open_block_id() {
                        self.starts.entry(id).or_insert_with(Instant::now);
                    }
                }
                Ok(SshEvent::Output(bytes)) => {
                    history.extend(self.advance(&bytes));
                }
                Ok(SshEvent::ExecDone(code)) => {
                    self.tracker.on_events(
                        &[TermEvent::CommandFinished {
                            code,
                            cursor_abs: self.term.grid().cursor_abs(),
                        }],
                        self.term.grid(),
                    );
                    history.extend(self.close_timing());
                    self.scroll = 0.0;
                }
                Ok(SshEvent::UploadProgress { total, sent }) => {
                    self.ssh_progress = Some((sent, total));
                }
                Ok(SshEvent::UploadDone(path)) => {
                    self.ssh_progress = None;
                    self.pending_status.push(format!("uploaded {path}"));
                }
                Ok(SshEvent::Connected) => {
                    self.ssh_state = crate::ui::ssh_state::SshConnectionState::Connected;
                    self.pending_status.push("connected".to_string());
                }
                Ok(SshEvent::Error(e)) => {
                    self.ssh_state = crate::ui::ssh_state::SshConnectionState::Failed(e.clone());
                    self.pending_status.push(e);
                }
                Ok(SshEvent::Closed) => {
                    self.pending_status.push("closed".to_string());
                    self.dead = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        Some(rx)
    }

    /// Status strings accumulated by the background connection (toasts).
    pub fn take_status(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_status)
    }

    pub fn send_ssh(&self, op: SshOp) {
        if let Some(s) = &self.ssh {
            s.send(op);
        }
    }

    pub fn upload(&self, local_path: &str) {
        self.send_ssh(SshOp::Upload {
            local_path: local_path.to_string(),
            remote_dir: ".".to_string(),
        });
    }

    // ---- view helpers ----

    /// Build the scrollable block stack for the current ring state.
    pub fn layout(&self, m: LayoutMetrics) -> Layout {
        let grid = self.term.grid();
        let blocks = self
            .tracker
            .blocks()
            .iter()
            .map(|b| (b.id, b.start_abs, b.end_abs))
            .collect::<Vec<_>>();
        Layout::build(&blocks, grid.first_abs(), m)
    }

    pub fn block_by_id(&self, id: u64) -> Option<&Block> {
        self.tracker.blocks().iter().find(|b| b.id == id)
    }

    pub fn last_block(&self) -> Option<&Block> {
        self.tracker.blocks().last()
    }

    /// Block whose card covers an absolute line (for click targeting).

    pub fn duration_of(&self, id: u64) -> Option<Duration> {
        self.durations.get(&id).copied()
    }

    pub fn mouse_mode(&self) -> MouseMode {
        self.term.grid().mouse_mode()
    }

    /// Byte index of the `char_pos`-th char inside `ssh_input`.
    pub fn ssh_char_index(&self, char_pos: usize) -> usize {
        self.ssh_input
            .char_indices()
            .nth(char_pos)
            .map(|(i, _)| i)
            .unwrap_or(self.ssh_input.len())
    }

    /// Idle input zone for the pinned input card, inclusive:
    /// unclaimed trailing lines (banner, blanks) plus the live prompt,
    /// with trailing blank rows trimmed but the prompt line always kept
    /// (it is blank by design — the app paints the chevron there).
    /// `None` while a block is running (no input box then).
    pub fn input_zone(&self) -> Option<(u64, u64)> {
        let g = self.term.grid();
        if g.in_alt_screen() || self.tracker.open_block_id().is_some() {
            return None;
        }
        // A SSH tab that is not connected has no input line yet: the
        // handshake state renders instead (crates/gterm/src/ui/ssh_state.rs).
        if self.kind == SessionKind::Ssh
            && self.ssh_state != crate::ui::ssh_state::SshConnectionState::Connected
        {
            return None;
        }
        match self.kind {
            SessionKind::Local => {
                let prompt = self.tracker.prompt_zone()?;
                let tail = self
                    .tracker
                    .blocks()
                    .last()
                    .map(|b| b.end_abs + 1)
                    .unwrap_or_else(|| g.first_abs());
                let start = prompt.min(tail).max(g.first_abs());
                let mut last_nonblank = prompt.max(start);
                // The card shows at most ZONE_MAX rows, so scanning further
                // back than that cannot change what we render.
                let mut a = g.last_abs();
                let mut steps = 0;
                while a > start && steps < 16 {
                    if g.line(a).is_some_and(|l| !l.text().trim().is_empty()) {
                        last_nonblank = a;
                        break;
                    }
                    a -= 1;
                    steps += 1;
                }
                Some((start, last_nonblank))
            }
            SessionKind::Ssh => {
                let tail = self
                    .tracker
                    .blocks()
                    .last()
                    .map(|b| b.end_abs + 1)
                    .unwrap_or_else(|| g.first_abs());
                Some((tail, g.last_abs()))
            }
        }
    }

    /// True when bytes were parsed since the last check (repaint hint).
    pub fn took_output(&mut self) -> bool {
        std::mem::take(&mut self.took_output)
    }

    /// SGR or legacy mouse report for a button event at (col,row), 0-based.
    pub fn mouse_report(
        &self,
        button: u8,
        col: usize,
        row: usize,
        release: bool,
        mods: u8,
    ) -> Vec<u8> {
        let code = button | mods;
        if self.term.grid().sgr_mouse() {
            format!(
                "\x1b[<{};{};{}{}",
                code,
                col + 1,
                row + 1,
                if release { 'm' } else { 'M' }
            )
            .into_bytes()
        } else {
            // X10-style: cb+32, x+32, y+32 as raw bytes (fits 223).
            let enc = |v: u8| v + 32;
            vec![
                b'\x1b',
                b'[',
                b'M',
                enc(code.min(126)),
                enc((col.min(94)) as u8),
                enc((row.min(94)) as u8),
            ]
        }
    }

    /// Tab title: last executed command, else cwd tail.
    pub fn title(&self) -> String {
        if let Some(b) = self.last_block() {
            let c = b.command.trim();
            if !c.is_empty() {
                return first_line(c);
            }
        }
        let cwd = self.cwd.trim_end_matches('/');
        cwd.rsplit('/')
            .find(|s| !s.is_empty())
            .unwrap_or("/")
            .to_string()
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").to_string()
}

/// Decode an OSC 7 `file://host/path` URI into a percent-decoded path.
fn osc7_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = match rest.split_once('/') {
        Some((_, p)) => format!("/{p}"),
        None => format!("/{rest}"),
    };
    Some(percent_decode(&path))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let config = Config::default();
        // No PTY: pure state tests over a plain pipe. The cap is huge so
        // test pushes never block; the drain budget is what is under test.
        let mut s = Session::build(
            7,
            SessionKind::Local,
            40,
            6,
            config.scrollback,
            None,
            PtyPipe::new(64 << 20),
            None,
            "me@box".to_string(),
            "/home/me".to_string(),
        );
        s.shell_info = Some("zsh 5.9".to_string());
        s
    }

    #[test]
    fn osc7_uri_decodes_to_path() {
        assert_eq!(
            osc7_path("file://macbook/Users/me/My%20Docs"),
            Some("/Users/me/My Docs".to_string())
        );
        assert_eq!(osc7_path("not-a-uri"), None);
    }

    #[test]
    fn percent_decode_handles_escapes() {
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decode("bad%2"), "bad%2");
    }

    #[test]
    fn sgr_mouse_report_shape() {
        let mut s = session();
        s.term.advance(b"\x1b[?1000h\x1b[?1006h".as_slice());
        let bytes = s.mouse_report(0, 3, 2, false, 0);
        assert_eq!(bytes, b"\x1b[<0;4;3M".to_vec());
        let bytes = s.mouse_report(0, 3, 2, true, 0);
        assert_eq!(bytes, b"\x1b[<0;4;3m".to_vec());
    }

    #[test]
    fn legacy_mouse_report_shape() {
        let s = session();
        let bytes = s.mouse_report(0, 3, 2, false, 0);
        assert_eq!(bytes, vec![0x1b, b'[', b'M', 32, 35, 34]);
    }

    #[test]
    fn title_prefers_last_command_then_cwd_tail() {
        let mut s = session();
        assert_eq!(s.title(), "me");
        // Prompt metadata updates the session cwd (as the real loop does).
        s.advance(b"\x1b]133;A;cwd=/srv\x07".as_slice());
        assert_eq!(s.title(), "srv", "cwd tail before any block");
        assert_eq!(s.cwd, "/srv");
    }

    #[test]
    fn ssh_char_index_maps_chars_to_bytes() {
        let mut s = session();
        s.kind = SessionKind::Ssh;
        s.ssh_input = "héllo".to_string(); // é is 2 bytes
        assert_eq!(s.ssh_char_index(0), 0);
        assert_eq!(s.ssh_char_index(2), 3); // after 'é'
        assert_eq!(s.ssh_char_index(5), s.ssh_input.len());
    }

    #[test]
    fn drain_respects_the_per_call_budget() {
        let mut s = session();
        // 3 MB queued, 1 MB budget: the first drain leaves a backlog.
        for _ in 0..3072 {
            assert!(s.out_pipe_push_for_test(vec![b'x'; 1024]));
        }
        s.drain();
        let queued_after_first = s.pipe_queued();
        assert!(queued_after_first > 0, "budget must leave a backlog");
        // Keep draining until the pipe empties without hanging.
        let mut calls = 1;
        while s.pipe_queued() > 0 {
            s.drain();
            calls += 1;
            assert!(calls < 100, "drain must make progress");
        }
        assert!(!s.dead);
    }

    #[test]
    fn eof_marker_marks_the_session_dead() {
        let mut s = session();
        assert!(s.out_pipe_push_for_test(b"out\n".to_vec()));
        s.drain();
        assert!(!s.dead, "normal chunks never kill the session");
        assert!(s.out_pipe_push_for_test(Vec::new())); // EOF marker
        s.drain();
        assert!(s.dead, "EOF marker must kill the session");
    }

    #[test]
    fn input_zone_trims_blank_rows_but_keeps_the_prompt() {
        let mut s = session();
        s.advance(b"\x1b]133;A;cwd=/srv\x07".as_slice());
        // 6 rows, prompt on line 0, rest blank: zone must be (0, 0).
        assert_eq!(s.input_zone(), Some((0, 0)));
        // Typed text extends the zone to the typing line.
        s.advance(b"git st".as_slice());
        assert_eq!(s.input_zone(), Some((0, 0)));
    }
}

#[cfg(test)]
impl Session {
    #[doc(hidden)]
    pub fn out_pipe_push_for_test(&self, chunk: Vec<u8>) -> bool {
        self.out_pipe.push_for_test(chunk)
    }
}
