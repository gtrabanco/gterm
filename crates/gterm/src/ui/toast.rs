//! Lightweight status toasts (bottom-right of the main area).

use std::time::{Duration, Instant};

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Shape, Vec2};

use crate::theme::Theme;

const LIFETIME: Duration = Duration::from_secs(4);
const MAX_ITEMS: usize = 4;

pub struct Toast {
    pub text: String,
    pub at: Instant,
}

#[derive(Default)]
pub struct Toasts {
    pub items: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, text: impl Into<String>) {
        self.items.push(Toast {
            text: text.into(),
            at: Instant::now(),
        });
        if self.items.len() > MAX_ITEMS {
            self.items.remove(0);
        }
    }

    pub fn prune(&mut self) {
        self.items.retain(|t| t.at.elapsed() < LIFETIME);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Draw the stack anchored to the bottom-right of `area`. Returns true when
/// anything is visible (keep repainting for the fade).
pub fn draw(painter: &egui::Painter, area: Rect, toasts: &Toasts, theme: &Theme, font_size: f32) -> bool {
    if toasts.items.is_empty() {
        return false;
    }
    let font = FontId::monospace(font_size * 0.85);
    let mut y = area.bottom() - 14.0;
    let right = area.right() - 14.0;
    for toast in toasts.items.iter().rev() {
        let text = toast.text.clone();
        let w = (text.chars().count() as f32 * font.size * 0.6 + 24.0).min(460.0);
        let h = font.size * 2.0;
        y -= h + 8.0;
        let rect = Rect::from_min_size(Pos2::new(right - w, y), Vec2::new(w, h));
        let alpha = fade(toast.at);
        let bg = egui::Color32::from_rgba_premultiplied(
            theme.popup_bg.r(),
            theme.popup_bg.g(),
            theme.popup_bg.b(),
            (255.0 * alpha) as u8,
        );
        painter.add(Shape::rect_filled(rect, CornerRadius::same(8), bg));
        painter.add(Shape::rect_stroke(
            rect,
            CornerRadius::same(8),
            egui::Stroke::new(1.0, theme.border),
    egui::StrokeKind::Middle,
));
        painter.text(
            Pos2::new(rect.center().x, rect.center().y),
            Align2::CENTER_CENTER,
            &text,
            font.clone(),
            theme.dim,
        );
    }
    true
}

fn fade(at: Instant) -> f32 {
    let left = LIFETIME.saturating_sub(at.elapsed()).as_secs_f32();
    (left / 0.5).clamp(0.0, 1.0)
}
