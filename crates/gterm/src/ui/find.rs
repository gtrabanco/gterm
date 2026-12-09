//! Find in session: matches over block text, jump list dropdown, block
//! filter mode, optional scope to one block (Find within block).

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Shape, Vec2};

use gterm_core::BlockState;

use crate::session::Session;
use crate::theme::Theme;

#[derive(Debug, Clone)]
pub struct FindHit {
    pub block_id: u64,
    pub line_abs: u64,
    /// Block command for the jump list.
    pub command: String,
}

#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub query: String,
    pub current: usize,
    /// Block filter mode (⌥⇧F): only blocks matching the query render.
    pub filter: bool,
    /// Restrict matches to one block (Find within block).
    pub block_scope: Option<u64>,
    hits: Vec<FindHit>,
    computed_for: Option<(u64, String, u64)>,
}

impl FindState {
    pub fn invalidate(&mut self) {
        self.computed_for = None;
    }

    pub fn hits(&self) -> &[FindHit] {
        &self.hits
    }

    pub fn ensure_computed(&mut self, session: &Session) {
        let key = (
            session.id,
            self.query.to_lowercase(),
            session.tracker.blocks().len() as u64,
        );
        if self.computed_for.as_ref() == Some(&key) {
            return;
        }
        self.computed_for = Some(key);
        self.hits.clear();
        let q = self.query.to_lowercase();
        if q.is_empty() {
            return;
        }
        let grid = session.term.grid();
        let mut count = 0usize;
        for block in session.tracker.blocks() {
            if let Some(scope) = self.block_scope {
                if block.id != scope {
                    continue;
                }
            }
            let text = block.text.clone().unwrap_or_else(|| {
                grid.text_range(block.start_abs, block.end_abs)
                    .unwrap_or_default()
            });
            for (i, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&q) {
                    self.hits.push(FindHit {
                        block_id: block.id,
                        line_abs: block.start_abs + i as u64,
                        command: block.command.clone(),
                    });
                    count += 1;
                    if count >= 2000 {
                        return;
                    }
                }
            }
        }
    }

    pub fn next(&mut self) -> Option<&FindHit> {
        if self.hits.is_empty() {
            return None;
        }
        self.current = (self.current + 1).min(self.hits.len() - 1);
        self.hits.get(self.current)
    }

    pub fn prev(&mut self) -> Option<&FindHit> {
        if self.hits.is_empty() {
            return None;
        }
        self.current = self.current.saturating_sub(1);
        self.hits.get(self.current)
    }
}

/// Things the user can pick from the search dropdown.
#[derive(Debug, Clone)]
pub enum FindPick {
    JumpBlock(u64),
    OpenFile(std::path::PathBuf),
    SwitchTab(usize),
}

