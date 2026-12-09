//! Dark theme palette and monospace font loading. macOS-first: SF Mono if
//! installed, Menlo always present as fallback.

use egui::{Color32, FontDefinitions, FontData, FontFamily, FontId};

#[derive(Debug, Clone)]
pub struct Theme {
    pub bg: Color32,
    pub fg: Color32,
    pub cursor: Color32,
    pub selection: Color32,
    pub block_border: Color32,
    pub block_border_hover: Color32,
    pub block_header_bg: Color32,
    pub block_header_fg: Color32,
    pub block_hover_bg: Color32,
    pub ok: Color32,
    pub err: Color32,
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
            bg: Color32::from_rgb(0x0e, 0x0e, 0x12),
            fg: Color32::from_rgb(0xdc, 0xdc, 0xdc),
            cursor: Color32::from_rgb(0xf2, 0xf2, 0xf2),
            selection: Color32::from_rgba_premultiplied(0x61, 0xaf, 0xef, 0x50),
            block_border: Color32::from_rgba_premultiplied(0x44, 0x44, 0x55, 0x60),
            block_border_hover: Color32::from_rgba_premultiplied(0x61, 0xaf, 0xef, 0x90),
            block_header_bg: Color32::from_rgba_premultiplied(0x1c, 0x1c, 0x26, 0xf0),
            block_header_fg: Color32::from_rgb(0xa8, 0xa8, 0xba),
            block_hover_bg: Color32::from_rgba_premultiplied(0x61, 0xaf, 0xef, 0x0c),
            ok: Color32::from_rgb(0x98, 0xc3, 0x79),
            err: Color32::from_rgb(0xe0, 0x6c, 0x75),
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
}

/// Candidate paths for the default monospace font, macOS first.
const FONT_CANDIDATES: [&str; 6] = [
    "/Library/Fonts/SF-Mono-Regular.otf",
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Menlo.ttf",
    "/System/Library/Fonts/Monaco.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
];

/// Registers the best available monospace font as the primary font in both
/// families, so grid glyphs and UI chrome share metrics.
pub fn install_fonts(ctx: &egui::Context, preferred: &str) {
    let mut defs = FontDefinitions::default();
    let mut loaded = false;
    // Preferred family by name first (installed fonts), then file candidates.
    let mut candidates: Vec<String> = vec![preferred.to_string()];
    candidates.extend(FONT_CANDIDATES.iter().map(|s| s.to_string()));

    for candidate in candidates {
        if loaded {
            break;
        }
        if candidate.starts_with('/') {
            if let Ok(bytes) = std::fs::read(&candidate) {
                defs.font_data.insert(
                    "gterm-mono".to_string(),
                    FontData::from_owned(bytes).into(),
                );
                for family in [FontFamily::Monospace, FontFamily::Proportional] {
                    defs.families.entry(family).or_default().insert(0, "gterm-mono".to_string());
                }
                loaded = true;
            }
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
        let width = galley.rect.width();
        let height = galley.rect.height();
        (width, height)
    });
    GlyphMetrics {
        width: w.max(1.0),
        height: h.max(1.0),
    }
}
