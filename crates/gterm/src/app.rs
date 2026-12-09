//! The gterm app: Warp-style chrome (top bar, sidebar, block view, pinned
//! input card), tabs over independent PTY/SSH sessions, file viewer.
//!
//! `logic()` drains background channels (PTY/SSH bytes) before each paint;
//! `ui()` renders everything from session state. No blocking I/O happens on
//! the UI thread (invariant #4), apart from tiny fs reads for the viewer.

use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use egui::{
    Align2, Color32, CornerRadius, Id, Key, Pos2, Rect, Sense, Shape, Stroke, Vec2,
    ViewportCommand,
};

use gterm_core::{BlockSpan, LayoutMetrics, MouseMode};
use gterm_ssh::SshOp;

use crate::session::{Session, SessionKind};
use crate::theme::{self, GlyphMetrics, Theme};
use crate::ui::{blocks, chips, fileview, find, icons, input, menu, raw, sidebar, toast, topbar};

const FILEVIEW_W: f32 = 320.0;
const CHIPS_H: f32 = 34.0;
const SCROLL_EPS: f32 = 0.5;

enum MenuState {
    Block { id: u64, pos: Pos2 },
    Tools { pos: Pos2 },
    Avatar { pos: Pos2 },
}

pub struct GtermApp {
    config: gterm_core::Config,
    theme: Theme,
    metrics: GlyphMetrics,
    sessions: Vec<Session>,
    active: usize,
    next_session_id: u64,
    /// Recent executed commands across sessions (autosuggestions, ⌘S).
    history: Vec<String>,
    sidebar_open: bool,
    /// Sidebar tab-search text.
    tab_query: String,
    file_viewer: fileview::FileViewer,
    find: find::FindState,
    toasts: toast::Toasts,
    menu: Option<MenuState>,
    ssh_dialog_open: bool,
    ssh_dest: String,
    shell_info_rx: Option<Receiver<String>>,
    user_at_host: String,
    user_initials: String,
    /// Hidden focused field that keeps macOS IME alive (dead keys).
    ime_buffer: String,
    ime_host: Option<Id>,
    hover_pos: Option<Pos2>,
    last_title: String,
    /// Mouse button currently held inside the terminal (SGR drag reports).
    mouse_down: Option<u8>,
    window_dragging: bool,
    /// One-frame grace so the click that opened a menu doesn't close it.
    menu_opened_this_frame: bool,
    /// egui context handle for actions triggered outside ui().
    ctx_handle: Option<egui::Context>,
    /// Focus request for the next frame (⌘F focusing the search).
    pending_focus: Option<Id>,
    /// Blocks viewport height last frame (scroll math).
    last_blocks_h: f32,
    /// Timestamps of recent auto-respawns (runaway shell guard).
    respawn_times: Vec<std::time::Instant>,
    frame_no: usize,
}

impl GtermApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: gterm_core::Config) -> Self {
        theme::install_fonts(&cc.egui_ctx, &config.font_family);
        let theme = Theme::default();
        let metrics = theme::measure(&cc.egui_ctx, config.font_size);
        theme::install_style(&cc.egui_ctx, &theme);

        let user_at_host = detect_user_at_host();
        let user_initials = user_at_host
            .split('@')
            .next()
            .unwrap_or("?")
            .chars()
            .take(2)
            .collect::<String>()
            .to_uppercase();

        let mut app = Self {
            config,
            theme,
            metrics,
            sessions: Vec::new(),
            active: 0,
            next_session_id: 1,
            history: Vec::new(),
            sidebar_open: true,
            tab_query: String::new(),
            file_viewer: fileview::FileViewer::new(),
            find: find::FindState::default(),
            toasts: toast::Toasts::default(),
            menu: None,
            ssh_dialog_open: false,
            ssh_dest: String::new(),
            shell_info_rx: None,
            user_at_host,
            user_initials,
            ime_buffer: String::new(),
            ime_host: None,
            hover_pos: None,
            last_title: String::new(),
            mouse_down: None,
            window_dragging: false,
            menu_opened_this_frame: false,
            ctx_handle: None,
            pending_focus: None,
            last_blocks_h: 300.0,
            respawn_times: Vec::new(),
            frame_no: 0,
        };
        app.open_local_tab();
        if debug_enabled() {
            eprintln!(
                "[gterm] starting: shell={} user_at_host={} blank_prompt={} scrollback={}",
                app.config.shell,
                app.user_at_host,
                app.config.blank_prompt,
                app.config.scrollback
            );
        }
        app
    }

    // ---- session management ----

    fn open_local_tab(&mut self) {
        let id = self.next_session_id;
        self.next_session_id += 1;
        let (cols, rows) = (110u16, 34u16);
        match Session::new_local(&self.config, id, cols, rows, &self.user_at_host) {
            Ok(s) => {
                self.sessions.push(s);
                self.active = self.sessions.len() - 1;
                let shell = self.config.shell.clone();
                self.start_shell_info_job(&shell);
            }
            Err(e) => self.toasts.push(format!("cannot start shell: {e}")),
        }
    }

    fn open_ssh_tab(&mut self, dest: String) {
        if dest.trim().is_empty() {
            return;
        }
        let id = self.next_session_id;
        self.next_session_id += 1;
        match Session::new_ssh(id, 110, 34, self.config.scrollback, &dest) {
            Ok(s) => {
                self.sessions.push(s);
                self.active = self.sessions.len() - 1;
            }
            Err(e) => self.toasts.push(format!("ssh: {e}")),
        }
    }

    fn close_tab(&mut self, index: usize) {
        self.close_tab_internal(index, true);
    }

    fn close_tab_internal(&mut self, index: usize, allow_respawn: bool) {
        if index >= self.sessions.len() {
            return;
        }
        let closing_last = self.sessions.len() == 1;
        let s = self.sessions.remove(index);
        if let Some(ssh) = &s.ssh {
            ssh.send(SshOp::Close);
        }
        drop(s);
        if closing_last && allow_respawn {
            self.open_local_tab();
        } else {
            self.active = self.active.min(self.sessions.len().saturating_sub(1));
        }
    }

    fn start_shell_info_job(&mut self, shell: &str) {
        if self.shell_info_rx.is_some() {
            return;
        }
        let shell = shell.to_string();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let out = std::process::Command::new(&shell)
                .arg("--version")
                .output()
                .ok()
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string()
                })
                .filter(|s| !s.is_empty())
                .unwrap_or(shell.clone());
            let _ = tx.send(out);
        });
        self.shell_info_rx = Some(rx);
    }

    // ---- background drain ----

    fn drain(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.shell_info_rx {
            if let Ok(info) = rx.try_recv() {
                self.shell_info_rx = None;
                for s in &mut self.sessions {
                    s.shell_info = Some(info.clone());
                }
                changed = true;
            }
        }
        let mut dead: Vec<usize> = Vec::new();
        for (i, s) in self.sessions.iter_mut().enumerate() {
            for cmd in s.drain() {
                self.history.retain(|h| h != &cmd);
                self.history.insert(0, cmd);
                if self.history.len() > 200 {
                    self.history.pop();
                }
            }
            for msg in s.take_status() {
                self.toasts.push(msg);
            }
            if s.took_output() {
                changed = true;
            }
            if s.dead {
                dead.push(i);
            }
        }
        // Auto-close dead sessions; guard against a spawn/die loop when a
        // shell refuses to stay up (broken rc, exec in .zshrc, ...).
        if !dead.is_empty() {
            let now = std::time::Instant::now();
            self.respawn_times
                .retain(|t| now.duration_since(*t) < Duration::from_secs(10));
            for s in &self.sessions {
                if s.opened_at.elapsed() > Duration::from_secs(5) {
                    self.respawn_times.clear();
                    break;
                }
            }
            let allow = self.respawn_times.len() < 4;
            for i in dead.into_iter().rev() {
                self.toasts.push("session ended".to_string());
                let was_last = self.sessions.len() == 1;
                self.close_tab_internal(i, allow);
                if was_last && allow {
                    self.respawn_times.push(now);
                }
            }
            if !allow {
                self.toasts
                    .push("shell keeps exiting — stopped respawning".to_string());
            }
        }
        changed
    }
}

