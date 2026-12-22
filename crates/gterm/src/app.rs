//! Terminal app: local PTY pane with block overlays, SSH exec pane, sftp
//! drag & drop upload.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Align2, Color32, FontId, Id, Key, Order, Pos2, Rect, Sense, Stroke, Vec2};

use gterm_core::{BlockState, PtyResponse, Term, TermEvent};
use gterm_pty::PtySession;
use gterm_ssh::{SshClient, SshCredentials, SshEvent, SshOp};

use crate::theme::{GlyphMetrics, Theme, measure};

pub struct GtermApp {
    config: gterm_core::Config,
    theme: Theme,
    metrics: GlyphMetrics,
    term: Term,
    tracker: gterm_core::BlockTracker,
    pty: Option<PtySession>,
    pty_out: Receiver<Vec<u8>>,
    pty_resp: Receiver<PtyResponse>,
    /// 0 = pinned to bottom; N lines scrolled up.
    scroll: usize,
    title: String,
    last_shown_title: String,
    cwd: String,
    /// Manual selection: (abs_line_start, abs_line_end), inclusive.
    selection: Option<(u64, u64)>,
    /// Hidden focused text field that keeps the OS IME alive (dead keys,
    /// accented chars) while the terminal owns the keyboard.
    ime_buffer: String,
    ime_host: Option<egui::Id>,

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
    ssh_progress: Option<(u64, u64)>,
    /// Block ids created from SSH exec output; their rerun goes to SSH.
    ssh_block_ids: std::collections::HashSet<u64>,
}

impl GtermApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: gterm_core::Config) -> Self {
        let (pty_out_tx, pty_out) = channel();
        let (_pty_resp_tx, pty_resp) = channel();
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
            pty_resp,
            scroll: 0,
            title: "gterm".to_string(),
            last_shown_title: String::new(),
            cwd: String::new(),
            selection: None,
            ime_buffer: String::new(),
            ime_host: None,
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
            ssh_progress: None,
            ssh_block_ids: std::collections::HashSet::new(),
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

    /// Pump PTY output into the parser; returns whether the screen changed.
    fn drain_pty(&mut self) -> bool {
        let mut changed = false;
        while let Ok(chunk) = self.pty_out.try_recv() {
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
            changed = true;
        }
        while let Ok(PtyResponse(bytes)) = self.pty_resp.try_recv() {
            self.write_pty(&bytes);
        }
        changed
    }

