//! The pinned input card at the bottom: the live prompt zone rendered as a
//! Warp-style input box. For local tabs the shell's line editor (zle) is the
//! editor; its echo is drawn here. For ssh tabs the app owns a small line
//! buffer (exec channels take whole commands). Ghost autosuggestions are
//! drawn after the input; → accepts them.

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Shape, Stroke, Vec2};

use crate::session::{Session, SessionKind};
use crate::theme::{GlyphMetrics, Theme};

use super::blocks::CARD_MARGIN_X;

/// Lines of the input zone shown before older lines get clipped.
const ZONE_MAX: u64 = 10;
/// Padding inside the card.
const PAD_V: f32 = 9.0;
const PAD_H: f32 = 12.0;
/// Distance from the bottom edge of the main area.
const BOTTOM_GAP: f32 = 10.0;

pub struct InputCard {
    pub rect: Rect,
}

/// Height the input card will occupy for the current zone (for layout math
/// before painting).
pub fn card_height(session: &Session, m: &GlyphMetrics) -> f32 {
    let Some((zs, ze)) = session.input_zone() else {
        return 0.0;
    };
    let lines = (ze - zs + 1).min(ZONE_MAX) as f32;
    lines * m.height + 2.0 * PAD_V
}

#[allow(clippy::too_many_arguments)]
pub fn draw_input(
    painter: &egui::Painter,
    area: Rect,
    session: &Session,
    m: &GlyphMetrics,
    theme: &Theme,
    font_size: f32,
    suggestion: Option<&str>,
    anim_time: f64,
) -> Option<InputCard> {
    let (zs, ze) = session.input_zone()?;
    let total = ze - zs + 1;
    let shown = total.min(ZONE_MAX);
    let first = ze + 1 - shown;
    let height = shown as f32 * m.height + 2.0 * PAD_V;
    let rect = Rect::from_min_max(
        Pos2::new(area.left() + CARD_MARGIN_X, area.bottom() - height - BOTTOM_GAP),
        Pos2::new(area.right() - CARD_MARGIN_X, area.bottom() - BOTTOM_GAP),
    );

    painter.add(Shape::rect_filled(
        rect,
        CornerRadius::same(10),
        theme.input_bg,
    ));
    painter.add(Shape::rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, theme.border_strong),
    egui::StrokeKind::Middle,
));

    let grid = session.term.grid();
    let text_x = rect.left() + PAD_H + m.width * 2.0;
    let row_y = |abs: u64| rect.top() + PAD_V + (abs - first) as f32 * m.height;

    // Prefix glyph on the prompt line (local) or active line (ssh).
    let prefix_abs = match session.kind {
        SessionKind::Local => session.tracker.prompt_zone().unwrap_or(zs),
        SessionKind::Ssh => ze,
    };
    if prefix_abs >= first {
        match session.kind {
            SessionKind::Local => {
                // Vector chevron only when the prompt row is actually blank
                // (opt-in blank_prompt). With a real shell prompt echoed
                // there, doubling a chevron on top of it would look wrong.
                let prompt_blank = grid
                    .line(prefix_abs)
                    .map(|l| l.text().trim().is_empty())
                    .unwrap_or(true);
                if prompt_blank {
                    let box_r = Rect::from_min_size(
                        Pos2::new(rect.left() + PAD_H, row_y(prefix_abs)),
                        Vec2::new(m.width * 2.0, m.height),
                    );
                    super::icons::chevron(painter, box_r, theme.accent, false);
                }
            }
            SessionKind::Ssh => {
                painter.text(
                    Pos2::new(rect.left() + PAD_H, row_y(prefix_abs)),
                    Align2::LEFT_TOP,
                    "$",
                    FontId::monospace(font_size),
                    theme.faint,
                );
            }
        }
    }

    // Grid rows of the zone (local tabs). SSH renders its own buffer below.
    if session.kind == SessionKind::Local {
        let mut abs = first;
        while abs <= ze {
            if let Some(line) = grid.line(abs) {
                let y = row_y(abs);
                for (start_col, _end_col, text, style) in super::blocks::styled_runs(line, line.cells().len()) {
                    if text.trim().is_empty() {
                        continue;
                    }
                    let x = text_x + start_col as f32 * m.width;
                    let fg = theme.resolve(style.fg);
                    let fg = if style.inverse { invert(fg) } else { fg };
                    let font = FontId::monospace(font_size);
                    if style.bold {
                        painter.text(Pos2::new(x + 0.35, y), Align2::LEFT_TOP, &text, font.clone(), fg);
                    }
                    painter.text(Pos2::new(x, y), Align2::LEFT_TOP, &text, font, fg);
                }
            }
            abs += 1;
        }

        // Ghost autosuggestion after the last typed char on the cursor line.
        if let (Some(sug), Some(cur)) = (suggestion, grid_last_col(grid)) {
            let c = grid.cursor();
            let cursor_abs = grid.cursor_abs();
            if cursor_abs <= ze && !sug.is_empty() && c.col >= cur {
                let y = row_y(cursor_abs.min(ze));
                painter.text(
                    Pos2::new(text_x + c.col as f32 * m.width, y),
                    Align2::LEFT_TOP,
                    sug,
                    FontId::monospace(font_size),
                    theme.faint,
                );
            }
        }

        // Block cursor, blinking, when inside the zone.
        if grid.cursor_visible() {
            let c = grid.cursor();
            let cursor_abs = grid.cursor_abs();
            if cursor_abs >= first && cursor_abs <= ze {
                if blink_on(anim_time) {
                    painter.add(Shape::rect_filled(
                        Rect::from_min_size(
                            Pos2::new(text_x + c.col as f32 * m.width, row_y(cursor_abs)),
                            Vec2::new(m.width, m.height),
                        ),
                        CornerRadius::same(2),
                        theme.cursor,
                    ));
                }
            }
        }
    } else {
        // SSH tab: the app owns the line buffer.
        let y = row_y(ze);
        painter.text(
            Pos2::new(text_x, y),
            Align2::LEFT_TOP,
            &session.ssh_input,
            FontId::monospace(font_size),
            theme.fg,
        );
        if let Some(sug) = suggestion {
            if !sug.is_empty() {
                let w = session.ssh_input.chars().count() as f32 * m.width;
                painter.text(
                    Pos2::new(text_x + w, y),
                    Align2::LEFT_TOP,
                    sug,
                    FontId::monospace(font_size),
                    theme.faint,
                );
            }
        }
        if blink_on(anim_time) {
            let col = session.ssh_cursor.min(session.ssh_input.chars().count());
            painter.add(Shape::rect_filled(
                Rect::from_min_size(
                    Pos2::new(text_x + col as f32 * m.width, y),
                    Vec2::new(m.width, m.height),
                ),
                CornerRadius::same(2),
                theme.cursor,
            ));
        }
    }

    Some(InputCard { rect })
}

/// Last non-empty column on the newest line, +1 (where ghost text goes).
fn grid_last_col(grid: &gterm_core::grid::Grid) -> Option<usize> {
    let line = grid.line(grid.last_abs())?;
    let mut last = None;
    for (col, cell) in line.cells().iter().enumerate() {
        if let gterm_core::CellContent::Char(_) = cell.content {
            last = Some(col + 1);
        }
    }
    last
}

pub fn blink_on(anim_time: f64) -> bool {
    (anim_time * 2.0) as i64 % 2 == 0
}

fn invert(c: Color32) -> Color32 {
    Color32::from_rgb(255 - c.r(), 255 - c.g(), 255 - c.b())
}