impl eframe::App for GtermApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        let changed = self.drain();
        if changed {
            ctx.request_repaint();
        }
        if debug_enabled() {
            let dt = t0.elapsed();
            if dt > Duration::from_millis(250) {
                eprintln!(
                    "[gterm] SLOW drain {:?} (queue {:?})",
                    dt,
                    self.sessions.iter().map(|s| s.pipe_queued()).collect::<Vec<_>>()
                );
            }
        }
        // Adaptive heartbeat: an idle terminal needs no more than a few
        // frames per second (cursor blink); active output / running blocks
        // / toasts want the fast cadence.
        let busy = !self.toasts.is_empty()
            || self.find.open
            || self
                .sessions
                .iter()
                .any(|s| s.tracker.open_block_id().is_some() || s.pipe_queued() > 0);
        ctx.request_repaint_after(Duration::from_millis(if busy { 90 } else { 250 }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        self.ctx_handle = Some(ctx.clone());
        self.hover_pos = ctx.input(|i| i.pointer.hover_pos());
        self.handle_dropped_files(&ctx);

        self.top_bar_ui(ui, &ctx);
        if self.sidebar_open {
            self.sidebar_ui(ui, &ctx);
        }
        if self.file_viewer.open {
            self.file_view_ui(ui, &ctx);
        }
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::NONE.fill(self.theme.bg))
            .show(ui, |ui| {
                self.central_ui(ui, &ctx);
            });

        self.handle_keys(&ctx);
        self.overlays_ui(&ctx);
        self.render_ime_host(ui, &ctx);

        // Window title follows the active session.
        let title = self
            .sessions
            .get(self.active)
            .map(|s| format!("{} — gterm", s.title()))
            .unwrap_or_else(|| "gterm".to_string());
        if title != self.last_title {
            self.last_title = title.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }

        if debug_enabled() {
            self.frame_no += 1;
            let dt = t0.elapsed();
            // Startup frames, sampled frames, and ANY slow frame get logged:
            // a freeze between samples must leave a trace.
            let sampled = self.frame_no == 1
                || self.frame_no <= 10
                || self.frame_no % 60 == 0;
            if sampled || dt > Duration::from_millis(100) {
                let queues: Vec<usize> =
                    self.sessions.iter().map(|s| s.pipe_queued()).collect();
                let blocks: Vec<usize> = self
                    .sessions
                    .iter()
                    .map(|s| s.tracker.blocks().len())
                    .collect();
                eprintln!(
                    "[gterm] frame {} took {:.2?}ms; queues {:?}; blocks {:?}{}",
                    self.frame_no,
                    dt.as_secs_f64() * 1000.0,
                    queues,
                    blocks,
                    if dt > Duration::from_millis(100) { " SLOW" } else { "" }
                );
            }
        }
    }
}

/// GTERM_DEBUG=1 prints startup, the first 10 frames, every 60th frame, any
/// slow (>100ms) frame, and slow (>250ms) drains to stderr. Redirect with
/// `2>gterm.log`.
fn debug_enabled() -> bool {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("GTERM_DEBUG").is_some())
}

// ---- chrome panels ----

impl GtermApp {
    fn top_bar_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let theme = self.theme.clone();
        let (sidebar_open, file_open, initials, has_notifs, font_size) = (
            self.sidebar_open,
            self.file_viewer.open,
            self.user_initials.clone(),
            !self.toasts.is_empty(),
            self.config.font_size,
        );

