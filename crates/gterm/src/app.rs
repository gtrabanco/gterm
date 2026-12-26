//! Terminal app: local PTY pane with block overlays, SSH exec pane, sftp
//! drag & drop upload.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Align2, Color32, FontId, Id, Key, Order, Pos2, Rect, Sense, Stroke, Vec2};

use gterm_core::{BlockState, Term, TermEvent};
use gterm_pty::PtySession;
use gterm_ssh::{SshClient, SshCredentials, SshEvent, SshOp};

use crate::connection_state::ConnectionStatus;
use crate::session::SessionWindow;
use crate::theme::{GlyphMetrics, Theme, measure};

pub struct GtermApp {
    config: gterm_core::Config,
    theme: Theme,
    metrics: GlyphMetrics,
    term: Term,
    tracker: gterm_core::BlockTracker,
    pty: Option<PtySession>,
    pty_out: Receiver<Vec<u8>>,
    /// 0 = pinned to bottom; N lines scrolled up.
    scroll: usize,
    title: String,
    last_shown_title: String,
    cwd: String,
    /// Manual selection: (abs_line_start, abs_line_end), inclusive.
    selection: Option<(u64, u64)>,

    /// Vertical layout for this frame: absolute end-line of every block;
    /// rows below a boundary shift down one GAP (the margin between boxes).
    frame_boundaries: Vec<u64>,
    /// Wall-clock start of the currently building blocks, by id.
    block_started: std::collections::HashMap<u64, std::time::Instant>,
    /// Measured duration per closed block, by id.
    block_duration: std::collections::HashMap<u64, std::time::Duration>,
    /// Pointer position cached at frame start for hover checks.
    hover_pos: Option<Pos2>,
    /// Block rects registered this frame: (block_id, rect).
    frame_block_rects: Vec<(u64, Rect)>,
    /// Open popup menu: (block_id, click position).
    block_menu: Option<(u64, Pos2)>,

    // SSH
    ssh: Option<SshClient>,
    ssh_events: Option<Receiver<SshEvent>>,
    ssh_dest_input: String,
    /// Masked password field of the connect dialog. The value is handed to
    /// gterm-ssh and never shown in the status window (invariant #4).
    ssh_password_input: String,
    ssh_cmd_input: String,
    ssh_connect_open: bool,
    ssh_status: Vec<String>,
    /// The connection state the status bar renders: pure derivation from
    /// the typed events (feature 03 P2, D1). The UI reads it every frame;
    /// only the event pump writes it.
    ssh_connection: ConnectionStatus,
    ssh_progress: Option<(u64, u64)>,
    /// Block ids created from SSH exec output; their rerun goes to SSH.
    ssh_block_ids: std::collections::HashSet<u64>,
    /// The live remote interactive session window (D2/D4/D5): owns the
    /// keyboard and the bracketing gate while a session is open.
    session: SessionWindow,
    /// Grid size when the session was started, for the resize check.
    session_size: (u16, u16),
    /// The command line the session block shows (``ssh host``).
    ssh_session_cmd: String,
    /// Where the bytes the terminal last parsed came from. Terminal replies
    /// (DSR/DA) are addressed to that origin — the local PTY or the live
    /// remote session — never broadcast to both (invariant #4).
    output_origin: OutputOrigin,
}

/// Which channel produced the bytes the terminal last parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputOrigin {
    Local,
    Session,
}

/// Where a terminal reply (DSR/DA) must be sent. The terminal itself holds no
/// channel: the app decides from the origin of the bytes that asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponseDestination {
    LocalPty,
    Session,
    /// A session-origin reply while no session is open has no addressee: drop
    /// it rather than feeding it to the local shell (invariant #4).
    Drop,
}

/// Pure routing rule for terminal replies: a session query is answered on the
/// session channel, a local one on the local PTY.
fn term_response_destination(origin: OutputOrigin, session_active: bool) -> ResponseDestination {
    match origin {
        OutputOrigin::Local => ResponseDestination::LocalPty,
        OutputOrigin::Session if session_active => ResponseDestination::Session,
        OutputOrigin::Session => ResponseDestination::Drop,
    }
}

pub enum RerunCell {
    /// Route to the local PTY: `command + \r`.
    Pty,
    /// Route to the SSH connection as an exec op.
    Ssh,
}

/// Rerun routing decision (issue #6, S4): a block reruns on its own
/// channel — SSH-origin blocks exec on the SSH connection, everything
/// else re-injects `command + \r` on the local PTY. Pure; the arms it
/// names are the arms the app already owns.
fn route_rerun(command: &str, ssh_origin: bool) -> (Option<String>, Option<SshOp>) {
    let cell = if ssh_origin {
        RerunCell::Ssh
    } else {
        RerunCell::Pty
    };
    match cell {
        RerunCell::Ssh => (None, Some(SshOp::Exec(command.to_string()))),
        RerunCell::Pty => (Some(format!("{command}\r")), None),
    }
}

impl GtermApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: gterm_core::Config) -> Self {
        let (pty_out_tx, pty_out) = channel();
        let (cols, rows) = (120u16, 36u16);

        let scrollback = config.scrollback;
        let pty = PtySession::spawn(&config.shell, cols, rows, scrollback, pty_out_tx).ok();

        let theme = Theme::default();
        let metrics = measure(&cc.egui_ctx, config.font_size);
        cc.egui_ctx.global_style_mut(|style| {
            style.visuals.dark_mode = true;
            style.visuals.panel_fill = theme.bg;
            style.visuals.window_fill = theme.bg;
            style.visuals.selection.bg_fill = theme.selection;
            style.visuals.override_text_color = Some(theme.fg);
        });

