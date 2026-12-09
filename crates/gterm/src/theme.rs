//! Dark theme: palette, font loading and widget styling.

use egui::{
    epaint::Shadow, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
};

/// Warp-style dark palette. Cool grays with a single blue accent; ANSI-16
/// follows One Dark so most CLI themes read well on the card background.
#[derive(Debug, Clone)]
pub struct Theme {
    // surfaces
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub card_selected: Color32,
    pub input_bg: Color32,
    pub popup_bg: Color32,
    pub chip_bg: Color32,
    // strokes
    pub border: Color32,
    pub border_strong: Color32,
    pub divider: Color32,
    // text
    pub fg: Color32,
    pub dim: Color32,
    pub faint: Color32,
    // accents
    pub accent: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub err: Color32,
    pub warn: Color32,
    pub cursor: Color32,
    pub selection: Color32,
    pub ansi: [Color32; 16],
}

impl Default for Theme {
    fn default() -> Self {
        let ansi = [
            Color32::from_rgb(0x28, 0x2c, 0x34), // 0 black
            Color32::from_rgb(0xe0, 0x6c, 0x75), // 1 red
            Color32::from_rgb(0x98, 0xc3, 0x79), // 2 green
            Color32::from_rgb(0xe5, 0xc0, 0x7b), // 3 yellow
            Color32::from_rgb(0x61, 0xaf, 0xef), // 4 blue
            Color32::from_rgb(0xc6, 0x78, 0xdd), // 5 magenta
            Color32::from_rgb(0x56, 0xb6, 0xc2), // 6 cyan
            Color32::from_rgb(0xdc, 0xdc, 0xdc), // 7 white
            Color32::from_rgb(0x5c, 0x63, 0x6e), // 8 bright black
            Color32::from_rgb(0xe0, 0x6c, 0x75), // 9 bright red
            Color32::from_rgb(0x98, 0xc3, 0x79), // 10 bright green
            Color32::from_rgb(0xe5, 0xc0, 0x7b), // 11 bright yellow
            Color32::from_rgb(0x61, 0xaf, 0xef), // 12 bright blue
            Color32::from_rgb(0xc6, 0x78, 0xdd), // 13 bright magenta
            Color32::from_rgb(0x56, 0xb6, 0xc2), // 14 bright cyan
            Color32::from_rgb(0xff, 0xff, 0xff), // 15 bright white
        ];
        Self {
            bg: Color32::from_rgb(0x0f, 0x11, 0x16),
            panel: Color32::from_rgb(0x12, 0x15, 0x1a),
            card: Color32::from_rgb(0x17, 0x1b, 0x21),
            card_hover: Color32::from_rgb(0x1c, 0x21, 0x2a),
            card_selected: Color32::from_rgb(0x23, 0x2f, 0x40),
            input_bg: Color32::from_rgb(0x18, 0x1c, 0x23),
            popup_bg: Color32::from_rgb(0x1b, 0x20, 0x27),
            chip_bg: Color32::from_rgb(0x1c, 0x20, 0x27),
            border: Color32::from_rgb(0x23, 0x28, 0x30),
            border_strong: Color32::from_rgb(0x2e, 0x35, 0x40),
            divider: Color32::from_rgb(0x1f, 0x24, 0x2c),
            fg: Color32::from_rgb(0xc8, 0xd0, 0xdc),
            dim: Color32::from_rgb(0x8a, 0x93, 0xa2),
            faint: Color32::from_rgb(0x5a, 0x62, 0x6e),
            accent: Color32::from_rgb(0x5e, 0x8b, 0xff),
            accent_soft: Color32::from_rgba_premultiplied(0x5e, 0x8b, 0xff, 0x26),
            ok: Color32::from_rgb(0x98, 0xc3, 0x79),
            err: Color32::from_rgb(0xe0, 0x6c, 0x75),
            warn: Color32::from_rgb(0xe5, 0xc0, 0x7b),
            cursor: Color32::from_rgb(0xe8, 0xed, 0xf4),
            selection: Color32::from_rgba_premultiplied(0x5e, 0x8b, 0xff, 0x38),
            ansi,
        }
    }
}