        egui::Panel::top("gterm-topbar")
            .exact_size(topbar::TOPBAR_H)
            .frame(egui::Frame::NONE.fill(theme.panel))
            .show(ui, |ui| {
                // Register the drag region first so buttons (registered
                // later) win hit-testing on top of it.
                let bar = ui.max_rect();
                let drag = ui.interact(bar, Id::unique("topbar-drag"), Sense::click_and_drag());

                let mut query = self.find.query.clone();
                let mut find_focused = false;
                let hits = topbar::draw_topbar(
                    ui,
                    &theme,
                    font_size,
                    sidebar_open,
                    file_open,
                    &initials,
                    &mut query,
                    &mut find_focused,
                    has_notifs,
                );
                if query != self.find.query {
                    self.find.query = query;
                    self.find.invalidate();
                }
                if find_focused && !self.find.open {
                    self.find.open = true;
                    self.find.block_scope = None;
                }

                // Window dragging on empty bar space; double click maximizes.
                if drag.dragged() && !self.window_dragging && drag.drag_delta().length() > 3.0 {
                    self.window_dragging = true;
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if drag.drag_stopped() {
                    self.window_dragging = false;
                }
                if drag.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }

                let clicked = |r: &Option<Rect>, name: &str| {
                    r.is_some_and(|r| ui.interact(r, Id::unique(name), Sense::click()).clicked())
                };
                if clicked(&hits.traffic_close, "traffic-close") {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if clicked(&hits.traffic_min, "traffic-min") {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if clicked(&hits.traffic_max, "traffic-max") {
                    let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if clicked(&hits.sidebar_toggle, "sidebar-toggle") {
                    self.sidebar_open = !self.sidebar_open;
                }
                if clicked(&hits.tools, "tools") {
                    if let Some(r) = hits.tools {
                        self.menu = Some(MenuState::Tools {
                            pos: Pos2::new(r.center().x - 110.0, r.bottom() + 2.0),
                        });
                        self.menu_opened_this_frame = true;
                    }
                }
                if clicked(&hits.download, "download") {
                    self.file_viewer.open = !self.file_viewer.open;
                }
                if clicked(&hits.inbox, "inbox") {
                    self.toasts.push("status events appear here".to_string());
                }
                if clicked(&hits.avatar, "avatar") {
                    if let Some(r) = hits.avatar {
                        self.menu = Some(MenuState::Avatar {
                            pos: Pos2::new(r.center().x - 80.0, r.bottom() + 4.0),
                        });
                        self.menu_opened_this_frame = true;
                    }
                }
            });
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        let theme = self.theme.clone();
        let font_size = self.config.font_size;
        egui::Panel::left("gterm-sidebar")
            .exact_size(sidebar::SIDEBAR_W)
            .frame(egui::Frame::NONE.fill(theme.panel))
            .resizable(false)
            .show(ui, |ui| {
                let sessions_ptr = &self.sessions as *const Vec<Session>;
                let active = self.active;
                let mut query = self.tab_query.clone();
                // SAFETY: sessions is only read during the draw.
                let hits =
                    sidebar::draw_sidebar(ui, unsafe { &*sessions_ptr }, active, &mut query, &theme, font_size);
                self.tab_query = query;
                ui.painter().line_segment(
                    [ui.max_rect().right_top(), ui.max_rect().right_bottom()],
                    Stroke::new(1.0, theme.border),
                );
                if hits
                    .plus
                    .is_some_and(|r| ui.interact(r, Id::unique("sidebar-plus-click"), Sense::click()).clicked())
                {
                    self.open_local_tab();
                }
                for (i, r) in hits.cards {
                    if ui.interact(r, Id::unique(("tab-click", i)), Sense::click()).clicked() {
                        self.active = i;
                    }
                }
            });
    }

    fn file_view_ui(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        let theme = self.theme.clone();
        let font_size = self.config.font_size;
        egui::Panel::right("gterm-fileview")
            .exact_size(FILEVIEW_W)
            .frame(egui::Frame::NONE.fill(theme.panel))
            .resizable(false)
            .show(ui, |ui| {
                self.file_viewer.sync_root(self.sessions.get(self.active).unwrap());
                let Some(session) = self.sessions.get(self.active) else { return };
                let session_ptr = session as *const Session;
                // SAFETY: read-only during the draw.
                fileview::draw_panel(ui, &mut self.file_viewer, unsafe { &*session_ptr }, &theme, font_size);
                ui.painter().line_segment(
                    [ui.max_rect().left_top(), ui.max_rect().left_bottom()],
                    Stroke::new(1.0, theme.border),
                );
            });
    }
}

// ---- central area ----

impl GtermApp {
    fn block_layout_metrics(&self) -> LayoutMetrics {
        LayoutMetrics {
            line_h: self.metrics.height,
            card_gap: 10.0,
            card_head: if self.config.block_headers { 22.0 } else { 0.0 },
            card_pad_v: 7.0,
            card_pad_h: 12.0,
        }
    }

    fn central_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.toasts.prune();
        let central = ui.max_rect();
        let Some(session) = self.sessions.get(self.active) else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("No open session — press ⌘T for a new tab")
                        .color(self.theme.faint),
                );
            });
            return;
        };

        // Resize the grid to the current geometry.
        let (cols, rows) = self.grid_geometry(central, session.alt_screen);
        let needs_resize = {
            let g = session.term.grid();
            (g.cols(), g.rows()) != (cols as usize, rows as usize)
        };
        if needs_resize {
            if let Some(s) = self.sessions.get_mut(self.active) {
                s.term.resize(cols as usize, rows as usize);
                s.resize_pty(cols, rows);
            }
        }

        let session_ptr = self.sessions.get(self.active).unwrap() as *const Session;
        // SAFETY: the draw takes &Session only; mutations happen after.
        let session: &Session = unsafe { &*session_ptr };

        if session.alt_screen {
            self.raw_ui(ui, ctx, central, session);
        } else {
            self.block_ui(ui, ctx, central, session);
        }

        toast::draw(
            ui.painter(),
            central,
            &self.toasts,
            &self.theme,
            self.config.font_size,
        );
    }

    fn grid_geometry(&self, central: Rect, alt: bool) -> (u16, u16) {
        let m = self.metrics;
        let lm = self.block_layout_metrics();
        let (w, h) = if alt {
            (central.width() - 12.0, central.height())
        } else {
            (
                central.width() - 2.0 * blocks::CARD_MARGIN_X - 2.0 * lm.card_pad_h,
                central.height() - CHIPS_H,
            )
        };
        (
            (w / m.width).max(2.0) as u16,
            (h / m.height).max(2.0) as u16,
        )
    }

    fn raw_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, central: Rect, session: &Session) {
        let m = self.metrics;
        let theme = self.theme.clone();
        let anim = ctx.input(|i| i.time);
        raw::draw_raw_grid(ui.painter(), central, session, &m, &theme, self.config.font_size, anim);

        let mode = session.mouse_mode();
        let mut reports: Vec<Vec<u8>> = Vec::new();
        if mode != MouseMode::Off {
            let canvas = ui.interact(central, Id::unique("raw-canvas"), Sense::click_and_drag());
            let pad = 6.0;
            let mods = mouse_mods(ctx);
            if let Some(pos) = canvas.interact_pointer_pos() {
                let col = ((pos.x - central.left() - pad) / m.width).max(0.0) as usize;
                let row = ((pos.y - central.top() - pad) / m.height).max(0.0) as usize;
                if canvas.clicked() && !menu::pointer_over_menu(ctx) {
                    reports.push(session.mouse_report(0, col, row, false, mods));
                }
                if canvas.secondary_clicked() {
                    reports.push(session.mouse_report(2, col, row, false, mods));
                }
                if canvas.drag_started() {
                    self.mouse_down = Some(0);
                    reports.push(session.mouse_report(0 | 32, col, row, false, mods));
                }
                if canvas.dragged() && self.mouse_down.is_some() {
                    reports.push(session.mouse_report(0 | 32, col, row, false, mods));
                }
                if canvas.drag_stopped() && self.mouse_down.take().is_some() {
                    if let Some(pos) = canvas.interact_pointer_pos() {
                        let col = ((pos.x - central.left() - pad) / m.width).max(0.0) as usize;
                        let row = ((pos.y - central.top() - pad) / m.height).max(0.0) as usize;
                        reports.push(session.mouse_report(0, col, row, true, mods));
                    }
                }
            }
            // Wheel reports.
            if self.hover_pos.is_some_and(|p| central.contains(p)) {
                let deltas: Vec<f32> = ctx.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| match e {
                            egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                            _ => None,
                        })
                        .collect()
                });
                for dy in deltas {
                    if let Some(pos) = self.hover_pos {
                        let col = ((pos.x - central.left() - pad) / m.width).max(0.0) as usize;
                        let row = ((pos.y - central.top() - pad) / m.height).max(0.0) as usize;
                        let btn = if dy > 0.0 { 64 } else { 65 };
                        reports.push(session.mouse_report(btn, col, row, false, mods));
                    }
                }
            }
        }
        for bytes in reports {
            self.send_to_active(&bytes);
        }
    }

    /// The Warp-style block view: chips row, block cards, pinned input card.
    fn block_ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        central: Rect,
        session: &Session,
    ) {
        let m = self.metrics;
        let theme = self.theme.clone();
        let lm = self.block_layout_metrics();
        let font_size = self.config.font_size;
        let anim = ctx.input(|i| i.time);

        // Chips row.
        let chips_rect = Rect::from_min_max(
            central.left_top(),
            Pos2::new(central.right(), central.top() + CHIPS_H),
        );
        chips::draw_chips(
            ui.painter(),
            chips_rect,
            session,
            &theme,
            font_size,
            self.find.filter && !self.find.query.is_empty(),
        );

        // Blocks viewport (input card pinned below).
        let input_h = input::card_height(session, &m);
        let blocks_bottom = if input_h > 0.0 {
            central.bottom() - input_h - 10.0
        } else {
            central.bottom()
        };
        let blocks_rect = Rect::from_min_max(
            Pos2::new(central.left(), central.top() + CHIPS_H),
            Pos2::new(central.right(), blocks_bottom.max(central.top() + CHIPS_H)),
        );

        let spans = self.render_spans(session);
        let layout = gterm_core::Layout::build(&spans, session.term.grid().first_abs(), lm);
        let max_scroll = (layout.total_height() - blocks_rect.height() + SCROLL_EPS).max(0.0);
        let scroll;
        let selected;
        if let Some(s) = self.sessions.get_mut(self.active) {
            s.scroll = s.scroll.clamp(0.0, max_scroll);
            scroll = s.scroll;
            selected = s.selection_blocks;
        } else {
            scroll = 0.0;
            selected = None;
        }

        let find_query = if self.find.open && !self.find.query.is_empty() {
            Some(self.find.query.as_str())
        } else {
            None
        };
        let hits = blocks::draw_blocks(
            ui.painter(),
            blocks_rect,
            session,
            &layout,
            scroll,
            &m,
            &theme,
            font_size,
            selected,
            find_query,
            session.selection,
            self.hover_pos,
            anim,
        );

        // Scroll-to-bottom pill while scrolled up.
        if scroll > 1.0 {
            let pill = Rect::from_center_size(
                Pos2::new(blocks_rect.right() - 28.0, blocks_rect.bottom() - 24.0),
                Vec2::new(28.0, 22.0),
            );
            if self.hover_pos.is_some_and(|p| pill.contains(p)) {
                ui.painter().add(Shape::rect_filled(
                    pill,
                    CornerRadius::same(6),
                    theme.accent_soft,
                ));
            }
            icons::arrow_down_bar(ui.painter(), pill, theme.fg);
            if ui
                .interact(pill, Id::unique("scroll-bottom-pill"), Sense::click())
                .clicked()
            {
                if let Some(s) = self.sessions.get_mut(self.active) {
                    s.scroll = 0.0;
                }
            }
        }

        let suggestion = self.suggestion_for(session);
        let input_card = input::draw_input(
            ui.painter(),
            central,
            session,
            &m,
            &theme,
            font_size,
            suggestion.as_deref(),
            anim,
        );
        self.last_blocks_h = blocks_rect.height();

        self.blocks_mouse(ui, ctx, blocks_rect, &layout, &hits, scroll, input_card.as_ref().map(|c| c.rect));
        self.blocks_wheel(ctx, blocks_rect, &layout);
    }

    fn render_spans(&self, session: &Session) -> Vec<BlockSpan> {
        let blocks = session.tracker.blocks();
        let q = self.find.query.to_lowercase();
        if !(self.find.filter && !q.is_empty()) {
            return blocks
                .iter()
                .map(|b| (b.id, b.start_abs, b.end_abs))
                .collect();
        }
        let grid = session.term.grid();
        blocks
            .iter()
            .filter(|b| {
                let text = b
                    .text
                    .clone()
                    .unwrap_or_else(|| grid.text_range(b.start_abs, b.end_abs).unwrap_or_default());
                text.to_lowercase().contains(&q) || b.command.to_lowercase().contains(&q)
            })
            .map(|b| (b.id, b.start_abs, b.end_abs))
            .collect()
    }

    fn suggestion_for(&self, session: &Session) -> Option<String> {
        match session.kind {
            SessionKind::Local => {
                let grid = session.term.grid();
                let cur = grid.cursor_abs();
                let text = grid.line(cur)?.text().trim_end().to_string();
                if text.is_empty() {
                    return None;
                }
                self.history
                    .iter()
                    .find(|h| h.starts_with(&text) && *h != &text)
                    .map(|h| h[text.len()..].to_string())
            }
            SessionKind::Ssh => {
                if session.ssh_input.is_empty() {
                    return None;
                }
                self.history
                    .iter()
                    .find(|h| h.starts_with(&session.ssh_input) && *h != &session.ssh_input)
                    .map(|h| h[session.ssh_input.len()..].to_string())
            }
        }
    }

    // ---- block mouse + wheel ----

    fn blocks_mouse(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        blocks_rect: Rect,
        layout: &gterm_core::Layout,
        hits: &blocks::BlockHits,
        scroll: f32,
        input_rect: Option<Rect>,
    ) {
        let mode = self.sessions.get(self.active).map(|s| s.mouse_mode());

        // SGR passthrough wins (fzf & friends run inline in block mode).
        if mode.is_some_and(|m| m != MouseMode::Off) {
            self.sgr_mouse_in_blocks(ui, ctx, blocks_rect, layout, scroll);
            return;
        }

        let mut menu_at: Option<(u64, Pos2)> = None;
        for (id, r) in &hits.menu_buttons {
            if ui.interact(*r, Id::unique(("menu-btn", *id)), Sense::click()).clicked() {
                menu_at = Some((*id, Pos2::new(r.center().x - 110.0, r.bottom() + 2.0)));
            }
        }
        for (id, r) in &hits.star_buttons {
            if ui.interact(*r, Id::unique(("star-btn", *id)), Sense::click()).clicked() {
                if let Some(s) = self.sessions.get_mut(self.active) {
                    if s.bookmarks.contains(id) {
                        s.bookmarks.remove(id);
                    } else {
                        s.bookmarks.insert(*id);
                    }
                }
            }
        }
        for (id, r) in &hits.jump_buttons {
            if ui.interact(*r, Id::unique(("jump-btn", *id)), Sense::click()).clicked() {
                self.scroll_to_block(*id, true, blocks_rect.height());
            }
        }

        let canvas = ui.interact(blocks_rect, Id::unique("blocks-canvas"), Sense::click_and_drag());
        let over_popup = menu::pointer_over_menu(ctx)
            || input_rect.is_some_and(|r| self.hover_pos.is_some_and(|p| r.contains(p)));

        if canvas.clicked() && !over_popup {
            let pos = canvas.interact_pointer_pos();
            let hit = pos
                .and_then(|p| hits.cards.iter().find(|(_, r)| r.contains(p)))
                .map(|(id, _)| *id);
            if let Some(id) = hit {
                if let Some(s) = self.sessions.get_mut(self.active) {
                    s.selection_blocks = Some(id);
                }
            } else if let Some(s) = self.sessions.get_mut(self.active) {
                s.selection_blocks = None;
                s.selection = None;
            }
        }
        if canvas.drag_started() && !over_popup {
            if let Some(p) = canvas.interact_pointer_pos() {
                if let Some((abs, _)) = layout.abs_at_y(p.y - blocks_rect.top() + scroll) {
                    if let Some(s) = self.sessions.get_mut(self.active) {
                        s.selection = Some((abs, abs));
                    }
                }
            }
        }
        if canvas.dragged() && !over_popup {
            if let Some(p) = canvas.interact_pointer_pos() {
                if let Some((abs, _)) = layout.abs_at_y(p.y - blocks_rect.top() + scroll) {
                    if let Some(s) = self.sessions.get_mut(self.active) {
                        if let Some((start, _)) = s.selection {
                            s.selection = Some((start, abs));
                        }
                    }
                }
            }
        }
        if canvas.drag_stopped() {
            if let Some(s) = self.sessions.get_mut(self.active) {
                if let Some((a, b)) = s.selection {
                    if a == b {
                        s.selection = None;
                    }
                }
            }
        }
        if canvas.secondary_clicked() && !over_popup {
            if let Some(p) = canvas.interact_pointer_pos() {
                let id = hits
                    .cards
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(id, _)| *id)
                    .or_else(|| {
                        self.sessions
                            .get(self.active)
                            .and_then(|s| s.last_block())
                            .map(|b| b.id)
                    });
                if let Some(id) = id {
                    menu_at = Some((id, p));
                }
            }
        }
        if let Some((id, pos)) = menu_at {
            self.menu = Some(MenuState::Block { id, pos });
            // The opening click must not close the menu the same frame.
            self.menu_opened_this_frame = true;
        }
    }

    fn sgr_mouse_in_blocks(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        blocks_rect: Rect,
        layout: &gterm_core::Layout,
        scroll: f32,
    ) {
        let Some(session) = self.sessions.get(self.active) else { return };
        let m = self.metrics;
        let lm = self.block_layout_metrics();
        let first_screen = session
            .term
            .grid()
            .total_lines()
            .saturating_sub(session.term.grid().rows() as u64);
        let mods = mouse_mods(ctx);
        let mut reports: Vec<Vec<u8>> = Vec::new();

        let canvas = ui.interact(blocks_rect, Id::unique("blocks-canvas"), Sense::click_and_drag());
        if let Some(pos) = canvas.interact_pointer_pos() {
            if let Some(seg) = layout.segment_at_y(pos.y - blocks_rect.top() + scroll) {
                let content_x = blocks_rect.left() + blocks::CARD_MARGIN_X + lm.card_pad_h;
                let col = ((pos.x - content_x) / m.width).max(0.0) as usize;
                let row = seg
                    .start_abs
                    .saturating_sub(first_screen)
                    .min(first_screen + session.term.grid().rows() as u64) as usize;
                if canvas.clicked() && !menu::pointer_over_menu(ctx) {
                    reports.push(session.mouse_report(0, col, row, false, mods));
                }
                if canvas.secondary_clicked() {
                    reports.push(session.mouse_report(2, col, row, false, mods));
                }
                if canvas.drag_started() {
                    self.mouse_down = Some(0);
                    reports.push(session.mouse_report(0 | 32, col, row, false, mods));
                }
                if canvas.dragged() && self.mouse_down.is_some() {
                    reports.push(session.mouse_report(0 | 32, col, row, false, mods));
                }
            }
            if canvas.drag_stopped() && self.mouse_down.take().is_some() {
                if let Some(pos) = canvas.interact_pointer_pos() {
                    if let Some(seg) = layout.segment_at_y(pos.y - blocks_rect.top() + scroll) {
                        let content_x = blocks_rect.left() + blocks::CARD_MARGIN_X + lm.card_pad_h;
                        let col = ((pos.x - content_x) / m.width).max(0.0) as usize;
                        let row = seg
                            .start_abs
                            .saturating_sub(first_screen)
                            .min(first_screen + session.term.grid().rows() as u64) as usize;
                        reports.push(session.mouse_report(0, col, row, true, mods));
                    }
                }
            }
        }
        for bytes in reports {
            self.send_to_active(&bytes);
        }
    }

    fn blocks_wheel(&mut self, ctx: &egui::Context, blocks_rect: Rect, _layout: &gterm_core::Layout) {
        let Some(hover) = self.hover_pos else { return };
        if !blocks_rect.contains(hover) || menu::pointer_over_menu(ctx) {
            return;
        }
        let deltas: Vec<egui::Vec2> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => Some(*delta),
                    _ => None,
                })
                .collect()
        });
        if deltas.is_empty() {
            return;
        }
        if self.sessions.get(self.active).map(|s| s.mouse_mode()) == Some(MouseMode::Off) {
            let total: f32 = deltas.iter().map(|d| d.y).sum();
            if total != 0.0 {
                if let Some(s) = self.sessions.get_mut(self.active) {
                    s.scroll = (s.scroll - total).max(0.0);
                }
            }
        }
    }

    /// Bring a block's top/bottom edge into view. Scroll is the offset from
    /// the content bottom, so content y at viewport top is total_h - H - s.
    fn scroll_to_block(&mut self, id: u64, bottom_edge: bool, viewport_h: f32) {
        let Some(session) = self.sessions.get(self.active) else { return };
        let lm = self.block_layout_metrics();
        let layout = session.layout(lm);
        let Some(seg) = layout.segments().iter().find(|s| s.id == id) else { return };
        let y = if bottom_edge { seg.bottom } else { seg.top };
        let scroll = (layout.total_height() - y - viewport_h).max(0.0);
        if let Some(s) = self.sessions.get_mut(self.active) {
            s.scroll = scroll;
        }
    }

    fn send_to_active(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(s) = self.sessions.get_mut(self.active) {
            s.write_pty(bytes);
            s.selection = None;
        }
    }
}