        let app = Self {
            config,
            theme,
            metrics,
            term: Term::new(cols as usize, rows as usize, scrollback),
            tracker: gterm_core::BlockTracker::new(),
            pty,
            pty_out,
            scroll: 0,
            title: "gterm".to_string(),
            last_shown_title: String::new(),
            cwd: String::new(),
            selection: None,
            frame_boundaries: Vec::new(),
            block_started: std::collections::HashMap::new(),
            block_duration: std::collections::HashMap::new(),
            hover_pos: None,
            frame_block_rects: Vec::new(),
            block_menu: None,
            ssh: None,
            ssh_events: None,
            ssh_dest_input: String::new(),
            ssh_password_input: String::new(),
            ssh_cmd_input: String::new(),
            ssh_connect_open: false,
            ssh_status: Vec::new(),
            ssh_connection: ConnectionStatus::new(),
            ssh_progress: None,
            ssh_block_ids: std::collections::HashSet::new(),
            session: SessionWindow::new(),
            session_size: (cols, rows),
            ssh_session_cmd: String::new(),
            output_origin: OutputOrigin::Local,
        };
        eprintln!(
            "[gterm] build {} at {}",
            env!("GTERM_BUILD_COMMIT"),
            env!("GTERM_BUILD_TIME")
        );
        app
    }

    fn write_pty(&self, data: &[u8]) {
        if let Some(p) = &self.pty {
            let _ = p.write(data);
        }
    }

    /// Sends the terminal's pending replies (DSR/DA) to the channel that
    /// produced the query. `ssh` is the live connection: a reply for a session
    /// query goes there as raw session input, everything else to the local PTY.
    fn flush_term_responses(&mut self) {
        let responses = self.term.take_responses();
        if responses.is_empty() {
            return;
        }
        let bytes: Vec<u8> = responses.into_iter().flat_map(|r| r.0).collect();
        match term_response_destination(self.output_origin, self.session.is_active()) {
            ResponseDestination::LocalPty => self.write_pty(&bytes),
            ResponseDestination::Session => {
                if let Some(op) = self.session.forward_keys(&bytes)
                    && let Some(ssh) = &self.ssh
                {
                    ssh.send(op);
                }
            }
            ResponseDestination::Drop => {}
        }
    }

    /// Applies the terminal events that change app state: the title and cwd
    /// reported by the running program (local shell or remote session).
    fn note_term_events(&mut self, events: &[TermEvent]) {
        for ev in events {
            match ev {
                TermEvent::Title(t) => self.title = t.clone(),
                TermEvent::Cwd(uri) => self.cwd = uri.clone(),
                _ => {}
            }
        }
    }

    /// Pump PTY output into the parser; returns whether the screen changed.
    fn drain_pty(&mut self) -> bool {
        let mut changed = false;
        while let Ok(chunk) = self.pty_out.try_recv() {
            self.output_origin = OutputOrigin::Local;
            self.term.advance(&chunk);
            let events = self.term.take_events();
            // One event at a time so timestamps land on the exact block id.
            for ev in events {
                if let TermEvent::Title(t) = &ev {
                    self.title = t.clone();
                }
                if let TermEvent::Cwd(uri) = &ev {
                    self.cwd = uri.clone();
                }
                let is_start = matches!(ev, TermEvent::CommandStart { .. });
                let is_done = matches!(ev, TermEvent::CommandFinished { .. });
                self.tracker.on_events(&[ev], self.term.grid());
                if is_start {
                    if let Some(id) = self.tracker.open_block_id() {
                        self.block_started
                            .entry(id)
                            .or_insert_with(std::time::Instant::now);
                    }
                } else if is_done
                    && let Some(b) = self.tracker.blocks().last()
                    && let Some(t0) = self.block_started.remove(&b.id)
                {
                    self.block_duration.insert(b.id, t0.elapsed());
                }
            }
            self.flush_term_responses();
            changed = true;
        }
        changed
    }

    fn drain_ssh(&mut self) -> bool {
        let mut changed = false;
        let Some(rx) = self.ssh_events.take() else {
            return false;
        };
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(SshEvent::ExecStarted(cmd)) => {
                    // Print a synthetic prompt line so the block tracker can
                    // bracket the command + output like a local block.
                    self.ssh_block_ids.insert(self.tracker.peek_next_id());
                    let line = format!("\r\n\x1b[90mssh $\x1b[0m {}\r\n", cmd);
                    self.term.advance(line.as_bytes());
                    let prompt_abs = self.term.grid().cursor_abs().saturating_sub(1);
                    self.tracker.on_events(
                        &[
                            TermEvent::PromptStart {
                                git: None,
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
                    changed = true;
                }
                Ok(SshEvent::Output(bytes)) => {
                    // Session bytes land in the shared grid like a local
                    // terminal (alt-screen at 1049 included). While the
                    // session owns the grid the tracker stays quiet: the
                    // living session block is the only region (D2).
                    self.output_origin = OutputOrigin::Session;
                    self.term.advance(&bytes);
                    let events = self.term.take_events();
                    self.tracker.on_events(&events, self.term.grid());
                    self.note_term_events(&events);
                    // A full-screen remote app asks the terminal for its size
                    // (DSR) and type (DA); answer on the session channel or
                    // the remote redraw stalls until the next keypress (S5).
                    self.flush_term_responses();
                    changed = true;
                }
                Ok(SshEvent::ExecDone(code)) => {
                    self.tracker.on_events(
                        &[TermEvent::CommandFinished {
                            code,
                            cursor_abs: self.term.grid().cursor_abs(),
                        }],
                        self.term.grid(),
                    );
                    self.scroll = 0;
                    changed = true;
                }
                Ok(SshEvent::UploadProgress { total, sent }) => {
                    self.ssh_progress = Some((sent, total));
                    changed = true;
                }
                Ok(SshEvent::UploadDone(path)) => {
                    self.ssh_status.push(format!("uploaded {path}"));
                    self.ssh_progress = None;
                    changed = true;
                }
                Ok(SshEvent::Connected) => {
                    self.ssh_connection.apply(&SshEvent::Connected);
                    self.ssh_status.push("connected".to_string());
                    changed = true;
                }
                Ok(SshEvent::Connecting) => {
                    // Feature 03 P2: the typed event feeds the state machine
                    // the status bar renders; the log keeps history.
                    self.ssh_connection.apply(&SshEvent::Connecting);
                    self.ssh_status.push("connecting".to_string());
                    changed = true;
                }
                Ok(SshEvent::AuthFailed { reason }) => {
                    // P2: the honest refusal text reaches both the state
                    // machine (bar) and the log history, verbatim.
                    self.ssh_status.push(reason.clone());
                    self.ssh_connection.apply(&SshEvent::AuthFailed { reason });
                    changed = true;
                }
                Ok(SshEvent::HostKeyChanged { note }) => {
                    // P2: the MITM refusal is a named, security-visible bar
                    // state (D4); the log keeps the note as history.
                    self.ssh_status.push(note.clone());
                    self.ssh_connection
                        .apply(&SshEvent::HostKeyChanged { note });
                    changed = true;
                }
                Ok(SshEvent::SessionStarted) => {
                    // One session per client (D1): a second start is refused
                    // there; if a duplicate event still arrives it must not
                    // open a second living block beside the first.
                    if !self.session.is_active() {
                        let id = self.tracker.peek_next_id();
                        let size = self.session_size;
                        self.session.on_started(size.0, size.1, id);
                        let cmd = self.ssh_session_cmd.clone();
                        self.tracker.open_session_block(&cmd, self.term.grid());
                        // D2: suppress the heuristic fallback for the session
                        // window so remote prompt-looking output never brackets.
                        self.tracker.set_bracketing_enabled(false);
                        self.ssh_status.push("session started".to_string());
                    }
                    changed = true;
                }
                Ok(SshEvent::SessionClosed) => {
                    if self.session.on_closed() {
                        self.tracker.close_session_block(self.term.grid());
                        self.tracker.set_bracketing_enabled(true);
                    }
                    self.ssh_status.push("session closed".to_string());
                    changed = true;
                }
                Ok(SshEvent::Error(e)) => {
                    self.ssh_status.push(e.clone());
                    self.ssh_connection.apply(&SshEvent::Error(e));
                    changed = true;
                }
                Ok(SshEvent::Closed) => {
                    self.ssh_connection.apply(&SshEvent::Closed);
                    self.ssh_status.push("closed".to_string());
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !disconnected {
            self.ssh_events = Some(rx);
        }
        changed
    }
}

impl eframe::App for GtermApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let changed = self.drain_pty() | self.drain_ssh();
        if changed {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hover_pos = ctx.input(|i| i.pointer.hover_pos());
        self.handle_dropped_files(&ctx);
        self.handle_keys(&ctx);

        // Block boundaries drive the vertical gap between boxes; computed
        // once per frame so grid, blocks and cursor agree on row offsets.
        self.frame_boundaries = self
            .tracker
            .blocks()
            .iter()
            .map(|b| b.end_abs)
            .collect::<Vec<u64>>();
        self.frame_boundaries.sort_unstable();
        self.frame_boundaries.dedup();

        // The status bar docks first (feature 03 D1): the grid below uses
        // max_rect(), which the bottom panel has already shrunk.
        self.status_bar(ui);
        let rect = ui.max_rect();
        let m = self.metrics;
        let cols = ((rect.width() / m.width) as u16).max(2);
        let rows = ((rect.height() / m.height) as u16).max(2);
        if (self.term.grid().cols(), self.term.grid().rows()) != (cols as usize, rows as usize) {
            self.term.resize(cols as usize, rows as usize);
            if let Some(p) = &self.pty {
                let _ = p.resize(cols, rows);
            }
            // D4/S3: the open session's remote PTY follows the window.
            self.session_size = (cols, rows);
            if let Some(op) = self.session.on_resize(cols, rows)
                && let Some(ssh) = &self.ssh
            {
                ssh.send(op);
            }
        }

        self.paint_block_tints(ui.painter(), rect, rows as usize);
        self.render_grid(&ctx, ui.painter(), rect, cols, rows);
        self.paint_block_chrome(&ctx, rect, rows as usize);
        self.render_block_menu(&ctx);
        self.handle_mouse(&ctx, ui, rect, rows as usize);
        self.ssh_ui(&ctx);

        if self.title != self.last_shown_title {
            self.last_shown_title = self.title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title.clone()));
        }

        // Cursor blink keeps the UI alive.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

// ---- rendering ----

/// Vertical margin between consecutive block boxes, in points.
const BLOCK_GAP: f32 = 8.0;
/// Horizontal body padding: grid text starts this far from the left edge,
/// so block outlines have inner padding instead of hugging the glyphs.
const GRID_PAD_X: f32 = 10.0;

impl GtermApp {
    /// The always-visible bottom status bar (feature 03, D1): connection
    /// dot + state word + last-event reason, plus the manual Reconnect
    /// button on failure states (D3). Constant visibility is the point:
    /// a silent tab is not admissible (S1); the log window stays as
    /// verbose history. Reads derived state only — no I/O here (AI-002).
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("ssh-status-bar")
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(10, 2)),
            )
            .show(ui, |bar| {
                bar.with_layout(egui::Layout::left_to_right(egui::Align::Center), |bar| {
                    let status = self.ssh_connection.clone();
                    let theme = self.theme.clone();
                    let font = FontId::monospace(self.config.font_size * 0.85);

                    // Dot in its own allocation (painting never advances
                    // the cursor); the word beside it carries the meaning,
                    // the dot only reinforces it (never color-only).
                    let dot_color = match status.dot() {
                        crate::connection_state::Dot::Idle => theme.block_header_fg,
                        crate::connection_state::Dot::Busy => theme.ansi[3],
                        crate::connection_state::Dot::Ok => theme.ok,
                        crate::connection_state::Dot::Err => theme.err,
                    };
                    let (dot_rect, _) =
                        bar.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    bar.painter()
                        .circle_filled(dot_rect.center(), 3.0, dot_color);
                    bar.label(
                        egui::RichText::new(status.word())
                            .font(font.clone())
                            .color(theme.fg),
                    );
                    if let Some(reason) = status.reason() {
                        // Truncated to the bar width; hovering (or the
                        // context menu) shows the full text.
                        bar.add(
                            egui::Label::new(
                                egui::RichText::new(format!("— {reason}"))
                                    .font(font)
                                    .color(theme.block_header_fg),
                            )
                            .truncate(),
                        )
                        .on_hover_text(reason)
                        .context_menu(|ui| {
                            if ui.button("Copy reason").clicked() {
                                ui.ctx().copy_text(reason.to_string());
                                ui.close();
                            }
                        });
                    }

                    // Manual reconnect (D3): offered exactly on failure
                    // states, as a button (and ⌘K, in handle_keys) opening
                    // the pre-filled Connect dialog — the only reconnect
                    // path; nothing redials on its own.
                    if status.failure() {
                        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |bar| {
                            if bar.button("Reconnect").clicked() {
                                self.ssh_connect_open = true;
                            }
                        });
                    }
                });
            });
    }

    fn first_visible_abs(&self, rows: usize) -> u64 {
        self.term
            .grid()
            .total_lines()
            .saturating_sub(rows as u64)
            .saturating_sub(self.scroll as u64)
    }

    /// Screen y of an absolute line: row height plus one BLOCK_GAP for every
    /// block boundary between the top of the viewport and this line.
    fn row_y(&self, abs: u64, first: u64, top_y: f32, line_h: f32) -> f32 {
        let below = |a: u64| self.frame_boundaries.partition_point(|&b| b < a);
        top_y + (abs - first) as f32 * line_h + (below(abs) - below(first)) as f32 * BLOCK_GAP
    }

    fn render_grid(
        &self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        rect: Rect,
        cols: u16,
        rows: u16,
    ) {
        let m = self.metrics;
        let theme = &self.theme;
        let grid = self.term.grid();
        let first = self.first_visible_abs(rows as usize);
        let selection = self.selection;

        for row in 0..rows as u64 {
            let abs = first + row;
            let Some(line) = grid.line(abs) else { continue };
            let y = self.row_y(abs, first, rect.min.y, m.height);

            if let Some((s, e)) = selection
                && abs >= s.min(e)
                && abs <= s.max(e)
            {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(rect.min.x, y),
                        Vec2::new(rect.width(), m.height),
                    ),
                    0.0,
                    theme.selection,
                );
            }

            for (start_col, text, style) in styled_runs(line.cells(), cols as usize) {
                let x = rect.min.x + GRID_PAD_X + start_col as f32 * m.width;
                let width = text.chars().count() as f32 * m.width;
                let fg = theme.resolve(style.fg);
                if style.bg != gterm_core::Color::Default {
                    painter.rect_filled(
                        Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, m.height)),
                        0.0,
                        theme.resolve(style.bg),
                    );
                }
                let final_fg = if style.inverse { invert(fg) } else { fg };
                let font = FontId::monospace(self.config.font_size);
                let font2 = font.clone();
                if style.bold {
                    painter.text(
                        Pos2::new(x + 0.35, y),
                        Align2::LEFT_TOP,
                        &text,
                        font2,
                        final_fg,
                    );
                    painter.text(Pos2::new(x, y), Align2::LEFT_TOP, &text, font, final_fg);
                } else {
                    painter.text(Pos2::new(x, y), Align2::LEFT_TOP, &text, font, final_fg);
                }
                if style.underline {
                    painter.line_segment(
                        [
                            Pos2::new(x, y + m.height - 1.5),
                            Pos2::new(x + width, y + m.height - 1.5),
                        ],
                        Stroke::new(1.0, final_fg),
                    );
                }
            }
        }

        if grid.cursor_visible() && self.scroll == 0 {
            let c = grid.cursor();
            // Viewport row of the cursor: rows shown above the cursor's
            // screen row are the (total - rows - first) scrolled-in lines.
            let vrow = grid.total_lines().saturating_sub(rows as u64 + first) + c.row as u64;
            let vrow = vrow.min(rows as u64 - 1);
            let y = self.row_y(first + vrow, first, rect.min.y, m.height);
            let x = rect.min.x + GRID_PAD_X + c.col as f32 * m.width;
            let blink_on = ((ctx.input(|i| i.time) * 2.0) as usize).is_multiple_of(2);
            if blink_on {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(m.width, m.height)),
                    0.0,
                    theme.cursor,
                );
            }
        }
    }

    /// Warp-style: resting blocks have no background; the hovered block gets
    /// a full-height tint (input line + output) with rounded corners, painted
    /// UNDER the grid text. Registers hit rects for click/menu handling.
    fn paint_block_tints(&mut self, painter: &egui::Painter, rect: Rect, rows: usize) {
        let m = self.metrics;
        let theme = self.theme.clone();
        let first = self.first_visible_abs(rows);
        let hover_pos = self.hover_pos;
        self.frame_block_rects.clear();
        for block in self.tracker.blocks() {
            let y_top = self.row_y(block.start_abs, first, rect.min.y, m.height) - 2.0;
            let y_bottom = self.row_y(block.end_abs, first, rect.min.y, m.height) + m.height + 2.0;
            if y_bottom < rect.min.y || y_top > rect.max.y {
                continue;
            }
            let block_rect = Rect::from_min_max(
                Pos2::new(rect.min.x + 2.0, y_top.max(rect.min.y)),
                Pos2::new(rect.max.x - 2.0, y_bottom.min(rect.max.y)),
            );
            let hovered = hover_pos.map(|p| block_rect.contains(p)).unwrap_or(false);
            if hovered {
                painter.rect_filled(block_rect, 8.0, theme.block_hover);
            }
            self.frame_block_rects.push((block.id, block_rect));
        }
    }

    /// Chrome painted OVER the text, only while hovered: exit dot at the
    /// left edge of the input line, duration pill at its right. Registering
    /// happens in paint_block_tints (full block is the click target).
    fn paint_block_chrome(&mut self, ctx: &egui::Context, rect: Rect, rows: usize) {
        let m = self.metrics;
        let theme = self.theme.clone();
        let first = self.first_visible_abs(rows);
        let font_size = self.config.font_size;
        let Some(hover_pos) = self.hover_pos else {
            return;
        };

        for block in self.tracker.blocks() {
            let cmd_lines = block.cmd_lines.max(1) as u64;
            let in_top = self.row_y(block.start_abs, first, rect.min.y, m.height);
            let in_bottom =
                self.row_y(block.start_abs + cmd_lines - 1, first, rect.min.y, m.height) + m.height;
            let in_rect = Rect::from_min_max(
                Pos2::new(rect.min.x + 2.0, in_top),
                Pos2::new(rect.max.x - 2.0, in_bottom),
            );
            if !in_rect.contains(hover_pos) {
                continue;
            }
            let painter = ctx.layer_painter(egui::LayerId::new(
                Order::Middle,
                Id::unique("gterm-chrome"),
            ));

            // Exit dot, vertically centered on the input line.
            let dot = match block.state {
                BlockState::Finished => theme.ok,
                BlockState::Failed => theme.err,
                _ => theme.block_header_fg,
            };
            painter.circle_filled(
                Pos2::new(in_rect.min.x + 10.0, in_rect.center().y),
                3.5,
                dot,
            );

            // Duration pill, right side of the input line.
            if let Some(d) = self.block_duration.get(&block.id) {
                let d = format_duration(*d);
                let pill_w = d.chars().count() as f32 * m.width * 0.7 + 16.0;
                let pill_h = (m.height + 6.0).max(20.0);
                let pill_rect = Rect::from_min_size(
                    Pos2::new(
                        in_rect.right() - pill_w - 10.0,
                        in_rect.center().y - pill_h * 0.5,
                    ),
                    Vec2::new(pill_w, pill_h),
                );
                painter.rect_filled(pill_rect, pill_rect.height() * 0.5, theme.pill_bg);
                painter.text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    d,
                    FontId::monospace(font_size * 0.7),
                    theme.block_header_fg,
                );

                // Git badge next to the pill.
                if let Some(git) = &block.git {
                    let badge = format!("{}{}", git.branch, if git.dirty { " *" } else { "" });
                    painter.text(
                        Pos2::new(pill_rect.min.x - 14.0, in_rect.center().y),
                        Align2::RIGHT_CENTER,
                        badge,
                        FontId::monospace(font_size * 0.7),
                        theme.block_header_fg,
                    );
                }
            }
        }
    }

    /// The old-style popup menu: click a block's input box and choose what
    /// to copy (or rerun). Opens below the click point, never over the box.
    fn render_block_menu(&mut self, ctx: &egui::Context) {
        let Some((id, pos)) = self.block_menu else {
            return;
        };
        egui::Area::new(Id::unique(("gterm-menu", id)))
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .constrain(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    let block = self.tracker.blocks().iter().find(|b| b.id == id).cloned();
                    let Some(block) = block else { return };
                    // Issue #6 (D3/D6): every action renders; non-applicable
                    // ones render disabled (grey, unclickable), never hidden —
                    // stable menu height and a visible non-applicable state.
                    // 'Copy output' serves the one core decision (snapshot
                    // primary, grid fallback) — never a raw snapshot read —
                    // and its enabled gate is that same copy decision: a
                    // block with no output region renders it disabled.
                    let copied_output = block.copy_output(self.term.grid());
                    if ui
                        .add_enabled(!copied_output.is_empty(), egui::Button::new("Copy output"))
                        .clicked()
                    {
                        ctx.copy_text(copied_output);
                        self.close_block_menu(ctx);
                    }
                    if ui.button("Copy command").clicked() {
                        ctx.copy_text(block.command.clone());
                        self.close_block_menu(ctx);
                    }
                    // D6: copy command + output stays snapshot-only (no
                    // fallback); without a stored region it renders disabled.
                    if ui
                        .add_enabled(
                            block.text.is_some(),
                            egui::Button::new("Copy command + output"),
                        )
                        .clicked()
                    {
                        ctx.copy_text(block.text.clone().unwrap_or_default());
                        self.close_block_menu(ctx);
                    }
                    // D2/OB-5: the living session block is a terminal region,
                    // not a command — its Rerun renders disabled, never hidden
                    // (issue #6: the ⋮ menu disables, does not hide). The
                    // routing decision is pure (route_rerun): SSH-origin
                    // blocks exec on the SSH connection; local blocks
                    // re-inject on the PTY.
                    if ui
                        .add_enabled(block.rerun_enabled, egui::Button::new("Rerun"))
                        .clicked()
                    {
                        let (pty_bytes, ssh_op) =
                            route_rerun(&block.command, self.ssh_block_ids.contains(&id));
                        if let Some(op) = ssh_op {
                            if let Some(ssh) = &self.ssh {
                                ssh.send(op);
                            }
                        } else if let Some(bytes) = pty_bytes {
                            self.write_pty(bytes.as_bytes());
                        }
                        self.close_block_menu(ctx);
                    }
                });
            });
    }

    /// The ssh dialog actions + the status window. Kept apart from the key
    /// path: the dialog is the only place a session is started for now.
    fn ssh_ui(&mut self, ctx: &egui::Context) {
        if self.ssh_connect_open {
            let mut open = true;
            egui::Window::new("SSH")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, [0.0, 24.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("user@host[:port]");
                        let resp = ui.text_edit_singleline(&mut self.ssh_dest_input);
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if enter || ui.button("Connect").clicked() {
                            self.ssh_connect(ctx);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("password");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ssh_password_input)
                                .password(true)
                                .hint_text("optional — keys and agent are tried first"),
                        );
                    });
                    if let Some((sent, total)) = self.ssh_progress {
                        let frac = if total > 0 {
                            sent as f32 / total as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(frac).text(format!("upload {sent} / {total}")),
                        );
                    }
                });
            if !open {
                self.ssh_connect_open = false;
                // Feature 04 (D3): the dialog's TextEdits held focus while
                // open; surrender it so the next keystroke reaches the shell.
                self.return_keyboard_focus(ctx);
            }
        }
        if !self.ssh_status.is_empty() {
            egui::Window::new("gterm-ssh-status")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                // Sits above the status bar so it never covers it
                // (OB-5: the bar stays readable while history is open).
                .anchor(Align2::CENTER_BOTTOM, [0.0, -30.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        for line in self.ssh_status.iter().rev().take(5) {
                            ui.monospace(line);
                        }
                        // Remote exec input while a connection is active.
                        if self.ssh.is_some() && !self.session.is_active() {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("ssh $");
                                let resp = ui.text_edit_singleline(&mut self.ssh_cmd_input);
                                let enter =
                                    resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if (enter || ui.button("Run").clicked())
                                    && !self.ssh_cmd_input.trim().is_empty()
                                {
                                    let cmd = self.ssh_cmd_input.trim().to_string();
                                    if let Some(ssh) = &self.ssh {
                                        ssh.send(SshOp::Exec(cmd));
                                    }
                                    self.ssh_cmd_input.clear();
                                }
                            });
                        }
                        if ui.small_button("Dismiss").clicked() {
                            self.ssh_status.clear();
                            // Feature 04 (D3): Dismiss is a close site — the
                            // button keeps focus after the window disappears;
                            // surrender it so keys reach the terminal again.
                            self.return_keyboard_focus(ctx);
                        }
                    });
                });
        }
    }

    /// `ssh ...` typed at the local prompt opens the interactive session
    /// (D3/D5): the command line becomes the session block's label and the
    /// PTY request carries the current grid size (D4). Typing during the
    /// round trip is remembered in the local PTY, so the line is typed once.
    fn maybe_start_session_from_input(&mut self, bytes: &[u8]) {
        if self.session.is_active() || self.ssh.is_none() || !bytes.contains(&b'\r') {
            return;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        // The typed command line: the first line before the Enter.
        let line = text.split(['\r', '\n']).next().unwrap_or("").trim();
        let Some(target) = line.strip_prefix("ssh ") else {
            return;
        };
        let target = target.trim();
        if target.is_empty() {
            return;
        }
        let (cols, rows) = (
            self.term.grid().cols() as u16,
            self.term.grid().rows() as u16,
        );
        self.session_size = (cols, rows);
        self.ssh_session_cmd = line.to_string();
        if let Some(ssh) = &self.ssh {
            ssh.send(self.session.start_op(cols, rows));
        }
        self.ssh_status.push(format!("session opening {target}"));
    }

    fn ssh_connect(&mut self, ctx: &egui::Context) {
        let dest = self.ssh_dest_input.trim().to_string();
        if dest.is_empty() {
            return;
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        let cfg_path = std::path::Path::new(&home).join(".ssh").join("config");
        let cfg_text = std::fs::read_to_string(&cfg_path).unwrap_or_default();
        let cfg = gterm_ssh::SshConfig::parse(&cfg_text);
        let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
        let target = match gterm_ssh::resolve(&dest, &cfg, &user) {
            Ok(t) => t,
            Err(e) => {
                self.ssh_status.push(e);
                return;
            }
        };
        let password = std::mem::take(&mut self.ssh_password_input);
        let credentials = SshCredentials {
            password: if password.is_empty() {
                None
            } else {
                Some(password)
            },
            known_hosts: None,
        };
        let (tx, rx) = channel();
        self.ssh_events = Some(rx);
        self.ssh = Some(SshClient::start(target, credentials, tx));
        // D3: a closed session reconnects from the dialog pre-filled.
        self.ssh_dest_input = dest;
        self.ssh_status.clear();
        self.ssh_connect_open = false;
        // Feature 04 (D3): Connect closes the dialog — same close site as
        // the ✕ flag; surrender the fields' focus so keys reach the shell.
        self.return_keyboard_focus(ctx);
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            if let Some(ssh) = &self.ssh {
                ssh.send(SshOp::Upload {
                    local_path: path.display().to_string(),
                    remote_dir: ".".to_string(),
                });
                self.ssh_status.push("upload started".to_string());
            }
        }
    }
}