/// Dropdown under the top-bar search field: block hits, files in the cwd,
/// matching tabs.
#[allow(clippy::too_many_arguments)]
pub fn draw_dropdown(
    ctx: &egui::Context,
    search_rect: Rect,
    find: &FindState,
    session: &Session,
    sessions: &[Session],
    active: usize,
    cwd_files: &[String],
    theme: &Theme,
    font_size: f32,
) -> Vec<FindPick> {
    if !find.open || find.query.is_empty() {
        return Vec::new();
    }
    let mut picks = Vec::new();
    let width = search_rect.width().max(480.0);
    let row_h = 26.0;
    let head_h = 22.0;

    let block_hits = find.hits();
    let block_rows = block_hits.len().min(8);
    let file_rows = cwd_files.iter().take(6).count();
    let tab_rows: Vec<usize> = sessions
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            *i != active
                && format!("{} {}", s.title(), s.cwd).to_lowercase().contains(&find.query.to_lowercase())
        })
        .map(|(i, _)| i)
        .take(4)
        .collect();
    let has_files = session.kind == crate::session::SessionKind::Local;

    if block_rows == 0 && file_rows == 0 && tab_rows.is_empty() {
        return picks;
    }
    let total_h = 12.0
        + block_rows as f32 * (head_h * if block_rows > 0 { 1.0 } else { 0.0 } + row_h)
        + if block_rows > 0 { head_h } else { 0.0 }
        + file_rows as f32 * row_h
        + if file_rows > 0 { head_h } else { 0.0 }
        + tab_rows.len() as f32 * row_h
        + if !tab_rows.is_empty() { head_h } else { 0.0 }
        + 10.0;

    let pos = Pos2::new(search_rect.center().x - width * 0.5, search_rect.bottom() + 6.0);
    egui::Area::new(Id::unique("gterm-find-dropdown"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .constrain(false)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme.popup_bg)
                .corner_radius(CornerRadius::same(10))
                .stroke(egui::Stroke::new(1.0, theme.border_strong))
                .shadow(theme.popup_shadow())
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(width, total_h));
                    ui.set_max_size(Vec2::new(width, total_h));
                    let rect = ui.max_rect();
                    let painter = ui.painter();
                    let mut y = rect.top() + 6.0;

                    if block_rows > 0 {
                        section(painter, &mut y, rect, "Blocks", theme, font_size);
                        for hit in block_hits.iter().take(block_rows) {
                            let row = Rect::from_min_size(
                                Pos2::new(rect.left() + 8.0, y),
                                Vec2::new(width - 16.0, row_h),
                            );
                            let resp = ui
                                .interact(row, Id::unique(("find-b", hit.block_id, y as u64)), egui::Sense::click());
                            if resp.hovered() {
                                painter.add(Shape::rect_filled(
                                    row,
                                    CornerRadius::same(6),
                                    theme.accent_soft,
                                ));
                            }
                            let label = if hit.command.is_empty() {
                                "(output)".to_string()
                            } else {
                                hit.command.clone()
                            };
                            let state = session
                                .block_by_id(hit.block_id)
                                .map(|b| b.state)
                                .unwrap_or(BlockState::Unknown);
                            let (icon, color) = match state {
                                BlockState::Finished => ("●", theme.ok),
                                BlockState::Failed => ("●", theme.err),
                                BlockState::Running => ("●", theme.accent),
                                BlockState::Unknown => ("●", theme.faint),
                            };
                            painter.text(
                                Pos2::new(row.left() + 10.0, row.center().y),
                                Align2::LEFT_CENTER,
                                icon,
                                FontId::monospace(font_size),
                                color,
                            );
                            painter.text(
                                Pos2::new(row.left() + 26.0, row.center().y),
                                Align2::LEFT_CENTER,
                                &ellipsize(&label, 60),
                                FontId::monospace(font_size * 0.9),
                                theme.fg,
                            );
                            if resp.clicked() {
                                picks.push(FindPick::JumpBlock(hit.block_id));
                            }
                            y += row_h;
                        }
                    }

                    if has_files && file_rows > 0 {
                        section(painter, &mut y, rect, "Files", theme, font_size);
                        for f in cwd_files.iter().take(6) {
                            let row = Rect::from_min_size(
                                Pos2::new(rect.left() + 8.0, y),
                                Vec2::new(width - 16.0, row_h),
                            );
                            let resp = ui
                                .interact(row, Id::unique(("find-f", f.clone())), egui::Sense::click());
                            if resp.hovered() {
                                painter.add(Shape::rect_filled(
                                    row,
                                    CornerRadius::same(6),
                                    theme.accent_soft,
                                ));
                            }
                            super::icons::file(
                                painter,
                                Rect::from_center_size(
                                    Pos2::new(row.left() + 14.0, row.center().y),
                                    Vec2::splat(12.0),
                                ),
                                theme.dim,
                            );
                            painter.text(
                                Pos2::new(row.left() + 26.0, row.center().y),
                                Align2::LEFT_CENTER,
                                &ellipsize(f, 70),
                                FontId::monospace(font_size * 0.9),
                                theme.fg,
                            );
                            if resp.clicked() {
                                picks.push(FindPick::OpenFile(
                                    std::path::PathBuf::from(session.cwd.clone()).join(f),
                                ));
                            }
                            y += row_h;
                        }
                    }

                    if !tab_rows.is_empty() {
                        section(painter, &mut y, rect, "Sessions", theme, font_size);
                        for i in tab_rows {
                            let row = Rect::from_min_size(
                                Pos2::new(rect.left() + 8.0, y),
                                Vec2::new(width - 16.0, row_h),
                            );
                            let resp = ui
                                .interact(row, Id::unique(("find-t", i)), egui::Sense::click());
                            if resp.hovered() {
                                painter.add(Shape::rect_filled(
                                    row,
                                    CornerRadius::same(6),
                                    theme.accent_soft,
                                ));
                            }
                            let title = sessions[i].title();
                            painter.text(
                                Pos2::new(row.left() + 12.0, row.center().y),
                                Align2::LEFT_CENTER,
                                &ellipsize(&title, 60),
                                FontId::monospace(font_size * 0.9),
                                theme.fg,
                            );
                            if resp.clicked() {
                                picks.push(FindPick::SwitchTab(i));
                            }
                            y += row_h;
                        }
                    }
                });
        });
    picks
}

fn section(painter: &egui::Painter, y: &mut f32, rect: Rect, label: &str, theme: &Theme, font_size: f32) {
    painter.text(
        Pos2::new(rect.left() + 10.0, *y + 10.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(font_size * 0.75),
        theme.faint,
    );
    *y += 22.0;
}

fn ellipsize(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