// ---- overlays ----

impl GtermApp {
    fn overlays_ui(&mut self, ctx: &egui::Context) {
        let theme = self.theme.clone();
        let font_size = self.config.font_size;

        // Find dropdown under the top-bar search.
        if self.find.open && !self.find.query.is_empty() {
            let search_rect = Rect::from_center_size(
                Pos2::new(ctx.viewport_rect().center().x, topbar::TOPBAR_H * 0.5),
                Vec2::new((ctx.viewport_rect().width() * 0.38).min(560.0), 28.0),
            );
            if let Some(session) = self.sessions.get(self.active) {
                self.find.ensure_computed(session);
                let files = self.cwd_file_matches(session);
                let picks = find::draw_dropdown(
                    ctx,
                    search_rect,
                    &self.find,
                    session,
                    &self.sessions,
                    self.active,
                    &files,
                    &theme,
                    font_size,
                );
                for pick in picks {
                    self.apply_find_pick(pick);
                }
            }
        }

        // Popup menus.
        let state = self.menu.take();
        if let Some(state) = state {
            let opening = self.menu_opened_this_frame;
            self.menu_opened_this_frame = false;
            let (pos, spec, block_id) = match &state {
                MenuState::Block { id, pos } => (*pos, menu::block_menu_spec(), Some(*id)),
                MenuState::Tools { pos } => (*pos, menu::tools_menu_spec(), None),
                MenuState::Avatar { pos } => (*pos, menu::avatar_menu_spec(), None),
            };
            let action = menu::draw_menu(ctx, pos, &spec, &theme, font_size);
            match action {
                Some(action) => {
                    self.handle_menu_action(action, block_id);
                }
                None => {
                    // Keep open unless the user clicked elsewhere / pressed
                    // Esc. The frame that opened the menu still carries the
                    // opening click, hence the grace flag.
                    let clicked_outside = ctx.input(|i| {
                        i.pointer.primary_clicked() || i.pointer.secondary_clicked()
                    }) && !menu::pointer_over_menu(ctx);
                    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                    if opening || (!clicked_outside && !esc) {
                        self.menu = Some(state);
                    }
                }
            }
        }

        // SSH connect dialog.
        if self.ssh_dialog_open {
            let mut open = true;
            egui::Window::new("Connect SSH")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_TOP, [0.0, 80.0])
                .show(ctx, |ui| {
                    ui.label("user@host[:port]");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.ssh_dest)
                            .desired_width(260.0)
                            .hint_text("deploy@prod-1"),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("Connect").clicked() || enter {
                            let dest = self.ssh_dest.trim().to_string();
                            self.ssh_dialog_open = false;
                            self.open_ssh_tab(dest);
                        }
                        if ui.button("Cancel").clicked() {
                            self.ssh_dialog_open = false;
                        }
                    });
                });
            if !open {
                self.ssh_dialog_open = false;
            }
        }
    }

    fn cwd_file_matches(&self, session: &Session) -> Vec<String> {
        let q = self.find.query.to_lowercase();
        if session.kind != SessionKind::Local || q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&session.cwd) {
            for e in rd.flatten().take(400) {
                let name = e.file_name().to_string_lossy().to_string();
                if name.to_lowercase().contains(&q) {
                    out.push(name);
                }
                if out.len() >= 8 {
                    break;
                }
            }
        }
        out
    }

    fn apply_find_pick(&mut self, pick: find::FindPick) {
        match pick {
            find::FindPick::JumpBlock(id) => {
                let Some(session) = self.sessions.get(self.active) else { return };
                let hit = self
                    .find
                    .hits()
                    .iter()
                    .find(|h| h.block_id == id)
                    .cloned();
                let Some(hit) = hit else { return };
                let lm = self.block_layout_metrics();
                let layout = session.layout(lm);
                if let Some(y) = layout.y_of_line(hit.line_abs) {
                    let viewport_h = self.blocks_viewport_h();
                    let s = layout.total_height() - y - viewport_h * 0.4;
                    if let Some(s2) = self.sessions.get_mut(self.active) {
                        s2.scroll = s.max(0.0);
                        s2.selection_blocks = Some(id);
                    }
                }
            }
            find::FindPick::OpenFile(path) => {
                self.file_viewer.open = true;
                self.file_viewer.preview = Some(fileview::open_preview(path));
            }
            find::FindPick::SwitchTab(i) => {
                self.active = i;
            }
        }
    }

    fn blocks_viewport_h(&self) -> f32 {
        self.last_blocks_h.max(120.0)
    }

    fn handle_menu_action(&mut self, action: menu::MenuAction, block_id: Option<u64>) {
        use menu::MenuAction as A;
        let target = block_id
            .or_else(|| {
                self.sessions
                    .get(self.active)
                    .and_then(|s| s.selection_blocks)
            })
            .or_else(|| {
                self.sessions
                    .get(self.active)
                    .and_then(|s| s.last_block())
                    .map(|b| b.id)
            });
        match action {
            A::NewTab => self.open_local_tab(),
            A::CloseTab => self.close_tab(self.active),
            A::ConnectSsh => {
                self.ssh_dialog_open = true;
                self.ssh_dest.clear();
            }
            A::ToggleFileViewer => self.file_viewer.open = !self.file_viewer.open,
            A::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            A::About => self.toasts.push("gterm — a Warp-style terminal in Rust".to_string()),
            A::Quit => {
                if let Some(ctx) = self.ctx_handle.as_ref() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            _ => {
                if let Some(id) = target {
                    self.handle_block_action(action, id);
                } else {
                    self.toasts.push("no block selected".to_string());
                }
            }
        }
    }

    fn handle_block_action(&mut self, action: menu::MenuAction, id: u64) {
        use menu::MenuAction as A;
        let Some(session) = self.sessions.get(self.active) else { return };
        let Some(block) = session.block_by_id(id) else { return };
        let ctx = self.ctx_handle.clone();
        let _ = ctx;
        match action {
            A::CopyAll => {
                let text = block.text.clone().unwrap_or_default();
                self.copy_text(text, "copied block");
            }
            A::CopyCommand => self.copy_text(block.command.clone(), "copied command"),
            A::CopyOutput => {
                let out = block.output_text();
                if out.is_empty() {
                    self.toasts.push("block has no output".to_string());
                } else {
                    self.copy_text(out, "copied output");
                }
            }
            A::CopyPrompt => {
                let meta = self.prompt_meta_text(id);
                self.copy_text(meta, "copied prompt");
            }
            A::CopyCwd => {
                if let Some(cwd) = block.cwd.clone() {
                    self.copy_text(cwd, "copied working directory");
                } else if let Some(s) = self.sessions.get(self.active) {
                    self.copy_text(s.cwd.clone(), "copied working directory");
                }
            }
            A::CopyBranch => {
                if let Some(git) = block.git.clone() {
                    self.copy_text(git.branch, "copied git branch");
                } else {
                    self.toasts.push("no git branch for this block".to_string());
                }
            }
            A::Rerun => {
                let cmd = block.command.clone();
                if cmd.trim().is_empty() {
                    self.toasts.push("nothing to rerun".to_string());
                    return;
                }
                if self.sessions.get(self.active).map(|s| s.kind) == Some(SessionKind::Ssh) {
                    if let Some(s) = self.sessions.get(self.active) {
                        s.send_ssh(SshOp::Exec(cmd));
                    }
                } else {
                    self.send_to_active(format!("{cmd}\r").as_bytes());
                }
            }
            A::ShareBlock => {
                let out = block.output_text();
                let md = format!("```bash\n{}\n```\n\n{}\n", block.command, out);
                self.copy_text(md, "block shared as markdown");
            }
            A::ShareSession => {
                let Some(session) = self.sessions.get(self.active) else { return };
                let mut md = String::new();
                for b in session.tracker.blocks().iter().rev().take(50).rev() {
                    md.push_str(&format!(
                        "## {}\n```bash\n{}\n```\n\n{}\n\n",
                        b.command,
                        b.command,
                        b.output_text()
                    ));
                    if md.len() > 100_000 {
                        break;
                    }
                }
                self.copy_text(md, "session shared as markdown");
            }
            A::SaveWorkflow => {
                let cmd = block.command.trim().to_string();
                if cmd.is_empty() {
                    self.toasts.push("nothing to save".to_string());
                    return;
                }
                match save_workflow(&cmd) {
                    Ok(path) => self.toasts.push(format!("saved workflow → {path}")),
                    Err(e) => self.toasts.push(format!("save failed: {e}")),
                }
            }
            A::FindInBlock => {
                self.find.open = true;
                self.find.block_scope = Some(id);
                self.pending_focus = Some(Id::unique("topbar-search"));
            }
            A::ToggleFilter => {
                self.find.filter = !self.find.filter;
                self.toasts.push(format!(
                    "block filter {}",
                    if self.find.filter { "on" } else { "off" }
                ));
            }
            A::ToggleBookmark => {
                if let Some(s) = self.sessions.get_mut(self.active) {
                    if s.bookmarks.contains(&id) {
                        s.bookmarks.remove(&id);
                        self.toasts.push("bookmark removed".to_string());
                    } else {
                        s.bookmarks.insert(id);
                        self.toasts.push("bookmarked".to_string());
                    }
                }
            }
            A::ScrollBlockTop => self.scroll_to_block(id, false, self.blocks_viewport_h()),
            A::ScrollBlockBottom => self.scroll_to_block(id, true, self.blocks_viewport_h()),
            _ => {}
        }
    }

    fn prompt_meta_text(&self, id: u64) -> String {
        let Some(session) = self.sessions.get(self.active) else { return String::new() };
        let block = session.block_by_id(id);
        let cwd = block
            .and_then(|b| b.cwd.clone())
            .unwrap_or_else(|| session.cwd.clone());
        let mut text = session.user_at_host.clone();
        if let Some(shell) = &session.shell_info {
            text.push_str(&format!(" {shell}"));
        }
        text.push(' ');
        text.push_str(&cwd);
        if let Some(git) = block.and_then(|b| b.git.clone()) {
            text.push_str(&format!(" git:({}{})", git.branch, if git.dirty { "*" } else { "" }));
        }
        text
    }

    fn copy_text(&mut self, text: String, msg: &str) {
        if text.is_empty() {
            self.toasts.push("nothing to copy".to_string());
            return;
        }
        if let Some(ctx) = self.ctx_handle.as_ref() {
            ctx.copy_text(text);
            self.toasts.push(msg.to_string());
        }
    }
}

