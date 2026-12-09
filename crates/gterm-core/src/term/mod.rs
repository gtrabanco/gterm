//! VTE performer: turns a byte stream into grid mutations plus terminal
//! events (OSC 133 lifecycle, title changes, DSR responses).

use crate::grid::{Grid, MouseMode};
use crate::style::{Color, GitInfo, Style};
use vte::{Params, Perform};

#[derive(Debug, Clone, PartialEq)]
pub enum TermEvent {
    /// OSC 0/2 — terminal title.
    Title(String),
    /// OSC 7 — cwd report (file:// URI).
    Cwd(String),
    /// OSC 133;A — prompt start. `prompt_abs` is the absolute line the
    /// prompt starts on, recorded at dispatch time so chunk batching can
    /// not skew it. `cwd`/`git` come from the payload metadata.
    PromptStart {
        git: Option<GitInfo>,
        cwd: Option<String>,
        prompt_abs: u64,
    },
    /// OSC 133;B — the shell starts a user command. `cmd` is the executed
    /// command as reported by the shell hook (empty for bare integrations);
    /// the cursor position is recorded so the command can be recovered from
    /// the grid as a fallback.
    CommandStart { cmd: String, cursor_abs: u64, cursor_col: usize },
    /// OSC 133;C — command output begins.
    OutputStart,
    /// OSC 133;D — command finished. `cursor_abs` is the line the next
    /// prompt will print on.
    CommandFinished { code: i32, cursor_abs: u64 },
    /// DECSET 1049/47/1047: an application took over the screen (vim, htop)
    /// or gave it back. Blocks are suspended while the alt screen is up.
    AltScreen(bool),
}

/// A response the terminal must send back to the PTY (DSR, DA).
#[derive(Debug, Clone, PartialEq)]
pub struct PtyResponse(pub Vec<u8>);

pub struct Term {
    grid: Grid,
    style: Style,
    events: Vec<TermEvent>,
    responses: Vec<PtyResponse>,
}

impl Term {
    pub fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        Self {
            grid: Grid::new(cols, rows, scrollback_limit),
            style: Style::default(),
            events: Vec::new(),
            responses: Vec::new(),
        }
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn take_events(&mut self) -> Vec<TermEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn take_responses(&mut self) -> Vec<PtyResponse> {
        std::mem::take(&mut self.responses)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.grid.resize(cols, rows);
    }

    /// Feed raw PTY bytes through the ANSI parser.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut parser = vte::Parser::new();
        parser.advance(self, bytes);
    }

    /// Numeric CSI parameter, with the standard "empty means default" rule.
    fn param(params: &Params, idx: usize, default: i64) -> i64 {
        match params.iter().nth(idx) {
            Some(slice) if !slice.is_empty() => slice[0] as i64,
            _ => default,
        }
    }

    fn sgr(&mut self, params: &Params) {
        let items: Vec<&[u16]> = params.iter().collect();
        if items.is_empty() {
            self.style = Style::default();
            return;
        }
        let mut idx = 0usize;
        while idx < items.len() {
            let n = items[idx].first().copied().unwrap_or(0) as i64;
            match n {
                0 => self.style = Style::default(),
                1 => self.style.bold = true,
                3 => self.style.italic = true,
                4 => self.style.underline = true,
                7 => self.style.inverse = true,
                22 => self.style.bold = false,
                23 => self.style.italic = false,
                24 => self.style.underline = false,
                27 => self.style.inverse = false,
                30..=37 => self.style.fg = Color::Indexed((n - 30) as u8),
                39 => self.style.fg = Color::Default,
                40..=47 => self.style.bg = Color::Indexed((n - 40) as u8),
                49 => self.style.bg = Color::Default,
                90..=97 => self.style.fg = Color::Indexed((n - 90 + 8) as u8),
                100..=107 => self.style.bg = Color::Indexed((n - 100 + 8) as u8),
                38 | 48 => {
                    let is_fg = n == 38;
                    match items.get(idx + 1).and_then(|s| s.first().copied()) {
                        Some(5) => {
                            if let Some(v) = items.get(idx + 2).and_then(|s| s.first().copied()) {
                                let c = Color::Indexed((v as i64).clamp(0, 255) as u8);
                                if is_fg {
                                    self.style.fg = c;
                                } else {
                                    self.style.bg = c;
                                }
                            }
                            idx += 2;
                        }
                        Some(2) => {
                            let rgb = |i: usize| {
                                items
                                    .get(i)
                                    .and_then(|s| s.first().copied())
                                    .unwrap_or(0)
                                    .clamp(0, 255) as u8
                            };
                            if items.len() >= idx + 4 {
                                let c = Color::Rgb(rgb(idx + 2), rgb(idx + 3), rgb(idx + 4));
                                if is_fg {
                                    self.style.fg = c;
                                } else {
                                    self.style.bg = c;
                                }
                            }
                            idx += 4;
                        }
                        _ => break,
                    }
                }
                _ => {}
            }
            idx += 1;
        }
    }
}

