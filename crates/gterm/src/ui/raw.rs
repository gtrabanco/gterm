//! Full-bleed raw grid rendering for alt-screen apps (vim, htop, less).

use egui::{Align2, FontId, Pos2, Rect, Shape, Vec2};

use crate::session::Session;
use crate::theme::{GlyphMetrics, Theme};

use super::blocks::styled_runs;
use super::input::blink_on;

const PAD: f32 = 6.0;

#[allow(clippy::too_many_arguments)]
pub fn draw_raw_grid(
    painter: &egui::Painter,
    area: Rect,
    session: &Session,
    m: &GlyphMetrics,
    theme: &Theme,
    font_size: f32,
    anim_time: f64,
) {
    let grid = session.term.grid();
    let lines = grid.screen_lines();
    for (row, line) in lines.iter().enumerate() {
        let y = area.top() + PAD + row as f32 * m.height;
        if y > area.bottom() {
            break;
        }
        for (start_col, end_col, text, style) in styled_runs(line, grid.cols()) {
            if text.trim().is_empty() {
                continue;
            }
            let x = area.left() + PAD + start_col as f32 * m.width;
            let w = (end_col - start_col) as f32 * m.width;
            let fg = theme.resolve(style.fg);
            if style.bg != gterm_core::Color::Default {
                painter.add(Shape::rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, m.height)),
                    egui::CornerRadius::ZERO,
                    theme.resolve(style.bg),
                ));
            }
            let fg = if style.inverse { invert(fg) } else { fg };
            let font = FontId::monospace(font_size);
            if style.bold {
                painter.text(Pos2::new(x + 0.35, y), Align2::LEFT_TOP, &text, font.clone(), fg);
            }
            painter.text(Pos2::new(x, y), Align2::LEFT_TOP, &text, font, fg);
            if style.underline {
                painter.line_segment(
                    [Pos2::new(x, y + m.height - 1.5), Pos2::new(x + w, y + m.height - 1.5)],
                    egui::Stroke::new(1.0, fg),
                );
            }
        }
    }

    if grid.cursor_visible() && blink_on(anim_time) {
        let c = grid.cursor();
        painter.add(Shape::rect_filled(
            Rect::from_min_size(
                Pos2::new(
                    area.left() + PAD + c.col as f32 * m.width,
                    area.top() + PAD + c.row as f32 * m.height,
                ),
                Vec2::new(m.width, m.height),
            ),
            egui::CornerRadius::same(2),
            theme.cursor,
        ));
    }
}

fn invert(c: egui::Color32) -> egui::Color32 {
    egui::Color32::from_rgb(255 - c.r(), 255 - c.g(), 255 - c.b())
}