fn save_workflow(cmd: &str) -> Result<String, String> {
    let dir = dirs::config_dir()
        .ok_or("no config dir")?
        .join("gterm");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("workflows.toml");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let name_base = cmd.split_whitespace().next().unwrap_or("workflow");
    let mut n = 1;
    let mut name = name_base.to_string();
    while existing.contains(&format!("name = \"{name}\"")) {
        n += 1;
        name = format!("{name_base}-{n}");
    }
    let entry = format!(
        "[[workflow]]\nname = \"{}\"\ncommand = \"{}\"\n\n",
        name,
        cmd.replace('\\', "\\\\").replace('"', "\\\"")
    );
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

// ---- keyboard ----

impl GtermApp {
    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Overlay focus wins.
        let search_focused = ctx.memory(|m| {
            m.has_focus(Id::unique("topbar-search")) || m.has_focus(Id::unique("sidebar-search"))
        });
        let dialog_open = self.ssh_dialog_open;
        let menu_open = self.menu.is_some();

        // Global shortcuts first.
        if self.global_shortcuts(ctx) {
            return;
        }
        if search_focused || dialog_open {
            return;
        }
        if menu_open {
            return;
        }

        let Some(session) = self.sessions.get(self.active) else { return };
        if session.kind == SessionKind::Ssh {
            self.ssh_editor_keys(ctx);
            return;
        }
        if session.mouse_mode() != MouseMode::Off {
            // Keys still go to the app; only pointer is captured.
        }

        let mut bytes: Vec<u8> = Vec::new();
        let mut copy_text: Option<String> = None;
        let mut accept_suggestion: Option<String> = None;
        let mut scroll_to_bottom = false;

        let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Copy => {
                    if let Some(s) = self.sessions.get(self.active) {
                        if let Some((a, b)) = s.selection {
                            copy_text = s
                                .term
                                .grid()
                                .text_range(a.min(b), a.max(b))
                                .or_else(|| s.last_block().map(|b| b.output_text()));
                        } else if let Some(b) = s.last_block() {
                            copy_text = Some(b.output_text());
                        }
                    }
                }
                egui::Event::Paste(text) => {
                    if let Some(s) = self.sessions.get(self.active) {
                        if s.term.grid().bracketed_paste() {
                            bytes.extend_from_slice(format!("\x1b[200~{text}\x1b[201~").as_bytes());
                        } else {
                            bytes.extend_from_slice(text.as_bytes());
                        }
                    }
                }
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    bytes.extend_from_slice(text.as_bytes());
                }
                egui::Event::Text(text) => {
                    bytes.extend_from_slice(text.as_bytes());
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    match key {
                        Key::Enter => {
                            bytes.push(b'\r');
                            scroll_to_bottom = true;
                        }
                        Key::Backspace => bytes.push(0x7f),
                        Key::Tab => bytes.push(b'\t'),
                        Key::Escape => bytes.extend_from_slice(b"\x1b"),
                        Key::ArrowUp => bytes.extend_from_slice(b"\x1b[A"),
                        Key::ArrowDown => bytes.extend_from_slice(b"\x1b[B"),
                        Key::ArrowRight => {
                            // → accepts the ghost suggestion at end-of-line.
                            if modifiers.is_none() {
                                if let Some(sug) = self.suggestion_for(
                                    self.sessions.get(self.active).unwrap(),
                                ) {
                                    if self.cursor_at_line_end() {
                                        accept_suggestion = Some(sug);
                                        continue;
                                    }
                                }
                            }
                            bytes.extend_from_slice(b"\x1b[C");
                        }
                        Key::ArrowLeft => bytes.extend_from_slice(b"\x1b[D"),
                        Key::Home => bytes.extend_from_slice(b"\x1b[H"),
                        Key::End => bytes.extend_from_slice(b"\x1b[F"),
                        Key::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
                        Key::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
                        Key::Delete => bytes.extend_from_slice(b"\x1b[3~"),
                        _ => {
                            if modifiers.ctrl {
                                if let Some(b) = ctrl_code(key) {
                                    bytes.push(b);
                                }
                            } else if modifiers.alt && !cfg!(target_os = "macos") {
                                // Linux/BSD: Alt+key = ESC prefix.
                                if let Some(b) = alt_byte(key) {
                                    bytes.extend_from_slice(&[0x1b, b]);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(sug) = accept_suggestion {
            self.send_to_active(sug.as_bytes());
        }
        if let Some(text) = copy_text {
            ctx.copy_text(text);
        }
        if !bytes.is_empty() {
            self.send_to_active(&bytes);
        }
        if scroll_to_bottom {
            if let Some(s) = self.sessions.get_mut(self.active) {
                s.scroll = 0.0;
            }
        }
    }

    fn cursor_at_line_end(&self) -> bool {
        let Some(session) = self.sessions.get(self.active) else { return false };
        let grid = session.term.grid();
        let line = match grid.line(grid.cursor_abs()) {
            Some(l) => l,
            None => return false,
        };
        let mut last = 0usize;
        for (col, cell) in line.cells().iter().enumerate() {
            if let gterm_core::CellContent::Char(_) = cell.content {
                last = col + 1;
            }
        }
        grid.cursor().col >= last
    }

    fn global_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        let mut handled = false;
        let mut jump_find: Option<bool> = None; // Some(true)=next, Some(false)=prev
        for ev in events {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            else {
                continue;
            };
            let cmd = modifiers.command;
            let shift = modifiers.shift;
            let alt = modifiers.alt;
            if cmd && matches!(key, Key::T) {
                self.open_local_tab();
                handled = true;
            } else if cmd && matches!(key, Key::W) {
                self.close_tab(self.active);
                handled = true;
            } else if cmd && matches!(key, Key::E) {
                self.file_viewer.open = !self.file_viewer.open;
                handled = true;
            } else if cmd && matches!(key, Key::Q) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                handled = true;
            } else if cmd && shift && alt && matches!(key, Key::C) {
                // ⌥⇧⌘C: copy output (checked before ⌘⇧C).
                let id = self.block_target();
                if let Some(id) = id {
                    self.handle_block_action(menu::MenuAction::CopyOutput, id);
                }
                handled = true;
            } else if cmd && shift && matches!(key, Key::C) {
                // ⌘⇧C: copy command of selected/last block.
                let id = self.block_target();
                if let Some(id) = id {
                    self.handle_block_action(menu::MenuAction::CopyCommand, id);
                }
                handled = true;
            } else if cmd && shift && matches!(key, Key::S) {
                let id = self.block_target();
                if let Some(id) = id {
                    self.handle_block_action(menu::MenuAction::ShareBlock, id);
                }
                handled = true;
            } else if cmd && !shift && matches!(key, Key::S) {
                let id = self.block_target();
                if let Some(id) = id {
                    self.handle_block_action(menu::MenuAction::SaveWorkflow, id);
                }
                handled = true;
            } else if cmd && matches!(key, Key::B) {
                let id = self.block_target();
                if let Some(id) = id {
                    self.handle_block_action(menu::MenuAction::ToggleBookmark, id);
                }
                handled = true;
            } else if cmd && matches!(key, Key::F) {
                self.find.open = true;
                self.find.block_scope = None;
                self.pending_focus = Some(Id::unique("topbar-search"));
                handled = true;
            } else if alt && shift && matches!(key, Key::F) {
                self.find.filter = !self.find.filter;
                handled = true;
            } else if matches!(key, Key::Escape) && self.find.open {
                self.find.open = false;
                self.find.block_scope = None;
                if let Some(host) = self.ime_host {
                    ctx.memory_mut(|m| m.request_focus(host));
                }
                handled = true;
            } else if cmd && matches!(key, Key::ArrowUp) {
                if shift {
                    if let Some(id) = self.block_target() {
                        self.scroll_to_block(id, false, self.blocks_viewport_h());
                    }
                } else if let Some(s) = self.sessions.get_mut(self.active) {
                    s.scroll = f32::MAX; // clamped to max next frame
                }
                handled = true;
            } else if cmd && matches!(key, Key::ArrowDown) {
                if shift {
                    if let Some(id) = self.block_target() {
                        self.scroll_to_block(id, true, self.blocks_viewport_h());
                    }
                } else if let Some(s) = self.sessions.get_mut(self.active) {
                    s.scroll = 0.0;
                }
                handled = true;
            } else if cmd {
                // ⌘1..⌘9 switch tabs.
                let digit = match key {
                    Key::Num1 => Some(1),
                    Key::Num2 => Some(2),
                    Key::Num3 => Some(3),
                    Key::Num4 => Some(4),
                    Key::Num5 => Some(5),
                    Key::Num6 => Some(6),
                    Key::Num7 => Some(7),
                    Key::Num8 => Some(8),
                    Key::Num9 => Some(9),
                    _ => None,
                };
                if let Some(d) = digit {
                    self.active = (d - 1).min(self.sessions.len().saturating_sub(1));
                    handled = true;
                }
            } else if self.find.open && matches!(key, Key::Enter) && modifiers.shift {
                let Some(session) = self.sessions.get(self.active) else { return handled };
                self.find.ensure_computed(session);
                let hit = self.find.prev().cloned();
                if let Some(hit) = hit {
                    self.apply_find_pick(find::FindPick::JumpBlock(hit.block_id));
                }
                handled = true;
            } else if self.find.open && matches!(key, Key::Enter) {
                jump_find = Some(true);
                handled = true;
            }
        }
        if let Some(next) = jump_find {
            if next {
                self.find_jump_next();
            }
        }
        handled
    }

    fn block_target(&self) -> Option<u64> {
        self.sessions.get(self.active).and_then(|s| {
            s.selection_blocks
                .or_else(|| s.last_block().map(|b| b.id))
        })
    }

    fn find_jump_next(&mut self) {
        let Some(session) = self.sessions.get(self.active) else { return };
        self.find.ensure_computed(session);
        let hit = self.find.next().cloned();
        if let Some(hit) = hit {
            self.apply_find_pick(find::FindPick::JumpBlock(hit.block_id));
        }
    }

    /// Line editor for ssh tabs: the app owns the buffer; Enter execs.
    fn ssh_editor_keys(&mut self, ctx: &egui::Context) {
        let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        let mut exec = false;
        for ev in events {
            match ev {
                egui::Event::Text(text) => {
                    self.ssh_insert(text);
                }
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    self.ssh_insert(text);
                }
                egui::Event::Paste(text) => {
                    self.ssh_insert(text);
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    Key::Enter if !modifiers.shift => exec = true,
                    Key::Backspace => {
                        let s = self.sessions.get_mut(self.active).unwrap();
                        if s.ssh_cursor > 0 {
                            let idx = s.ssh_char_index(s.ssh_cursor - 1);
                            s.ssh_input.remove(idx);
                            s.ssh_cursor -= 1;
                        }
                    }
                    Key::Delete => {
                        let s = self.sessions.get_mut(self.active).unwrap();
                        let n = s.ssh_input.chars().count();
                        if s.ssh_cursor < n {
                            let idx = s.ssh_char_index(s.ssh_cursor + 1);
                            s.ssh_input.remove(idx);
                        }
                    }
                    Key::ArrowLeft => {
                        let s = self.sessions.get_mut(self.active).unwrap();
                        s.ssh_cursor = s.ssh_cursor.saturating_sub(1);
                    }
                    Key::ArrowRight => {
                        // Accept suggestion at end, else move.
                        if let Some(sug) = self.suggestion_for(self.sessions.get(self.active).unwrap())
                        {
                            let n = self.sessions.get(self.active).unwrap().ssh_input.chars().count();
                            if self.sessions.get(self.active).unwrap().ssh_cursor == n {
                                self.sessions.get_mut(self.active).unwrap().ssh_input.push_str(&sug);
                                let s = self.sessions.get_mut(self.active).unwrap();
                                s.ssh_cursor = s.ssh_input.chars().count();
                                continue;
                            }
                        }
                        let s = self.sessions.get_mut(self.active).unwrap();
                        let n = s.ssh_input.chars().count();
                        s.ssh_cursor = (s.ssh_cursor + 1).min(n);
                    }
                    Key::Home => {
                        self.sessions.get_mut(self.active).unwrap().ssh_cursor = 0;
                    }
                    Key::End => {
                        let s = self.sessions.get_mut(self.active).unwrap();
                        s.ssh_cursor = s.ssh_input.chars().count();
                    }
                    Key::ArrowUp => {
                        self.ssh_history_step(-1);
                    }
                    Key::ArrowDown => {
                        self.ssh_history_step(1);
                    }
                    Key::Escape => {
                        self.sessions.get_mut(self.active).unwrap().ssh_input.clear();
                        self.sessions.get_mut(self.active).unwrap().ssh_cursor = 0;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        if exec {
            let cmd = self.sessions.get(self.active).unwrap().ssh_input.trim().to_string();
            if !cmd.is_empty() {
                self.history.retain(|h| h != &cmd);
                self.history.insert(0, cmd.clone());
                if let Some(s) = self.sessions.get(self.active) {
                    s.send_ssh(SshOp::Exec(cmd));
                }
            }
            let s = self.sessions.get_mut(self.active).unwrap();
            s.ssh_input.clear();
            s.ssh_cursor = 0;
            s.ssh_history_idx = None;
            s.scroll = 0.0;
        }
    }

    fn ssh_insert(&mut self, text: String) {
        let Some(s) = self.sessions.get_mut(self.active) else { return };
        let idx = s.ssh_char_index(s.ssh_cursor);
        s.ssh_input.insert_str(idx, &text);
        s.ssh_cursor += text.chars().count();
    }

    fn ssh_history_step(&mut self, dir: i32) {
        if self.history.is_empty() {
            return;
        }
        let Some(s) = self.sessions.get_mut(self.active) else { return };
        let idx = match s.ssh_history_idx {
            None => {
                if dir < 0 {
                    Some(0usize)
                } else {
                    None
                }
            }
            Some(i) => {
                let ni = i as i32 + dir;
                if ni < 0 {
                    Some(0)
                } else if (ni as usize) >= self.history.len() {
                    s.ssh_input.clear();
                    s.ssh_cursor = 0;
                    s.ssh_history_idx = None;
                    return;
                } else {
                    Some(ni as usize)
                }
            }
        };
        if let Some(i) = idx {
            s.ssh_history_idx = Some(i);
            s.ssh_input = self.history[i].clone();
            s.ssh_cursor = s.ssh_input.chars().count();
        }
    }
}

// ---- IME host + drops ----

impl GtermApp {
    /// Hidden, focused single-line field so macOS keeps the IME alive for
    /// dead keys / accents; the terminal consumed raw events earlier in the
    /// frame and whatever lands here is discarded next frame.
    fn render_ime_host(&mut self, _ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.ssh_dialog_open {
            return;
        }
        let search_focused = ctx.memory(|m| {
            m.has_focus(Id::unique("topbar-search")) || m.has_focus(Id::unique("sidebar-search"))
        });
        if search_focused {
            return;
        }
        self.ime_buffer.clear();
        let ime_buffer = &mut self.ime_buffer;
        let out = egui::Area::new(Id::unique("gterm-ime-area"))
            .order(egui::Order::Background)
            .fixed_pos(egui::pos2(-400.0, -400.0))
            .constrain(false)
            .show(ctx, |ui| {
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
        let host_id = out.inner.response.id;
        let focused = ctx.memory(|m| m.focused());
        let refocus = focused.is_none() || focused == Some(host_id);
        self.ime_host = Some(host_id);
        if refocus && self.pending_focus.is_none() {
            ctx.memory_mut(|m| m.request_focus(host_id));
        }
        if let Some(id) = self.pending_focus.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx
            .input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
        for path in dropped {
            if let Some(s) = self.sessions.get(self.active) {
                if s.kind == SessionKind::Ssh {
                    s.upload(&path.display().to_string());
                    self.toasts.push("upload started".to_string());
                } else if let Some(text) = path.to_str() {
                    self.send_to_active(format!("{text:?} ").as_bytes());
                }
            }
        }
    }
}

fn ctrl_code(key: Key) -> Option<u8> {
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

fn alt_byte(key: Key) -> Option<u8> {
    match key {
        Key::A => Some(b'a'),
        Key::B => Some(b'b'),
        Key::C => Some(b'c'),
        Key::D => Some(b'd'),
        Key::E => Some(b'e'),
        Key::F => Some(b'f'),
        Key::G => Some(b'g'),
        Key::H => Some(b'h'),
        Key::I => Some(b'i'),
        Key::J => Some(b'j'),
        Key::K => Some(b'k'),
        Key::L => Some(b'l'),
        Key::M => Some(b'm'),
        Key::N => Some(b'n'),
        Key::O => Some(b'o'),
        Key::P => Some(b'p'),
        Key::Q => Some(b'q'),
        Key::R => Some(b'r'),
        Key::S => Some(b's'),
        Key::T => Some(b't'),
        Key::U => Some(b'u'),
        Key::V => Some(b'v'),
        Key::W => Some(b'w'),
        Key::X => Some(b'x'),
        Key::Y => Some(b'y'),
        Key::Z => Some(b'z'),
        Key::Num0 => Some(b'0'),
        Key::Num1 => Some(b'1'),
        Key::Num2 => Some(b'2'),
        Key::Num3 => Some(b'3'),
        Key::Num4 => Some(b'4'),
        Key::Num5 => Some(b'5'),
        Key::Num6 => Some(b'6'),
        Key::Num7 => Some(b'7'),
        Key::Num8 => Some(b'8'),
        Key::Num9 => Some(b'9'),
        _ => None,
    }
}

fn mouse_mods(ctx: &egui::Context) -> u8 {
    ctx.input(|i| {
        let m = i.modifiers;
        let mut v = 0u8;
        if m.shift {
            v |= 4;
        }
        if m.alt {
            v |= 8;
        }
        if m.ctrl || m.command {
            v |= 16;
        }
        v
    })
}

fn detect_user_at_host() -> String {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
    let host = std::env::var("HOST")
        .ok()
        .filter(|h| !h.is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_else(|| "localhost".to_string());
    format!("{user}@{host}")
}
