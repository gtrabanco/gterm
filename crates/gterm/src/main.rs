use gterm_core::Config;

mod app;
mod session;
mod theme;
mod ui;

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
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([560.0, 380.0])
            .with_title("gterm")
            // Custom Warp-style chrome: the top bar owns traffic lights,
            // dragging and maximize; native decorations would double it.
            .with_decorations(false)
            .with_resizable(true)
            .with_active(true),
        ..Default::default()
    };
    eframe::run_native(
        "gterm",
        options,
        Box::new(move |cc| Ok(Box::new(app::GtermApp::new(cc, config)))),
    )
    .expect("eframe");
}