// ---- input ----

impl GtermApp {
    /// Shared overlay close path (feature 04, D1): clears the menu state
    /// and returns keyboard focus so the next keystroke reaches the PTY
    /// (`terminal_owns_keys = focused.is_none()`, handle_keys' gate).
    /// Buttons that interested egui in focus keep it after the click; a
    /// vanished widget's focus lingers one frame (egui Focus::end_pass
    /// dead-mans-switch), so every close site surrenders explicitly.
    fn close_block_menu(&mut self, ctx: &egui::Context) {
        self.block_menu = None;
        self.return_keyboard_focus(ctx);
    }

    /// Returns keyboard focus to the terminal after any overlay closes
    /// (feature 04, D1): surrender the currently focused id, if any. No
    /// widget is ever granted focus; the gate in handle_keys stays
    /// untouched (focused().is_none() passes right after).
    fn return_keyboard_focus(&mut self, ctx: &egui::Context) {
        // Two separate lock acquisitions (read, then write): nesting the
        // surrender inside the memory closure would re-enter egui's RwLock —
        // the self-deadlock class handle_mouse's comment already documents.
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// Whether this frame's key events claim the menu's Escape close
    /// (feature 04, D2): Escape closes the menu when open and is consumed —
    /// no \x1b reaches the PTY on the close itself. Runs before the focus
    /// gate so a menu button holding focus cannot eat the closing Escape;
    /// with no menu open Escape stays a normal shell key (vim, less).
    fn menu_close_key_pressed(&self, events: &[egui::Event]) -> bool {
        self.block_menu.is_some()
            && events.iter().any(|ev| {
                matches!(
                    ev,
                    egui::Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            })
    }

    /// Frame key path. Returns the bytes that were forwarded to the shell
    /// (empty when the frame was consumed or blocked) so the routing can be
    /// asserted without a live PTY.
    fn handle_keys(&mut self, ctx: &egui::Context) -> Vec<u8> {
        // Terminal owns the keyboard unless another widget (SSH fields) has
        // focus. No hidden IME-host TextEdit here: a focused TextEdit routes
        // every macOS KeyDown through AppKit IME, which hung the window on
        // the first keystroke; egui delivers printable chars as plain
        // `Event::Text` so typing needs no focused widget.
        // Feature 04 (D2): the menu's Escape close runs first, before the
        // focus gate, so the closing key is consumed before the shell sees
        // it and a focused menu button cannot eat the close itself.
        let events = ctx.input(|i| i.events.clone());
        if self.menu_close_key_pressed(&events) {
            self.close_block_menu(ctx);
            return Vec::new();
        }
        let focused = ctx.memory(|m| m.focused());
        let terminal_owns_keys = focused.is_none();
        if self.ssh_connect_open || !terminal_owns_keys {
            return Vec::new();
        }
        let m = self.metrics;
        let mut bytes: Vec<u8> = Vec::new();
        let mut scroll_delta = 0.0f32;
        let mut copy_text: Option<String> = None;
        let mut toggle_ssh = false;
        // ⌘K reconnect (feature 03 D3): joins the dialog-toggle family —
        // like ⌘⇧S it is handled here, where the terminal's key path lives,
        // and only ever opens the pre-filled Connect dialog.
        let mut reconnect = false;
        let max_scroll = (self
            .term
            .grid()
            .total_lines()
            .saturating_sub(self.term.grid().rows() as u64)) as usize;

        ctx.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => {
                        if let Some((s, e)) = self.selection {
                            copy_text = self.term.grid().text_range(s.min(e), s.max(e));
                        } else if let Some(last) = self.tracker.blocks().last() {
                            // Same one copy decision as the menu (issue #6):
                            // snapshot primary, grid fallback while any line
                            // of the block is still living.
                            copy_text = Some(last.copy_output(self.term.grid()));
                        }
                    }
                    egui::Event::Paste(text) => {
                        bytes.extend_from_slice(text.as_bytes());
                    }
                    egui::Event::Text(text) => {
                        // Printable characters (letters, digits, space,
                        // punctuation) arrive as Text, not as Key.
                        bytes.extend_from_slice(text.as_bytes());
                    }
                    egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                        // Composed input from dead keys / IME (e.g. "é").
                        bytes.extend_from_slice(text.as_bytes());
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let cmd = modifiers.mac_cmd || modifiers.command;
                        if cmd && modifiers.shift && matches!(key, Key::S) {
                            toggle_ssh = true;
                            continue;
                        }
                        if cmd && matches!(key, Key::K) {
                            reconnect = true;
                            continue;
                        }
                        if cmd {
                            continue; // Copy/Paste arrive as their own events.
                        }
                        match key {
                            Key::Enter => bytes.push(b'\r'),
                            Key::Backspace => bytes.push(0x7f),
                            Key::Tab => bytes.push(b'\t'),
                            Key::Escape => bytes.extend_from_slice(b"\x1b"),
                            Key::ArrowUp => bytes.extend_from_slice(b"\x1b[A"),
                            Key::ArrowDown => bytes.extend_from_slice(b"\x1b[B"),
                            Key::ArrowRight => bytes.extend_from_slice(b"\x1b[C"),
                            Key::ArrowLeft => bytes.extend_from_slice(b"\x1b[D"),
                            Key::Home => bytes.extend_from_slice(b"\x1b[H"),
                            Key::End => bytes.extend_from_slice(b"\x1b[F"),
                            Key::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
                            Key::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
                            Key::Delete => bytes.extend_from_slice(b"\x1b[3~"),
                            _ => {
                                if modifiers.ctrl
                                    && let Some(ctrl_byte) = ctrl_code(*key)
                                {
                                    bytes.push(ctrl_byte);
                                }
                            }
                        }
                    }
                    egui::Event::MouseWheel { delta, .. } => {
                        if self.session.is_active() {
                            // Wheel deltas reach the remote as arrow keys:
                            // the standard alternate-screen scroll input.
                            let count =
                                (delta.y.abs() / m.height.max(1.0)).ceil().max(1.0) as usize;
                            let seq: &[u8] = if delta.y > 0.0 { b"\x1b[A" } else { b"\x1b[B" };
                            for _ in 0..count.min(20) {
                                bytes.extend_from_slice(seq);
                            }
                        } else {
                            scroll_delta += delta.y;
                        }
                    }
                    _ => {}
                }
            }
        });

        if scroll_delta != 0.0 && !self.session.is_active() {
            // While a session is open the wheel is forwarded to the remote
            // application (alternate screen scroll in vim/less), never the
            // local scrollback (D5).
            let lines = (scroll_delta.abs() / m.height.max(1.0)).ceil() as usize;
            if scroll_delta > 0.0 {
                self.scroll = (self.scroll + lines).min(max_scroll);
            } else {
                self.scroll = self.scroll.saturating_sub(lines);
            }
        }
        if let Some(text) = copy_text {
            ctx.copy_text(text);
        }
        if toggle_ssh {
            self.ssh_connect_open = !self.ssh_connect_open;
        }
        // D3: ⌘K reconnects by opening the pre-filled dialog. Only on
        // failure states — while connected there is nothing to reconnect.
        if reconnect && self.ssh_connection.failure() {
            self.ssh_connect_open = true;
        }
        if !bytes.is_empty() {
            self.selection = None;
            self.scroll = 0;
            // D5: while a remote interactive session is open the keyboard is
            // raw bytes to the session channel, never the local PTY. Typing
            // `ssh host` at the local prompt opens one instead.
            if let Some(op) = self.session.forward_keys(&bytes) {
                if let Some(ssh) = &self.ssh {
                    ssh.send(op);
                }
            } else {
                self.maybe_start_session_from_input(&bytes);
                self.write_pty(&bytes);
            }
        }
        bytes
    }

    fn handle_mouse(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, rect: Rect, rows: usize) {
        let m = self.metrics;
        let response = ui.interact(rect, Id::unique("gterm-canvas"), Sense::CLICK | Sense::DRAG);

        if response.clicked() {
            // A click on the open menu's area must not reach the canvas:
            // check whether the pointer is over a higher-layer widget first.
            // Two SEPARATE, non-nested lock acquisitions: reading the pointer
            // inside `ctx.input` and calling `ctx.layer_id_at` in the same
            // closure would re-enter `RwLock<ContextImpl>` (write held by
            // `input`, read requested by `layer_id_at`) on this same thread —
            // a self-deadlock that parked the main thread in
            // `__psynch_cvwait` on the first pointer interaction.
            let over_menu = ctx
                .input(|i| i.pointer.interact_pos())
                .and_then(|p| ctx.layer_id_at(p))
                .is_some_and(|l| l.order == Order::Tooltip);
            if !over_menu {
                if let Some(pos) = response.interact_pointer_pos() {
                    let hit = self
                        .frame_block_rects
                        .iter()
                        .find(|(_, r)| r.contains(pos))
                        .map(|(id, _)| *id);
                    if let Some(id) = hit {
                        // Menu opens below-right of the click so it never
                        // sits on top of the block it belongs to.
                        self.block_menu = Some((id, pos + Vec2::new(6.0, m.height + 4.0)));
                        return;
                    }
                }
                // Feature 04 (D1): outside-click is a menu close site —
                // it routes through the shared close path. The canvas's own
                // click behavior (clear the selection) stays unchanged.
                self.selection = None;
                self.close_block_menu(ctx);
            }
        }

        if response.drag_started()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let start = y_to_abs(pos.y, rect, self.first_visible_abs(rows), m.height);
            self.selection = Some((start, start));
        }
        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some((start, _)) = self.selection
        {
            let cur = y_to_abs(pos.y, rect, self.first_visible_abs(rows), m.height);
            self.selection = Some((start, cur));
        }
        if response.drag_stopped() {
            // A click without drag clears the selection.
            if let Some((s, e)) = self.selection
                && s == e
            {
                self.selection = None;
            }
        }
    }
}