impl Perform for Term {
    fn print(&mut self, c: char) {
        let width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(1);
        if width == 0 {
            return; // combining marks: ignore for MVP
        }
        let style = self.style;
        self.grid.put_char(c, style, width);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\r' => self.grid.carriage_return(),
            b'\n' | 0x0b | 0x0c => self.grid.linefeed(),
            0x08 => self.grid.backspace(),
            b'\t' => self.grid.horizontal_tab(),
            0x07 => {} // bell
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        match action {
            'A' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.move_row_relative(-n);
            }
            'B' | 'e' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.move_row_relative(n);
            }
            'C' | 'a' => {
                let n = Self::param(params, 0, 1).max(1);
                let c = self.grid.cursor().col + n as usize;
                self.grid.move_col(c + 1);
            }
            'D' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid
                    .move_col(self.grid.cursor().col.saturating_sub(n as usize) + 1);
            }
            'E' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.move_row_relative(n);
                self.grid.move_col(1);
            }
            'F' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.move_row_relative(-n);
                self.grid.move_col(1);
            }
            'G' | '`' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.move_col(n as usize);
            }
            'H' | 'f' => {
                let r = Self::param(params, 0, 1).max(1);
                let c = Self::param(params, 1, 1).max(1);
                self.grid.move_cursor(c as usize, r as usize);
            }
            'd' => {
                let r = Self::param(params, 0, 1).max(1);
                self.grid.set_row(r as usize);
            }
            'J' => {
                let n = Self::param(params, 0, 0);
                self.grid.erase_display(n.clamp(0, 2) as u8, self.style);
            }
            'K' => {
                let n = Self::param(params, 0, 0);
                self.grid.erase_line(n.clamp(0, 2) as u8, self.style);
            }
            'L' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.insert_lines(n as usize);
            }
            'M' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.delete_lines(n as usize);
            }
            'S' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.scroll_up(n as usize);
            }
            'T' => {
                let n = Self::param(params, 0, 1).max(1);
                self.grid.scroll_down(n as usize);
            }
            'm' => self.sgr(params),
            'r' => {
                let top = Self::param(params, 0, 1).max(1);
                let bottom = Self::param(params, 1, self.grid.rows() as i64)
                    .clamp(1, self.grid.rows() as i64);
                self.grid.set_scroll_region(top as usize, bottom as usize);
            }
            'n' => {
                if Self::param(params, 0, 0) == 6 {
                    let c = self.grid.cursor();
                    let resp = format!("\x1b[{};{}R", c.row + 1, c.col + 1);
                    self.responses.push(PtyResponse(resp.into_bytes()));
                }
            }
            'c' => {
                // Primary device attributes (DA1). Answer ONLY the query
                // form (`\e[c`, no intermediates): `\e[?6c` is the RESPONSE
                // echoed back through the tty — answering it again would
                // feed an infinite echo/response loop that freezes the UI.
                if intermediates.is_empty() {
                    self.responses.push(PtyResponse(b"\x1b[?6c".to_vec()));
                }
            }
            'h' | 'l' => {
                let set = action == 'h';
                if intermediates.contains(&b'?') {
                    for p in params.iter() {
                        let n = p.first().copied().unwrap_or(0) as usize;
                        match n {
                            25 => self.grid.set_cursor_visible(set),
                            6 => self.grid.set_origin_mode(set),
                            1000 => self.grid.set_mouse_mode(if set { MouseMode::Button } else { MouseMode::Off }),
                            1002 => self.grid.set_mouse_mode(if set { MouseMode::Drag } else { MouseMode::Off }),
                            1003 => self.grid.set_mouse_mode(if set { MouseMode::Any } else { MouseMode::Off }),
                            1006 => self.grid.set_sgr_mouse(set),
                            2004 => self.grid.set_bracketed_paste(set),
                            1049 => {
                                if self.grid.set_alt_screen(set, true) {
                                    self.events.push(TermEvent::AltScreen(set));
                                }
                            }
                            1047 => {
                                if self.grid.set_alt_screen(set, false) {
                                    self.events.push(TermEvent::AltScreen(set));
                                }
                            }
                            47 => {
                                if self.grid.set_alt_screen(set, false) {
                                    self.events.push(TermEvent::AltScreen(set));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            's' => self.grid.save_cursor(),
            'u' => self.grid.restore_cursor(),
            'X' => {
                let n = Self::param(params, 0, 1).max(1) as usize;
                self.grid.erase_chars(n, self.style);
            }
            'P' => {
                let n = Self::param(params, 0, 1).max(1) as usize;
                self.grid.delete_chars(n);
            }
            '@' => {
                let n = Self::param(params, 0, 1).max(1) as usize;
                self.grid.insert_chars(n, self.style);
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        match (intermediates.first(), byte) {
            (None, b'7') => self.grid.save_cursor(),
            (None, b'8') => self.grid.restore_cursor(),
            (None, b'D') => self.grid.linefeed(), // IND
            (None, b'E') => {
                self.grid.carriage_return();
                self.grid.linefeed();
            } // NEL
            (None, b'M') => self.grid.reverse_linefeed(), // RI
            (None, b'c') => self.grid.reset(),            // RIS
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if params.is_empty() {
            return;
        }
        let code: u64 = match std::str::from_utf8(params[0])
            .ok()
            .and_then(|s| s.parse().ok())
        {
            Some(c) => c,
            None => return,
        };
        match code {
            0 | 2 => {
                if let Some(t) = params.get(1) {
                    if let Ok(s) = std::str::from_utf8(t) {
                        self.events.push(TermEvent::Title(s.to_string()));
                    }
                }
            }
            7 => {
                if let Some(t) = params.get(1) {
                    if let Ok(s) = std::str::from_utf8(t) {
                        self.events.push(TermEvent::Cwd(s.to_string()));
                    }
                }
            }
            133 => {
                if let Some(sub) = params.get(1) {
                    match *sub {
                        b"A" => {
                            // Payload params are split on ';' by vte; rejoin
                            // them so metadata pairs survive (see B below).
                            let meta = params
                                .get(2..)
                                .map(|rest| {
                                    let mut joined = Vec::new();
                                    for (i, p) in rest.iter().enumerate() {
                                        if i > 0 {
                                            joined.push(b';');
                                        }
                                        joined.extend_from_slice(p);
                                    }
                                    String::from_utf8_lossy(&joined).into_owned()
                                })
                                .map(|s| parse_prompt_meta(&s))
                                .unwrap_or_default();
                            self.events.push(TermEvent::PromptStart {
                                git: meta.git,
                                cwd: meta.cwd,
                                prompt_abs: self.grid.cursor_abs(),
                            });
                        }
                        b"B" => {
                            // Payload params are split on ';' by vte; rejoin
                            // them so commands containing ';' survive.
                            let cmd = match params.get(2..) {
                                Some(rest) => {
                                    let mut joined = Vec::new();
                                    for (i, p) in rest.iter().enumerate() {
                                        if i > 0 {
                                            joined.push(b';');
                                        }
                                        joined.extend_from_slice(p);
                                    }
                                    String::from_utf8_lossy(&joined).into_owned()
                                }
                                None => String::new(),
                            };
                            let cursor = self.grid.cursor();
                            self.events.push(TermEvent::CommandStart {
                                cmd,
                                cursor_abs: self.grid.cursor_abs(),
                                cursor_col: cursor.col,
                            });
                        }
                        b"C" => self.events.push(TermEvent::OutputStart),
                        b"D" => {
                            let code = params
                                .get(2)
                                .and_then(|p| std::str::from_utf8(p).ok())
                                .and_then(|s| s.trim().parse::<i32>().ok())
                                .unwrap_or(-1);
                            self.events.push(TermEvent::CommandFinished {
                                code,
                                cursor_abs: self.grid.cursor_abs(),
                            });
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// Metadata pairs from an OSC 133;A payload: `cwd=path;git=branch:dirty`.
#[derive(Default)]
struct PromptMeta {
    cwd: Option<String>,
    git: Option<GitInfo>,
}

fn parse_prompt_meta(s: &str) -> PromptMeta {
    let mut meta = PromptMeta::default();
    for pair in s.split(';') {
        if let Some(cwd) = pair.strip_prefix("cwd=") {
            let cwd = cwd.trim();
            if !cwd.is_empty() {
                meta.cwd = Some(cwd.to_string());
            }
        } else if let Some(git) = pair.strip_prefix("git=") {
            let (branch, dirty) = match git.rsplit_once(':') {
                Some((b, d)) => (b, d == "1" || d.eq_ignore_ascii_case("true")),
                None => (git, false),
            };
            if !branch.is_empty() {
                meta.git = Some(GitInfo {
                    branch: branch.to_string(),
                    dirty,
                });
            }
        }
    }
    meta
}
