//! Left sidebar: tab search + vertical tab cards (icon, title, shortcut,
//! cwd, git branch). ~330px, collapsible.

use egui::{Align2, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::session::Session;
use crate::theme::Theme;

pub const SIDEBAR_W: f32 = 330.0;
const CARD_H: f32 = 62.0;
const CARD_GAP: f32 = 6.0;
const PAD: f32 = 10.0;

pub struct SidebarHits {
    pub plus: Option<Rect>,
    pub cards: Vec<(usize, Rect)>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar(
    ui: &mut egui::Ui,
    sessions: &[Session],
    active: usize,
    query: &mut String,
    theme: &Theme,
    font_size: f32,
) -> SidebarHits {
    let mut hits = SidebarHits { plus: None, cards: Vec::new() };
    let rect = ui.max_rect();
    let painter = ui.painter().clone();

    // Header row: search + filter + plus.
    let head_h = 44.0;
    let search_rect = Rect::from_min_max(
        Pos2::new(rect.left() + PAD, rect.top() + 8.0),
        Pos2::new(rect.right() - PAD - 62.0, rect.top() + 8.0 + 28.0),
    );
    let focused = ui.ctx().memory(|m| m.has_focus(Id::unique("sidebar-search")));
    painter.add(Shape::rect_filled(
        search_rect,
        CornerRadius::same(7),
        theme.input_bg,
    ));
    painter.add(Shape::rect_stroke(
        search_rect,
        CornerRadius::same(7),
        Stroke::new(1.0, if focused { theme.accent } else { theme.border }),
    egui::StrokeKind::Middle,
));
    ui.put(
        search_rect,
        egui::TextEdit::singleline(query)
            .id_salt("sidebar-search")
            .frame(egui::Frame::NONE)
            .desired_width(search_rect.width())
            .font(egui::TextStyle::Body)
            .text_color(theme.fg)
            .hint_text("Search tabs..."),
    );

    let plus_rect = Rect::from_min_max(
        Pos2::new(rect.right() - PAD - 26.0, rect.top() + 10.0),
        Pos2::new(rect.right() - PAD, rect.top() + 10.0 + 24.0),
    );
    let plus_resp = ui.interact(plus_rect, Id::unique("sidebar-plus"), Sense::click());
    if plus_resp.hovered() {
        painter.add(Shape::rect_filled(plus_rect, CornerRadius::same(6), theme.accent_soft));
    }
    super::icons::plus(&painter, plus_rect, theme.fg);
    hits.plus = Some(plus_rect);

    let filter_rect = Rect::from_min_max(
        Pos2::new(plus_rect.left() - 30.0, plus_rect.top()),
        Pos2::new(plus_rect.left() - 4.0, plus_rect.bottom()),
    );
    let filter_active = !query.is_empty();
    if filter_active {
        super::icons::filter(&painter, filter_rect, theme.accent);
    } else {
        super::icons::filter(&painter, filter_rect, theme.faint);
    }
    if ui
        .interact(filter_rect, Id::unique("sidebar-filter"), Sense::click())
        .clicked()
    {
        ui.ctx().memory_mut(|m| m.request_focus(Id::unique("sidebar-search")));
    }

    // Tab cards.
    let list_top = rect.top() + head_h + 4.0;
    let q = query.to_lowercase();
    let mut idx: usize = 0;
    let mut y = list_top;
    for (i, session) in sessions.iter().enumerate() {
        let title = session.title();
        if !q.is_empty() {
            let hay = format!("{} {} {}", title, session.cwd, branch_label(session).unwrap_or_default()).to_lowercase();
            if !hay.contains(&q) {
                continue;
            }
        }
        let card = Rect::from_min_max(
            Pos2::new(rect.left() + PAD, y),
            Pos2::new(rect.right() - PAD, y + CARD_H),
        );
        if card.bottom() > rect.bottom() {
            break;
        }
        let is_active = i == active;
        let hovered = ui
            .interact(card, Id::unique(("tab", i)), Sense::click())
            .hovered();
        let fill = if is_active {
            theme.card_hover
        } else if hovered {
            theme.card
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.add(Shape::rect_filled(card, CornerRadius::same(8), fill));
        }
        painter.add(Shape::rect_stroke(
            card,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if is_active { theme.border_strong } else { theme.border },
            ),
    egui::StrokeKind::Middle,
));
        hits.cards.push((i, card));

        // Icon tile.
        let tile = Rect::from_min_size(
            Pos2::new(card.left() + 10.0, card.top() + 10.0),
            Vec2::splat(26.0),
        );
        painter.add(Shape::rect_filled(
            tile,
            CornerRadius::same(6),
            theme.chip_bg,
        ));
        super::icons::terminal(&painter, tile, if is_active { theme.accent } else { theme.dim });

        // Title + shortcut hint.
        let title_x = tile.right() + 10.0;
        let hint = if i < 9 { format!("⌘{}", i + 1) } else { String::new() };
        let hint_w = hint.chars().count() as f32 * 8.0;
        let max_title_w = card.right() - 10.0 - title_x - hint_w - 6.0;
        let title = ellipsize(&title, (max_title_w / 7.6) as usize);
        painter.text(
            Pos2::new(title_x, card.top() + 16.0),
            Align2::LEFT_CENTER,
            &title,
            FontId::proportional(font_size * 0.95),
            theme.fg,
        );
        if !hint.is_empty() {
            painter.text(
                Pos2::new(card.right() - 10.0, card.top() + 16.0),
                Align2::RIGHT_CENTER,
                &hint,
                FontId::monospace(font_size * 0.78),
                theme.faint,
            );
        }
        // cwd line
        let cwd = ellipsize(&super::blocks::shorten_home(&session.cwd), 40);
        painter.text(
            Pos2::new(title_x, card.top() + 33.0),
            Align2::LEFT_CENTER,
            &cwd,
            FontId::monospace(font_size * 0.74),
            theme.faint,
        );
        // git line
        let branch = branch_label(session);
        if let Some(name) = branch {
            let icon_r = Rect::from_center_size(
                Pos2::new(title_x + 6.0, card.top() + 49.0),
                Vec2::splat(11.0),
            );
            super::icons::branch(&painter, icon_r, theme.dim);
            painter.text(
                Pos2::new(title_x + 14.0, card.top() + 49.0),
                Align2::LEFT_CENTER,
                &ellipsize(&name, 34),
                FontId::monospace(font_size * 0.74),
                theme.dim,
            );
        }
        y += CARD_H + CARD_GAP;
        idx += 1;
    }
    let _ = idx;

    hits
}

fn branch_label(session: &Session) -> Option<String> {
    session
        .last_git
        .as_ref()
        .map(|g| format!("{}{}", g.branch, if g.dirty { " *" } else { "" }))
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

use egui::Color32;
