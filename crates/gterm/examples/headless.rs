use gterm_app::session::Session;
use gterm_core::{Config, Layout, LayoutMetrics};

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let mut config = Config::default();
    // Optional shell override: headless [seconds] [shell]
    if let Some(shell) = std::env::args().nth(2) {
        config.shell = shell;
    } else if let Ok(shell) = std::env::var("GTERM_SHELL") {
        config.shell = shell;
    }
    let user_at_host = format!(
        "{}@{}",
        std::env::var("USER").unwrap_or_else(|_| "user".into()),
        std::env::var("HOST").unwrap_or_else(|_| "localhost".into())
    );
    let mut session =
        Session::new_local(&config, 1, 120, 36, &user_at_host).expect("spawn shell");
    println!(
        "driving {user_at_host} for {secs}s (shell: {}, blank_prompt: {})",
        config.shell, config.blank_prompt
    );

    // The metrics the GUI uses at font size 13 with SF Mono-ish metrics.
    let lm = LayoutMetrics {
        line_h: 17.0,
        card_gap: 10.0,
        card_head: 22.0,
        card_pad_v: 7.0,
        card_pad_h: 12.0,
    };

    let pid = std::process::id();
    let start = std::time::Instant::now();
    let deadline = start + std::time::Duration::from_secs(secs);
    let mut frames = 0usize;
    let mut worst = std::time::Duration::ZERO;
    let mut last_report = start;
    let mut flooded = std::env::var_os("GTERM_HEADLESS_FLOOD").is_none();

    while std::time::Instant::now() < deadline {
        if session.dead {
            println!("session ended early (shell exited)");
            break;
        }
        // GTERM_HEADLESS_FLOOD=1: after 1s, push 8MB through the shell.
        if !flooded && start.elapsed() >= std::time::Duration::from_secs(1) {
            flooded = true;
            println!("flood: head -c 8M ...");
            let _ = session.write_pty(b"head -c 8388608 /dev/zero | tr '\\0' 'x'; echo FLOOD_DONE\r");
        }
        let t0 = std::time::Instant::now();
        for cmd in session.drain() {
            let _ = cmd;
        }
        worst = worst.max(t0.elapsed());

        // Same layout work the renderer does per frame.
        let spans: Vec<(u64, u64, u64)> = session
            .tracker
            .blocks()
            .iter()
            .map(|b| (b.id, b.start_abs, b.end_abs))
            .collect();
        let _layout = Layout::build(&spans, session.term.grid().first_abs(), lm);

        frames += 1;
        if last_report.elapsed() >= std::time::Duration::from_secs(1) {
            last_report = std::time::Instant::now();
            let rss = rss_kb(pid);
            println!(
                "[{:>4.1}s] frames={:<5} drain_max={:<9.1?} queue={:<5}KB blocks={:<3} rss={}KB alt={}",
                start.elapsed().as_secs_f32(),
                frames,
                worst,
                session.pipe_queued() / 1024,
                session.tracker.blocks().len(),
                rss,
                session.alt_screen
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }

    println!(
        "done: {} frames, worst drain {:?}, final queue {}KB",
        frames,
        worst,
        session.pipe_queued() / 1024
    );
}

fn rss_kb(pid: u32) -> String {
    std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .unwrap_or_else(|| "n/a".to_string())
}