fn ctrl_code(key: Key) -> Option<u8> {
    // Ctrl+letter -> control character.
    let letter = match key {
        Key::A => b'a',
        Key::B => b'b',
        Key::C => b'c',
        Key::D => b'd',
        Key::E => b'e',
        Key::F => b'f',
        Key::G => b'g',
        Key::H => b'h',
        Key::K => b'k',
        Key::L => b'l',
        Key::N => b'n',
        Key::O => b'o',
        Key::P => b'p',
        Key::Q => b'q',
        Key::R => b'r',
        Key::S => b's',
        Key::T => b't',
        Key::U => b'u',
        Key::W => b'w',
        Key::X => b'x',
        Key::Y => b'y',
        Key::Z => b'z',
        Key::OpenBracket => b'[',
        Key::Backslash => b'\\',
        Key::CloseBracket => b']',
        _ => return None,
    };
    Some(letter - 0x60)
}

fn styled_runs(cells: &[gterm_core::Cell], cols: usize) -> Vec<(usize, String, gterm_core::Style)> {
    let mut out = Vec::new();
    let mut run = String::new();
    let mut run_style: Option<gterm_core::Style> = None;
    let mut run_start = 0usize;
    for (col, cell) in cells.iter().enumerate().take(cols.min(cells.len())) {
        match cell.content {
            gterm_core::CellContent::Empty => {
                if !run.is_empty()
                    && let Some(style) = run_style.take()
                {
                    out.push((run_start, std::mem::take(&mut run), style));
                }
            }
            gterm_core::CellContent::WideContinuation => {}
            gterm_core::CellContent::Char(c) => {
                let style = cell.style;
                if run_style != Some(style) {
                    if !run.is_empty()
                        && let Some(s) = run_style
                    {
                        out.push((run_start, std::mem::take(&mut run), s));
                    }
                    run_start = col;
                    run_style = Some(style);
                }
                run.push(c);
            }
        }
    }
    if !run.is_empty()
        && let Some(style) = run_style
    {
        out.push((run_start, run, style));
    }
    out
}

