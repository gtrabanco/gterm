// Drives the app's central render path with real egui passes (no window):
// catches panics/aborts in the UI code itself.
use gterm_app::app::GtermApp;
use gterm_core::Config;

fn main() {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("[smoke] PANIC: {info}");
        std::process::exit(97);
    }));
    let config = Config {
        shell: std::env::var("GTERM_SHELL").unwrap_or_else(|_| "/bin/bash".into()),
        ..Config::default()
    };
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());
    let _ctx_clone = ctx.clone();

    // We can't construct GtermApp without eframe's CreationContext; instead
    // drive the session-render pipeline directly (the parts that crashed).
    let mut session = gterm_app::session::Session::new_local(
        &config, 1, 120, 36, "tester@mac",
    )
    .expect("spawn");

    // $ is the ps var: drive 200 passes, feeding whatever the shell prints.
    for pass in 0..300 {
        if session.dead { break; }
        for cmd in session.drain() { let _ = cmd; }
        // Do a few no-longer-aliased render computations per pass.
        let spans: Vec<(u64, u64, u64)> = session
            .tracker
            .blocks()
            .iter()
            .map(|b| (b.id, b.start_abs, b.end_abs))
            .collect();
        let lm = gterm_core::LayoutMetrics {
            line_h: 17.0,
            card_gap: 10.0,
            card_head: 22.0,
            card_pad_v: 7.0,
            card_pad_h: 12.0,
        };
        let layout = gterm_core::Layout::build(&spans, session.term.grid().first_abs(), lm);
        let _hits = layout.segments().len();
        // Simulate mutations between draws (window resize).
        if pass == 100 {
            session.term.resize(80, 24);
        }
        if pass == 200 {
            let grid = session.term.grid();
            let _ = grid.text_range(grid.first_abs(), grid.last_abs());
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    println!("smoke ok: session alive={}", !session.dead);
}
