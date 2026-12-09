//! Left sidebar: tab search + vertical tab cards (icon, title, shortcut,
//! cwd, git branch). ~330px, collapsible. Reads plain card data instead of
//! borrowing sessions (alias-free drawing).

use egui::{Align2, CornerRadius, Color32, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::theme::Theme;

pub const SIDEBAR_W: f32 = 330.0;
const CARD_H: f32 = 62.0;
const CARD_GAP: f32 = 6.0;
const PAD: f32 = 10.0;

/// Plain data for one tab card.
pub struct TabCard {
    pub index: usize,
    pub title: String,
    pub cwd: String,
    pub branch: Option<(String, bool)>,
}

pub struct SidebarHits {
    pub plus: Option<Rect>,
    pub cards: Vec<(usize, Rect)>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar_cards(
    ui: &mut egui::Ui,
    cards: &[TabCard],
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
    if !query.is_empty() {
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
    let mut y = list_top;
    for card in cards {
        if !q.is_empty() {
            let hay = format!(
                "{} {} {}",
                card.title,
                card.cwd,
                card.branch
                    .as_ref()
                    .map(|(b, _)| b.clone())
                    .unwrap_or_default()
            )
            .to_lowercase();
            if !hay.contains(&q) {
                continue;
            }
        }
        let r = Rect::from_min_max(
            Pos2::new(rect.left() + PAD, y),
            Pos2::new(rect.right() - PAD, y + CARD_H),
        );
        if r.bottom() > rect.bottom() {
            break;
        }
        let is_active = card.index == active;
        let hovered = ui
            .interact(r, Id::unique(("tab", card.index)), Sense::click())
            .hovered();
        let fill = if is_active {
            theme.card_hover
        } else if hovered {
            theme.card
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.add(Shape::rect_filled(r, CornerRadius::same(8), fill));
        }
        painter.add(Shape::rect_stroke(
            r,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if is_active { theme.border_strong } else { theme.border },
            ),
            egui::StrokeKind::Middle,
        ));
        hits.cards.push((card.index, r));

        // Icon tile.
        let tile = Rect::from_min_size(
            Pos2::new(r.left() + 10.0, r.top() + 10.0),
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
        let hint = if card.index < 9 {
            format!("⌘{}", card.index + 1)
        } else {
            String::new()
        };
        let hint_w = hint.chars().count() as f32 * 8.0;
        let max_title_w = r.right() - 10.0 - title_x - hint_w - 6.0;
        let title = ellipsize(&card.title, (max_title_w / 7.6) as usize);
        painter.text(
            Pos2::new(title_x, r.top() + 16.0),
            Align2::LEFT_CENTER,
            &title,
            FontId::proportional(font_size * 0.95),
            theme.fg,
        );
        if !hint.is_empty() {
            painter.text(
                Pos2::new(r.right() - 10.0, r.top() + 16.0),
                Align2::RIGHT_CENTER,
                &hint,
                FontId::monospace(font_size * 0.78),
                theme.faint,
            );
        }
        // cwd line
        let cwd = ellipsize(&shorten_home(&card.cwd), 40);
        painter.text(
            Pos2::new(title_x, r.top() + 33.0),
            Align2::LEFT_CENTER,
            &cwd,
            FontId::monospace(font_size * 0.74),
            theme.faint,
        );
        // git line
        if let Some((branch, dirty)) = &card.branch {
            let label = format!("{branch}{}", if *dirty { " *" } else { "" });
            let icon_r = Rect::from_center_size(
                Pos2::new(title_x + 6.0, r.top() + 49.0),
                Vec2::splat(11.0),
            );
            super::icons::branch(&painter, icon_r, theme.dim);
            painter.text(
                Pos2::new(title_x + 14.0, r.top() + 49.0),
                Align2::LEFT_CENTER,
                &ellipsize(&label, 34),
                FontId::monospace(font_size * 0.74),
                theme.dim,
            );
        }
        y += CARD_H + CARD_GAP;
    }

    hits
}

pub fn shorten_home(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() {
        if let Some(rest) = path.strip_prefix(&home) {
            return format!("~{rest}");
        }
    }
    path.to_string()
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
