//! Session header chips: user@host, runtime, cwd, git branch.

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Shape, Vec2};

use crate::session::Session;
use crate::theme::Theme;

use super::blocks::shorten_home;

const CHIP_H: f32 = 24.0;

#[allow(clippy::too_many_arguments)]
pub fn draw_chips(
    painter: &egui::Painter,
    rect: Rect,
    session: &Session,
    theme: &Theme,
    font_size: f32,
    filter_active: bool,
) {
    let font = FontId::monospace(font_size * 0.78);
    let text_color = theme.dim;
    let mut x = rect.left() + 12.0;
    let cy = rect.center().y;

    // user@host
    x = chip(painter, rect, x, cy, Some(super::icons::user), &session.user_at_host, theme, &font, text_color);
    // runtime
    if let Some(shell) = &session.shell_info {
        x = chip(painter, rect, x, cy, Some(super::icons::terminal), shell, theme, &font, text_color);
    }
    // cwd (middle-ellipsized when long)
    let cwd = shorten_home(&session.cwd);
    let cwd = middle_ellipsize(&cwd, 44);
    x = chip(painter, rect, x, cy, Some(super::icons::folder), &cwd, theme, &font, text_color);
    // git branch
    if let Some(git) = &session.last_git {
        let label = format!("{}{}", git.branch, if git.dirty { "*" } else { "" });
        let _ = chip(painter, rect, x, cy, Some(super::icons::branch), &label, theme, &font, text_color);
    }

    // Right side: active filter chip, ssh upload progress.
    let mut rx = rect.right() - 12.0;
    if let Some((sent, total)) = session.ssh_progress {
        let frac = if total > 0 { sent as f32 / total as f32 } else { 0.0 };
        let label = format!("upload {:.0}%", frac * 100.0);
        let w = label.chars().count() as f32 * font.size * 0.6 + 22.0;
        rx -= w;
        let r = Rect::from_min_size(Pos2::new(rx, cy - CHIP_H * 0.5), Vec2::new(w, CHIP_H));
        painter.add(Shape::rect_filled(r, CornerRadius::same(6), theme.chip_bg));
        painter.text(
            Pos2::new(r.center().x + 6.0, cy),
            Align2::CENTER_CENTER,
            &label,
            font.clone(),
            theme.accent,
        );
    }
    if filter_active {
        let label = "filtered";
        let w = label.chars().count() as f32 * font.size * 0.6 + 22.0;
        rx -= w;
        let r = Rect::from_min_size(Pos2::new(rx, cy - CHIP_H * 0.5), Vec2::new(w, CHIP_H));
        painter.add(Shape::rect_filled(r, CornerRadius::same(6), theme.accent_soft));
        painter.text(
            Pos2::new(r.center().x + 6.0, cy),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            theme.accent,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn chip(
    painter: &egui::Painter,
    _area: Rect,
    x: f32,
    cy: f32,
    icon: Option<fn(&egui::Painter, Rect, egui::Color32)>,
    label: &str,
    theme: &Theme,
    font: &FontId,
    color: egui::Color32,
) -> f32 {
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let text_w = label.chars().count() as f32 * font.size * 0.6;
    let w = icon_w + text_w + 16.0;
    let r = Rect::from_min_size(Pos2::new(x, cy - CHIP_H * 0.5), Vec2::new(w, CHIP_H));
    painter.add(Shape::rect_filled(r, CornerRadius::same(6), theme.chip_bg));
    let mut tx = r.left() + 8.0;
    if let Some(draw) = icon {
        let ir = Rect::from_center_size(Pos2::new(tx + 6.0, cy), Vec2::splat(11.0));
        draw(painter, ir, theme.dim);
        tx += icon_w;
    }
    painter.text(
        Pos2::new(tx, cy),
        Align2::LEFT_CENTER,
        label,
        font.clone(),
        color,
    );
    r.right() + 6.0
}

/// Keep the head and tail when too long: `~/.co…/gterm/target`.
pub fn middle_ellipsize(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.to_string();
    }
    let keep = max_chars - 1;
    let head = keep * 2 / 3;
    let tail = keep - head;
    let head_s: String = s.chars().take(head).collect();
    let tail_s: String = s.chars().skip(n - tail).collect();
    format!("{head_s}…{tail_s}")
}
