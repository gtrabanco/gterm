//! Top bar: custom window controls (macOS traffic lights), sidebar and
//! tools buttons, centered global search, right-side utility icons.

use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::theme::Theme;

pub const TOPBAR_H: f32 = 46.0;

pub struct TopBarHits {
    pub traffic_close: Option<Rect>,
    pub traffic_min: Option<Rect>,
    pub traffic_max: Option<Rect>,
    pub sidebar_toggle: Option<Rect>,
    pub tools: Option<Rect>,
    pub download: Option<Rect>,
    pub inbox: Option<Rect>,
    pub avatar: Option<Rect>,
    /// The whole bar minus controls: drag it to move the window.
    pub drag_region: Option<Rect>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_topbar(
    ui: &mut egui::Ui,
    theme: &Theme,
    font_size: f32,
    sidebar_open: bool,
    file_viewer_open: bool,
    user_initials: &str,
    find_query: &mut String,
    find_focused: &mut bool,
    has_notifications: bool,
) -> TopBarHits {
    let mut hits = TopBarHits {
        traffic_close: None,
        traffic_min: None,
        traffic_max: None,
        sidebar_toggle: None,
        tools: None,
        download: None,
        inbox: None,
        avatar: None,
        drag_region: None,
    };
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let cy = rect.center().y;

    // macOS traffic lights.
    let lights = [
        (Color32::from_rgb(0xff, 0x5f, 0x57), 22.0),
        (Color32::from_rgb(0xfe, 0xbc, 0x2e), 44.0),
        (Color32::from_rgb(0x28, 0xc8, 0x40), 66.0),
    ];
    for (color, x) in lights {
        let c = Pos2::new(rect.left() + x, cy);
        painter.add(Shape::circle_filled(c, 6.0, color));
    }
    hits.traffic_close = Some(hit_btn(ui, Pos2::new(rect.left() + 22.0, cy), "traffic-close"));
    hits.traffic_min = Some(hit_btn(ui, Pos2::new(rect.left() + 44.0, cy), "traffic-min"));
    hits.traffic_max = Some(hit_btn(ui, Pos2::new(rect.left() + 66.0, cy), "traffic-max"));

    // Sidebar toggle + tools.
    let toggle_c = Pos2::new(rect.left() + 96.0, cy);
    let toggle_r = icon_btn(ui, toggle_c, "sidebar-toggle", sidebar_open, theme);
    super::icons::sidebar_toggle(&painter, toggle_r, theme.fg);
    hits.sidebar_toggle = Some(toggle_r);

    let tools_c = Pos2::new(rect.left() + 124.0, cy);
    let tools_r = icon_btn(ui, tools_c, "tools", false, theme);
    super::icons::tools(&painter, tools_r, theme.fg);
    hits.tools = Some(tools_r);

    // Centered search field.
    let search_w = (rect.width() * 0.38).min(560.0).max(240.0);
    let search_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, cy),
        Vec2::new(search_w, 28.0),
    );
    let focused = ui.ctx().memory(|m| m.has_focus(Id::unique("topbar-search")));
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
    super::icons::search(
        &painter,
        Rect::from_center_size(Pos2::new(search_rect.left() + 12.0, cy), Vec2::splat(13.0)),
        theme.faint,
    );
    let resp = ui.put(
        search_rect,
        egui::TextEdit::singleline(find_query)
            .id_salt("topbar-search")
            .frame(egui::Frame::NONE)
            .desired_width(search_w - 30.0)
            .font(egui::TextStyle::Body)
            .text_color(theme.fg)
            .hint_text("Search sessions, agents, files..."),
    );
    *find_focused = focused || resp.has_focus();

    // Right side: download (files), inbox, avatar.
    let rx = rect.right() - 20.0;
    let avatar_c = Pos2::new(rx - 12.0, cy);
    let avatar_r = Rect::from_center_size(avatar_c, Vec2::splat(24.0));
    painter.add(Shape::circle_filled(avatar_c, 12.0, theme.chip_bg));
    painter.add(Shape::circle_stroke(
        avatar_c,
        12.0,
        Stroke::new(1.0, theme.border_strong),
    ));
    painter.text(
        avatar_c,
        Align2::CENTER_CENTER,
        user_initials,
        FontId::proportional(font_size * 0.85),
        theme.fg,
    );
    hits.avatar = Some(avatar_r);

    let inbox_c = Pos2::new(avatar_r.left() - 22.0, cy);
    let inbox_r = Rect::from_center_size(inbox_c, Vec2::splat(26.0));
    super::icons::inbox(&painter, Rect::from_center_size(inbox_c, Vec2::splat(15.0)), theme.dim);
    if has_notifications {
        painter.add(Shape::circle_filled(
            Pos2::new(inbox_r.right() - 3.0, inbox_r.top() + 3.0),
            3.5,
            theme.accent,
        ));
    }
    hits.inbox = Some(inbox_r);

    let dl_c = Pos2::new(inbox_r.left() - 22.0, cy);
    let dl_r = Rect::from_center_size(dl_c, Vec2::splat(26.0));
    super::icons::download(
        &painter,
        Rect::from_center_size(dl_c, Vec2::splat(15.0)),
        if file_viewer_open { theme.accent } else { theme.dim },
    );
    hits.download = Some(dl_r);

    hits.drag_region = Some(rect);
    hits
}

/// Invisible click target over a drawn control.
fn hit_btn(ui: &egui::Ui, center: Pos2, name: &str) -> Rect {
    let r = Rect::from_center_size(center, Vec2::splat(20.0));
    ui.interact(r, Id::unique(name), Sense::click());
    r
}

fn icon_btn(ui: &egui::Ui, center: Pos2, name: &str, active: bool, theme: &Theme) -> Rect {
    let r = Rect::from_center_size(center, Vec2::splat(28.0));
    let resp = ui.interact(r, Id::unique(name), Sense::click());
    if active || resp.hovered() {
        ui.painter().add(Shape::rect_filled(
            r,
            CornerRadius::same(6),
            theme.accent_soft,
        ));
    }
    r
}