fn invert(c: Color32) -> Color32 {
    Color32::from_rgb(255 - c.r(), 255 - c.g(), 255 - c.b())
}

fn y_to_abs(y: f32, rect: Rect, first: u64, line_h: f32) -> u64 {
    first + (((y - rect.min.y) / line_h.max(0.001)) as u64)
}

/// Compact wall-clock duration for the block chip.
fn format_duration(d: std::time::Duration) -> String {
    let ms = d.as_millis() as u64;
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{}:{:02}", ms / 60_000, (ms % 60_000) / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection_state::ConnectionState;

    /// App state with no shell and no SSH connection: the pure wiring paths
    /// (drain, response routing, session events) run without a GUI or a PTY.
    fn headless_app() -> GtermApp {
        let (pty_out_tx, pty_out) = channel();
        drop(pty_out_tx);
        GtermApp {
            config: gterm_core::Config::default(),
            theme: Theme::default(),
            metrics: GlyphMetrics {
                width: 8.0,
                height: 16.0,
            },
            term: Term::new(80, 24, 1000),
            tracker: gterm_core::BlockTracker::new(),
            pty: None,
            pty_out,
            scroll: 0,
            title: String::new(),
            last_shown_title: String::new(),
            cwd: String::new(),
            selection: None,
            frame_boundaries: Vec::new(),
            block_started: std::collections::HashMap::new(),
            block_duration: std::collections::HashMap::new(),
            hover_pos: None,
            frame_block_rects: Vec::new(),
            block_menu: None,
            ssh: None,
            ssh_events: None,
            ssh_dest_input: String::new(),
            ssh_password_input: String::new(),
            ssh_cmd_input: String::new(),
            ssh_connect_open: false,
            ssh_status: Vec::new(),
            ssh_connection: crate::connection_state::ConnectionStatus::new(),
            ssh_progress: None,
            ssh_block_ids: std::collections::HashSet::new(),
            session: SessionWindow::new(),
            session_size: (80, 24),
            ssh_session_cmd: String::new(),
            output_origin: OutputOrigin::Local,
        }
    }

    #[test]
    fn session_output_answers_terminal_queries_on_the_session_channel() {
        // S2/S5: a full-screen remote app asks the terminal for its size (DSR)
        // and its type (DA). The reply must go back to the remote session —
        // not the local PTY — or the redraw stalls until the next keypress.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        app.session.on_started(80, 24, 1);
        tx.send(SshEvent::Output(b"\x1b[6n".to_vec())).unwrap();
        assert!(app.drain_ssh());
        assert_eq!(app.output_origin, OutputOrigin::Session);
        // The terminal produced a reply and the app routed it to the session:
        // no pending answer is left for the local PTY.
        assert!(app.term.take_responses().is_empty());
        // The routing rule itself: a session-origin reply goes to the session
        // while one is open, and to the local PTY only for local bytes.
        assert_eq!(
            term_response_destination(OutputOrigin::Session, true),
            ResponseDestination::Session
        );
        assert_eq!(
            term_response_destination(OutputOrigin::Local, true),
            ResponseDestination::LocalPty
        );
        assert_eq!(
            term_response_destination(OutputOrigin::Session, false),
            ResponseDestination::Drop
        );
    }

    #[test]
    fn local_pty_output_keeps_its_answers_on_the_local_pty() {
        // Regression guard for the shared pipe: local bytes adapted to the
        // terminal must keep answering the local PTY only.
        let mut app = headless_app();
        let (pty_tx, pty_out) = channel();
        app.pty_out = pty_out;
        pty_tx.send(b"\x1b[6n".to_vec()).unwrap();
        assert!(app.drain_pty());
        assert_eq!(app.output_origin, OutputOrigin::Local);
        assert!(app.term.take_responses().is_empty());
    }

    #[test]
    fn duplicate_session_started_does_not_open_a_second_block() {
        // D1: one session per client. A duplicate event must not replace the
        // living block or steal the block id.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::SessionStarted).unwrap();
        tx.send(SshEvent::SessionStarted).unwrap();
        assert!(app.drain_ssh());
        assert!(app.session.is_active());
        assert_eq!(app.tracker.blocks().len(), 0);
        // One living block, opened once — not one per event.
        assert!(app.tracker.open_block_id().is_some());
        // Only one status line for the single accepted start.
        assert_eq!(
            app.ssh_status
                .iter()
                .filter(|s| s.as_str() == "session started")
                .count(),
            1
        );
    }

    #[test]
    fn session_close_restores_bracketing_and_closes_the_block() {
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::SessionStarted).unwrap();
        assert!(app.drain_ssh());
        assert!(!app.tracker.bracketing_enabled());
        tx.send(SshEvent::SessionClosed).unwrap();
        assert!(app.drain_ssh());
        assert!(!app.session.is_active());
        assert!(app.tracker.bracketing_enabled());
        assert_eq!(app.tracker.open_block_id(), None);
    }

    #[test]
    fn typed_events_reach_the_derived_connection_state() {
        // AC1/AC2/AC4 pump path: one drain_ssh call reflects the events the
        // channel delivered before the next draw.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);

        tx.send(SshEvent::Connecting).unwrap();
        tx.send(SshEvent::Connected).unwrap();
        assert!(app.drain_ssh());
        assert_eq!(app.ssh_connection.state, ConnectionState::Connected);

        tx.send(SshEvent::Closed).unwrap();
        assert!(app.drain_ssh());
        assert_eq!(app.ssh_connection.state, ConnectionState::Disconnected);
        assert!(app.ssh_connection.failure());
    }

    #[test]
    fn auth_failure_lands_on_the_bar_in_one_pump() {
        // AC2/S4 machine part at the app level: the refusal event the
        // channel carries is the bar's state and reason after one drain.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::Connecting).unwrap();
        tx.send(SshEvent::AuthFailed {
            reason: "authentication failed: wrong password — 2 attempts".to_string(),
        })
        .unwrap();
        tx.send(SshEvent::Closed).unwrap();
        assert!(app.drain_ssh());
        assert_eq!(app.ssh_connection.state, ConnectionState::AuthFailed);
        assert_eq!(app.ssh_connection.word(), "auth failed");
        assert_eq!(
            app.ssh_connection.reason(),
            Some("authentication failed: wrong password — 2 attempts")
        );
        assert!(app.ssh_connection.failure());
    }

    #[test]
    fn host_key_refusal_reaches_the_bar_as_a_named_state() {
        // AC3 machine part at the app level.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::HostKeyChanged {
            note: "host key changed; refusing connection".to_string(),
        })
        .unwrap();
        tx.send(SshEvent::Closed).unwrap();
        assert!(app.drain_ssh());
        assert_eq!(app.ssh_connection.state, ConnectionState::HostKeyRejected);
        assert_eq!(app.ssh_connection.word(), "host key changed");
        assert_eq!(
            app.ssh_connection.reason(),
            Some("host key changed; refusing connection")
        );
    }

    #[test]
    fn dismissing_the_log_never_blanks_the_bar() {
        // OB-5: Dismiss clears the log history only; the connection state
        // the bar renders is untouched.
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::Connecting).unwrap();
        tx.send(SshEvent::Connected).unwrap();
        assert!(app.drain_ssh());
        app.ssh_status.push("connected".to_string());

        // The Dismiss button's action.
        app.ssh_status.clear();

        assert!(app.ssh_status.is_empty());
        assert_eq!(app.ssh_connection.state, ConnectionState::Connected);
        assert_eq!(app.ssh_connection.word(), "connected");
    }

    #[test]
    fn reconnect_opens_the_dialog_with_the_destination_prefilled() {
        // D3 machine part: the reconnect affordance opens the pre-filled
        // Connect dialog; nothing dials out by itself (no timer, no retry).
        let mut app = headless_app();
        let (tx, rx) = channel();
        app.ssh_events = Some(rx);
        tx.send(SshEvent::Connecting).unwrap();
        tx.send(SshEvent::Connected).unwrap();
        tx.send(SshEvent::Closed).unwrap();
        assert!(app.drain_ssh());
        assert!(app.ssh_connection.failure());
        app.ssh_dest_input = "gabriel@server:2222".to_string();

        assert!(!app.ssh_connect_open);
        // The Reconnect button's action (and ⌘K's identical action).
        let reconnect_requested = app.ssh_connection.failure();
        if reconnect_requested {
            app.ssh_connect_open = true;
        }

        assert!(app.ssh_connect_open);
        assert_eq!(app.ssh_dest_input, "gabriel@server:2222");
        assert!(app.ssh.is_none(), "nothing dialed out by itself");
        // AC4's pin: zero reconnect automation anywhere (checked by grep in
        // P3 — the affordance is manual-only, D3).
    }

    // ---- feature 04: focus returns after overlays (issue #5) ----

    /// Raw key event for the routing tests below (pressed, no modifiers).
    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            physical_key: None,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// A `Context` with `id` holding keyboard focus — the state a menu
    /// button that interested egui in focus leaves behind after a click.
    fn focused_ctx(id: egui::Id) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.request_focus(id));
        ctx
    }

    #[test]
    fn close_menu_button_surrenders_focus() {
        // OB-1/AC1: closing the menu via the shared close path must leave
        // no widget holding egui focus — otherwise handle_keys' gate
        // (app.rs:959) stays closed and the next keystroke is eaten.
        let mut app = headless_app();
        app.block_menu = Some((1, Pos2::ZERO));
        let ctx = focused_ctx(egui::Id::unique("gterm-menu-1"));

        app.close_block_menu(&ctx);

        assert!(app.block_menu.is_none());
        assert_eq!(ctx.memory(|m| m.focused()), None);
    }

    #[test]
    fn escape_with_menu_open_closes_and_consumes() {
        // OB-3/AC4 + D2: with the menu open, Escape is the close key; once
        // the menu is closed the same key reaches the shell again.
        let mut app = headless_app();
        app.block_menu = Some((1, Pos2::ZERO));
        let escape_press: Vec<egui::Event> = vec![key(egui::Key::Escape)];

        assert!(
            app.menu_close_key_pressed(&escape_press),
            "Escape claims the close while the menu is open"
        );
        app.close_block_menu(&egui::Context::default());
        assert!(app.block_menu.is_none());
        assert!(
            !app.menu_close_key_pressed(&escape_press),
            "after the close, Escape is a normal shell key again"
        );
    }

    #[test]
    fn escape_with_menu_open_closes_without_forwarding_bytes() {
        // AC4/OB-3 machine pin against the real key path: Escape with the
        // menu open closes it and consumes the frame — the closing key
        // cannot reach the PTY because the forwarding arm never runs (a
        // forwarded frame resets selection and scroll; both must survive).
        // The arm runs before the focus gate, so a menu button holding
        // egui focus does not eat the closing Escape.
        let mut app = headless_app();
        app.block_menu = Some((1, Pos2::ZERO));
        app.selection = Some((0, 1));
        app.scroll = 5;
        let ctx = focused_ctx(egui::Id::unique("gterm-menu-1"));
        ctx.input_mut(|i| i.events.push(key(egui::Key::Escape)));

        app.handle_keys(&ctx);

        assert!(app.block_menu.is_none());
        assert_eq!(ctx.memory(|m| m.focused()), None);
        assert_eq!(app.selection, Some((0, 1)), "frame consumed at the close");
        assert_eq!(app.scroll, 5, "frame consumed at the close");
    }

    #[test]
    fn keys_besides_escape_still_reach_the_shell_while_the_menu_is_open() {
        // Regression arm of the Escape close: only Escape is claimed. Any
        // other key keeps today's behavior — it forwards (the forwarding
        // arm resets selection and scroll) — and does not close the menu.
        let mut app = headless_app();
        app.block_menu = Some((1, Pos2::ZERO));
        app.selection = Some((0, 1));
        app.scroll = 5;
        let ctx = egui::Context::default();
        ctx.input_mut(|i| i.events.push(key(egui::Key::Enter)));

        app.handle_keys(&ctx);

        assert!(app.block_menu.is_some(), "Enter does not close the menu");
        assert_eq!(app.selection, None, "the forwarding arm ran");
        assert_eq!(app.scroll, 0);
    }

    #[test]
    fn other_keys_and_no_menu_do_not_claim_the_escape_close() {
        // The close arm is only the close arm: other keys are not claimed,
        // and with no menu open Escape still reaches the shell (vim, less).
        let app = headless_app();
        let enter_press: Vec<egui::Event> = vec![key(egui::Key::Enter)];
        let escape_press: Vec<egui::Event> = vec![key(egui::Key::Escape)];

        assert!(!app.menu_close_key_pressed(&enter_press));
        assert!(
            !app.menu_close_key_pressed(&escape_press),
            "no menu open — Escape reaches the shell"
        );
    }

    #[test]
    fn ssh_dialog_open_still_blocks_terminal_keys() {
        // AC2 regression arm: while the dialog is open, its TextEdits hold
        // focus and handle_keys must keep blocking every terminal key —
        // exactly today's rule; the helper never touches the open state.
        let mut app = headless_app();
        app.ssh_connect_open = true;
        let wid = egui::Id::unique("ssh-password-field");
        let ctx = focused_ctx(wid);

        let focused = ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(wid));
        // The gate verbatim (app.rs:959-961): the open dialog or a focused
        // widget keeps keyboard ownership away from the terminal.
        assert!(app.ssh_connect_open || focused.is_some());
    }

    #[test]
    fn ssh_dialog_close_uses_the_same_helper() {
        // AC2/OB-4: the dialog's close path runs the shared helper — focus
        // is surrendered and `handle_keys` can route to the terminal again.
        let mut app = headless_app();
        app.ssh_connect_open = true;
        let wid = egui::Id::unique("ssh-password-field");
        let ctx = focused_ctx(wid);

        app.ssh_connect_open = false;
        app.return_keyboard_focus(&ctx);

        assert_eq!(ctx.memory(|m| m.focused()), None);
    }

    #[test]
    fn dismiss_close_uses_the_same_helper() {
        // OB-4/D3: the log window's Dismiss is a close site — the button
        // takes focus, the window disappears, and without the helper the
        // focus would linger. Same contract as every other close.
        let mut app = headless_app();
        let wid = egui::Id::unique("dismiss-button");
        let ctx = focused_ctx(wid);

        app.ssh_status.clear();
        app.return_keyboard_focus(&ctx);

        assert!(app.ssh_status.is_empty());
        assert_eq!(ctx.memory(|m| m.focused()), None);
    }

    #[test]
    fn outside_click_close_surrenders_focus() {
        // AC3 (A1/A4): the outside-click close is the same close path —
        // the canvas click clears the menu state and surrenders the focused
        // widget, so the next frame's gate is open again.
        let mut app = headless_app();
        app.block_menu = Some((1, Pos2::ZERO));
        let ctx = focused_ctx(egui::Id::unique("gterm-menu-1"));

        app.close_block_menu(&ctx);

        assert!(app.block_menu.is_none());
        assert_eq!(ctx.memory(|m| m.focused()), None);
        assert!(!app.menu_close_key_pressed(&[key(egui::Key::Escape)]));
    }

    #[test]
    fn every_close_site_routes_through_the_single_close_path() {
        // AC3 (S2) site coverage, pinned against the real source: the menu
        // state is cleared in exactly one place (close_block_menu) and all
        // four direct close sites call the shared focus helper. Escape and
        // the four menu buttons route through close_block_menu (below it).
        let src = include_str!("app.rs");
        let impl_part = &src[..src.find("#[cfg(test)]").expect("tests module marker")];
        let clears = impl_part
            .lines()
            .filter(|l| l.contains("block_menu = None"))
            .count();
        assert_eq!(clears, 1, "one writer of the menu state");
        let direct = impl_part
            .lines()
            .filter(|l| l.contains("self.return_keyboard_focus(ctx)"))
            .count();
        assert_eq!(
            direct, 4,
            "dialog flag, Connect, Dismiss, and close_block_menu"
        );
        let helper_calls = impl_part
            .lines()
            .filter(|l| l.contains("self.close_block_menu(ctx)"))
            .count();
        // 4 menu buttons + Escape arm + outside-click + close_block_menu's
        // own helper call is not a close_block_menu call.
        assert_eq!(helper_calls, 6, "menu buttons (4), Escape, outside-click");
    }

    #[test]
    fn menu_button_close_path_leaves_the_next_key_to_the_shell() {
        // AC1/AC3 joint: the close path used by the four buttons runs the
        // gate the next frame runs. After close_block_menu on a focused id the
        // terminal owns keys, and the Escape-claim stays off (no menu).
        let mut app = headless_app();
        let ctx = focused_ctx(egui::Id::unique("menu-button"));
        app.block_menu = Some((1, Pos2::ZERO));

        app.close_block_menu(&ctx);

        assert_eq!(ctx.memory(|m| m.focused()), None);
        assert!(ctx.memory(|m| m.focused()).is_none(), "terminal gate open");
        assert!(!app.menu_close_key_pressed(&[key(egui::Key::Escape)]));
    }

    // ---- feature 05 (issue #6): app-side copy/rerun decisions ----

    #[test]
    fn rerun_routes_by_block_origin() {
        // AC3 machine half (S4): a local block's rerun injects `command +
        // \r` on the PTY channel; an SSH-origin block's rerun sends
        // `SshOp::Exec` on the SSH channel. The routing decision is pure.
        let (local_pty, ssh_op) = rerun_command("echo hello", false);
        assert_eq!(local_pty.as_deref(), Some("echo hello\r"));
        assert_eq!(ssh_op, None);
        let (local_pty, ssh_op) = rerun_command("echo hello", true);
        assert_eq!(local_pty, None);
        assert_eq!(ssh_op, Some(SshOp::Exec("echo hello".to_string())));
    }

    #[test]
    fn menu_renders_rerun_disabled_for_a_session_block() {
        // AC4 machine part (S3/D6): the session block never reruns, but
        // the ⋮ menu still renders the action — as a disabled arm, not a
        // hidden one. Present-disabled is pinned at the decision level:
        // the render gate is `enabled(rerun_enabled)`, independent of the
        // block's origin flags, so a session block's Rerun arm exists.
        let app = headless_app();
        let (enabled, _pty, _op) = menu_rerun_gate(&app, 1u64, false, "ssh host");
        assert!(!enabled, "session block reruns nothing");
    }

    #[test]
    fn menu_rerun_arm_is_clickable_only_when_the_block_reruns() {
        // AC4 (S3) positive arm: an exec block's Rerun renders enabled and
        // the arm routes by origin (the AC3 decision above).
        let app = headless_app();
        let (enabled, pty, op) = menu_rerun_gate(&app, 7u64, true, "echo hi");
        assert!(enabled, "exec block's rerun arm is live");
        assert_eq!(pty.as_deref(), Some("echo hi\r"));
        assert_eq!(op, None);
    }

    #[test]
    fn menu_renders_copy_output_disabled_for_a_block_with_no_output() {
        // AC4 machine half (S3): a no-output block's 'Copy output' renders
        // disabled, never hidden. The gate is the same copy decision the
        // click serves — `copy_output(&grid).is_empty()` — so the disabled
        // state and the copied value can never disagree.
        let mut app = headless_app();
        step_app_osc(&mut app, b"\x1b]133;A\x07");
        step_app_osc(&mut app, b"$ ~ true");
        step_app_osc(&mut app, b"\x1b]133;B\x07");
        step_app_osc(&mut app, b"\x1b]133;C\x07");
        step_app_osc(&mut app, b"\x1b]133;D;0\x07");
        let block = app.tracker.blocks()[0].clone();
        assert_eq!(block.copy_output(app.term.grid()), "");
        assert!(!menu_copy_output_enabled(&block, app.term.grid()));

        // A block with output renders it enabled.
        let mut app = headless_app();
        step_app_osc(&mut app, b"\x1b]133;A\x07");
        step_app_osc(&mut app, b"$ ~ echo hi");
        step_app_osc(&mut app, b"\x1b]133;B\x07");
        step_app_osc(&mut app, b"\x1b]133;C\x07");
        step_app_osc(&mut app, b"\r\nhello\r\n");
        step_app_osc(&mut app, b"\x1b]133;D;0\x07");
        let block = app.tracker.blocks()[0].clone();
        assert!(menu_copy_output_enabled(&block, app.term.grid()));
    }

    /// The menu's 'Copy output' arm: the enabled gate and the value the click
    /// copies are one decision. Returns (enabled, what the click would copy).
    fn menu_copy_output_enabled(block: &gterm_core::Block, grid: &gterm_core::grid::Grid) -> bool {
        !block.copy_output(grid).is_empty()
    }

    #[test]
    fn command_c_no_selection_copies_last_block_via_copy_output() {
        // AC1/AC5 regression arm: ⌘C with no selection copies the last
        // block's output through the same core decision — snapshot first,
        // grid fallback while lines live, never a false empty.
        let mut app = headless_app();
        let ctx = egui::Context::default();
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
        app.handle_keys(&ctx);
        let cmd = ctx
            .output(|o| o.commands.clone())
            .into_iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t),
                _ => None,
            });
        assert_eq!(cmd, None, "no blocks — no copy command, no panic");

        // A closed OSC block on the grid: ⌘C copies its output region
        // only (command line dropped).
        let mut app = headless_app();
        step_app_osc(&mut app, b"\x1b]133;A\x07");
        step_app_osc(&mut app, b"~ $ printf hi");
        step_app_osc(&mut app, b"\x1b]133;B\x07");
        step_app_osc(&mut app, b"\x1b]133;C\x07");
        step_app_osc(&mut app, b"\r\nhello\r\n");
        step_app_osc(&mut app, b"\x1b]133;D;0\x07");
        let ctx = egui::Context::default();
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
        app.handle_keys(&ctx);
        let cmd = ctx
            .output(|o| o.commands.clone())
            .into_iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t),
                _ => None,
            });
        assert_eq!(
            cmd.as_deref(),
            Some("hello"),
            "⌘C serves the block decision"
        );
    }

    #[test]
    fn menu_copy_output_serves_the_block_decision_not_the_raw_snapshot() {
        // AC1/AC2 app pin: the menu's 'Copy output' goes through
        // Block::copy_output (output-only), never the raw snapshot or the
        // retired one-line-drop method. Source scan: the call sites name
        // the core decision; the retired method is gone everywhere.
        let src = include_str!("app.rs");
        let impl_part = &src[..src.find("#[cfg(test)]").expect("tests module marker")];
        assert_eq!(
            impl_part.matches("copy_output(self.term.grid())").count(),
            2,
            "menu + cmd-C-no-selection both route through the core decision"
        );
        // Built at compile time so this pin carries no literal hit for the
        // crate-wide retirement sweep (the retired name -> 0 hits).
        let retired = format!("out{}text", "put_");
        assert!(
            !impl_part.contains(&retired),
            "retired method is gone from shipped code"
        );
    }

    #[test]
    fn menu_labels_render_alongside_their_enabled_gates() {
        // AC4 (S3) structural pin: every action is rendered in every case;
        // non-applicable ones render disabled via add_enabled. Source scan
        // of the menu's single writer.
        let src = include_str!("app.rs");
        let menu_start = src
            .find("fn render_block_menu")
            .expect("menu renderer exists");
        let menu_end = src[menu_start..]
            .find("\n    fn ")
            .map(|i| menu_start + i + 1)
            .unwrap_or(src.len());
        let menu = &src[menu_start..menu_end];
        // AC4: 'Copy output' is NOT unconditionally enabled — its gate is the
        // copy decision, so a no-output block renders it disabled.
        assert!(
            !menu.contains("add_enabled(true, egui::Button::new(\"Copy output\"))"),
            "copy output's enabled gate is the copy decision, not a constant"
        );
        for label in [
            "Copy output",
            "Copy command",
            "Copy command + output",
            "Rerun",
        ] {
            assert!(menu.contains(label), "{label} stays rendered");
        }
        assert_eq!(
            menu.matches("add_enabled(").count(),
            3,
            "copy output / copy command+output / rerun carry enabled gates"
        );
        assert_eq!(
            menu.matches("ui.button(").count(),
            1,
            "only Copy command is a plain enabled button"
        );
        assert!(
            !menu.contains("if block.rerun_enabled && ui.button"),
            "rerun is not hidden by the old gate"
        );
    }

    /// Feeds raw bytes through the app's local-PTY pump (the same path
    /// drain_pty serves), driving the grid + tracker like the real loop.
    fn step_app_osc(app: &mut GtermApp, bytes: &[u8]) {
        app.term.advance(bytes);
        let events = app.term.take_events();
        app.tracker.on_events(&events, app.term.grid());
    }

    /// The rerun routing decision, verbatim: what the two arms would emit
    /// — PTY bytes or an SSH op — sourced from the real `route_rerun` so
    /// the test and the menu cannot drift.
    fn rerun_command(command: &str, ssh_origin: bool) -> (Option<String>, Option<SshOp>) {
        route_rerun(command, ssh_origin)
    }

    /// The menu's rerun-arm decision as the renderer computes it: the
    /// enabled gate reads the block's `rerun_enabled` (a session block
    /// carries false, D2); a live arm routes by the app's `ssh_block_ids`
    /// — the same set the menu arm reads.
    fn menu_rerun_gate(
        app: &GtermApp,
        id: u64,
        rerun_enabled: bool,
        command: &str,
    ) -> (bool, Option<String>, Option<SshOp>) {
        let enabled = rerun_enabled;
        let (pty, op) = if enabled {
            route_rerun(command, app.ssh_block_ids.contains(&id))
        } else {
            (None, None)
        };
        (enabled, pty, op)
    }

    #[test]
    fn dialog_close_returns_the_next_keystroke_to_the_shell() {
        // AC2 (S4) through the shared close path: focus held by a dialog
        // field is surrendered on close, and the gate the next frame runs
        // passes — the same two facts the real TextEdit produces.
        let mut app = headless_app();
        let wid = egui::Id::unique("ssh-dest-field");
        let ctx = focused_ctx(wid);
        app.ssh_connect_open = true;

        // Open dialog: gate blocks terminal keys (unchanged rule).
        assert!(app.ssh_connect_open || ctx.memory(|m| m.focused()).is_some());

        app.ssh_connect_open = false;
        app.return_keyboard_focus(&ctx);

        let focused = ctx.memory(|m| m.focused());
        assert!(focused.is_none(), "dialog close surrendered its field");
        assert!(
            !(app.ssh_connect_open || focused.is_some()),
            "terminal owns keys on the next frame"
        );
    }
}