    fn drain_ssh(&mut self) -> bool {
        let mut changed = false;
        let Some(rx) = &self.ssh_events else {
            return false;
        };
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
                    self.term.advance(&bytes);
                    let events = self.term.take_events();
                    self.tracker.on_events(&events, self.term.grid());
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
                    self.ssh_status.push("connected".to_string());
                    changed = true;
                }
                Ok(SshEvent::Error(e)) => {
                    self.ssh_status.push(e);
                    changed = true;
                }
                Ok(SshEvent::Closed) => {
                    self.ssh_status.push("closed".to_string());
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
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

        let rect = ui.max_rect();
        let m = self.metrics;
        let cols = ((rect.width() / m.width) as u16).max(2);
        let rows = ((rect.height() / m.height) as u16).max(2);
        if (self.term.grid().cols(), self.term.grid().rows()) != (cols as usize, rows as usize) {
            self.term.resize(cols as usize, rows as usize);
            if let Some(p) = &self.pty {
                let _ = p.resize(cols, rows);
            }
        }

        self.paint_block_tints(ui.painter(), rect, rows as usize);
        self.render_grid(&ctx, ui.painter(), rect, cols, rows);
        self.paint_block_chrome(&ctx, rect, rows as usize);
        self.render_block_menu(&ctx);
        self.handle_mouse(&ctx, ui, rect, rows as usize);
        self.render_ime_host(ui, &ctx);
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
                    if ui.button("Copy output").clicked() {
                        ctx.copy_text(block.output_text());
                        self.block_menu = None;
                    }
                    if ui.button("Copy command").clicked() {
                        ctx.copy_text(block.command.clone());
                        self.block_menu = None;
                    }
                    if ui.button("Copy command + output").clicked() {
                        ctx.copy_text(block.text.clone().unwrap_or_default());
                        self.block_menu = None;
                    }
                    if ui.button("Rerun").clicked() {
                        if self.ssh_block_ids.contains(&id) {
                            if let Some(ssh) = &self.ssh {
                                ssh.send(SshOp::Exec(block.command.clone()));
                            }
                        } else {
                            self.write_pty(format!("{}\r", block.command).as_bytes());
                        }
                        self.block_menu = None;
                    }
                });
            });
    }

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
                            self.ssh_connect();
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
            }
        }
        if !self.ssh_status.is_empty() {
            egui::Window::new("gterm-ssh-status")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_BOTTOM, [0.0, -8.0])
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        for line in self.ssh_status.iter().rev().take(5) {
                            ui.monospace(line);
                        }
                        // Remote exec input while a connection is active.
                        if self.ssh.is_some() {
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
                        }
                    });
                });
        }
    }

    fn ssh_connect(&mut self) {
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
        };
        let (tx, rx) = channel();
        self.ssh_events = Some(rx);
        self.ssh = Some(SshClient::start(target, credentials, tx));
        self.ssh_status.clear();
        self.ssh_connect_open = false;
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
    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Terminal owns the keyboard unless another widget (SSH fields) has
        // focus; the hidden IME host counts as the terminal's own focus.
        let focused = ctx.memory(|m| m.focused());
        let terminal_owns_keys = focused.is_none() || focused == self.ime_host;
        if self.ssh_connect_open || !terminal_owns_keys {
            return;
        }
        let m = self.metrics;
        let mut bytes: Vec<u8> = Vec::new();
        let mut scroll_delta = 0.0f32;
        let mut copy_text: Option<String> = None;
        let mut toggle_ssh = false;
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
                            copy_text = Some(last.output_text());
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
                        scroll_delta += delta.y;
                    }
                    _ => {}
                }
            }
        });

        if scroll_delta != 0.0 {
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
        if !bytes.is_empty() {
            self.selection = None;
            self.scroll = 0;
            self.write_pty(&bytes);
        }
    }

    /// Hidden, focused single-line field. Its only job is to hold keyboard
    /// focus so macOS enables the IME (dead keys, accented composition) and
    /// egui emits `Event::Ime(Commit)` for composed text. It is rendered
    /// offscreen (`constrain(false)`, or egui clamps it back into view) and
    /// with a fully transparent caret so nothing is visible; the terminal
    /// consumed the raw events earlier in the frame and whatever lands in
    /// the field is discarded next frame.
    fn render_ime_host(&mut self, _ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.ssh_connect_open {
            return;
        }
        let focused = ctx.memory(|m| m.focused());
        let owns = focused.is_none() || focused == self.ime_host;
        if !owns {
            return;
        }
        self.ime_buffer.clear();
        let ime_buffer = &mut self.ime_buffer;
        let out = egui::Area::new(Id::unique("gterm-ime-area"))
            .order(egui::Order::Background)
            .fixed_pos(egui::pos2(-400.0, -400.0))
            .constrain(false)
            .show(ctx, |ui| {
                // Belt and braces: even offscreen, nothing of this widget
                // should ever be paintable.
                ui.visuals_mut().text_cursor.stroke = Stroke::NONE;
                ui.visuals_mut().text_cursor.blink = false;
                ui.visuals_mut().selection.stroke = Stroke::NONE;
                ui.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
                egui::TextEdit::singleline(ime_buffer)
                    .id_salt("gterm-ime-host")
                    .frame(egui::Frame::NONE)
                    .desired_width(2.0)
                    .show(ui)
            });
        let host_id = out.inner.response.response.id;
        let refocus = focused.is_none() || focused == Some(host_id);
        self.ime_host = Some(host_id);
        if refocus {
            ctx.memory_mut(|m| m.request_focus(host_id));
        }
    }

    fn handle_mouse(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, rect: Rect, rows: usize) {
        let m = self.metrics;
        let response = ui.interact(rect, Id::unique("gterm-canvas"), Sense::CLICK | Sense::DRAG);

        if response.clicked() {
            // A click on the open menu's area must not reach the canvas:
            // check whether the pointer is over a higher-layer widget first.
            let over_menu = ctx.input(|i| {
                i.pointer
                    .interact_pos()
                    .map(|p| {
                        ctx.layer_id_at(p)
                            .map(|l| l.order == Order::Tooltip)
                            .unwrap_or(false)
                    })
                    .unwrap_or(false)
            });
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
                self.block_menu = None;
                self.selection = None;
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
