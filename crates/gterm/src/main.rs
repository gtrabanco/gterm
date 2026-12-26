use gterm_core::Config;

mod app;
mod connection_state;
mod session;
mod theme;

fn config_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|d| d.join("gterm").join("config.toml"))
}

fn load_config() -> Config {
    match config_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(text) => Config::parse(&text).unwrap_or_default(),
        None => Config::default(),
    }
}

fn main() {
    let config = load_config();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 620.0])
            .with_min_inner_size([320.0, 200.0])
            .with_title("gterm")
            .with_active(true),
        // Never consult the system font fallback. Its enumeration thread
        // (CTFontCollection + recursive Library/Fonts scan) can stall inside
        // CoreText/fontd on macOS 27, and the first egui paint that asks for
        // a glyph outside our bundled fonts then blocks the MAIN thread on
        // that promise's condvar forever: the whole window freezes at
        // startup (main thread parked in __psynch_cvwait, ~0 CPU). gterm
        // installs its own fonts in theme.rs, so terminal text renders
        // without it; missing exotic glyphs degrade to tofu instead of
        // hanging the app.
        system_font_fallback: false,
        ..Default::default()
    };
    eframe::run_native(
        "gterm",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx, &config.font_family);
            Ok(Box::new(app::GtermApp::new(cc, config)))
        }),
    )
    .expect("eframe");
}