impl Theme {
    /// Resolve a core Color to screen color.
    pub fn resolve(&self, c: gterm_core::Color) -> Color32 {
        use gterm_core::Color as C;
        match c {
            C::Default => self.fg,
            C::Indexed(i) => {
                if (i as usize) < self.ansi.len() {
                    self.ansi[i as usize]
                } else {
                    // 256-color cube + grayscale per xterm spec.
                    let i = i as usize - 16;
                    if i < 232 {
                        let (r, g, b) = (i / 36, (i % 36) / 6, i % 6);
                        let lum = |v: usize| if v == 0 { 0 } else { 55 + v * 40 };
                        Color32::from_rgb(lum(r) as u8, lum(g) as u8, lum(b) as u8)
                    } else {
                        let v = 8 + (i - 232) * 10;
                        Color32::from_rgb(v as u8, v as u8, v as u8)
                    }
                }
            }
            C::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        }
    }

    /// Popup shadow used by menus and dialogs.
    pub fn popup_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 2,
            color: Color32::from_black_alpha(120),
        }
    }}

/// Files that carry the UI glyph fallbacks (shortcut symbols ⌘⇧⌥, arrows).
/// macOS system fonts first; DejaVu on Linux as the CI/dev fallback.
const UI_FALLBACK_CANDIDATES: [&str; 8] = [
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
];

/// Candidate paths for the monospace font, macOS first.
const FONT_CANDIDATES: [&str; 9] = [
    "/Library/Fonts/SF-Mono-Regular.otf",
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Menlo.ttf",
    "/System/Library/Fonts/Monaco.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
];

/// Registers the monospace font as the primary font in both families (grid
/// glyphs and UI chrome share metrics) plus symbol fallbacks for the UI.
pub fn install_fonts(ctx: &egui::Context, preferred: &str) {
    let mut defs = FontDefinitions::default();
    let candidates: Vec<String> = std::iter::once(format!("fonts/{preferred}"))
        .chain(FONT_CANDIDATES.iter().map(|s| s.to_string()))
        .collect();
    for candidate in &candidates {
        if let Ok(bytes) = std::fs::read(candidate) {
            defs.font_data
                .insert("gterm-mono".to_string(), FontData::from_owned(bytes).into());
            for family in [FontFamily::Monospace, FontFamily::Proportional] {
                defs.families
                    .entry(family)
                    .or_default()
                    .insert(0, "gterm-mono".to_string());
            }
            break;
        }
    }
    // Symbol fallback appended after the default proportional fonts so
    // ⌘/⇧/⌥ and friends never render as tofu when present on the system.
    for candidate in UI_FALLBACK_CANDIDATES {
        if let Ok(bytes) = std::fs::read(candidate) {
            defs.font_data
                .insert("gterm-sym".to_string(), FontData::from_owned(bytes).into());
            defs.families
                .entry(FontFamily::Proportional)
                .or_default()
                .push("gterm-sym".to_string());
            break;
        }
    }
    ctx.set_fonts(defs);
}

/// Metrics for grid layout, measured once per font-size change.
#[derive(Debug, Clone, Copy)]
pub struct GlyphMetrics {
    pub width: f32,
    pub height: f32,
}

pub fn measure(ctx: &egui::Context, font_size: f32) -> GlyphMetrics {
    let id = FontId::monospace(font_size);
    let (w, h) = ctx.fonts_mut(|f| {
        let galley = f.layout_job({
            let mut job = egui::text::LayoutJob::default();
            job.append(
                "M",
                0.0,
                egui::text::TextFormat::simple(id.clone(), Color32::WHITE),
            );
            job
        });
        (galley.rect.width(), galley.rect.height())
    });
    GlyphMetrics {
        width: w.max(1.0),
        height: h.max(1.0),
    }
}

/// Widget-level styling: buttons, menus, scrollbars stay out of the way.
pub fn install_style(ctx: &egui::Context, theme: &Theme) {
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(theme.fg);
        v.panel_fill = theme.panel;
        v.window_fill = theme.popup_bg;
        v.extreme_bg_color = theme.chip_bg;
        v.widgets.noninteractive.bg_fill = theme.card;
        v.widgets.noninteractive.fg_stroke.color = theme.fg;
        v.widgets.inactive.bg_fill = theme.chip_bg;
        v.widgets.inactive.fg_stroke.color = theme.fg;
        v.widgets.hovered.bg_fill = theme.card_hover;
        v.widgets.hovered.fg_stroke.color = theme.fg;
        v.widgets.active.bg_fill = theme.card_selected;
        v.selection.bg_fill = theme.accent_soft;
        v.selection.stroke.color = theme.accent;
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_corner_radius = CornerRadius::same(12);
        v.window_shadow = theme.popup_shadow();
        v.popup_shadow = theme.popup_shadow();
        v.text_cursor.stroke.color = theme.fg;
        style.spacing.menu_margin = Margin::symmetric(4, 6);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}
