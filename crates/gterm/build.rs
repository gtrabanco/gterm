//! Build metadata stamping: embed the git commit + build time so a running
//! binary can report exactly which source it was built from. A stale debug
//! binary silently reintroducing a fixed freeze is how this was diagnosed
//! the hard way (see pointer_over_menu RwLock deadlock).
use std::process::Command;

fn main() {
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    let suffix = if dirty { "-dirty" } else { "" };

    let time = time_format();

    println!("cargo:rustc-env=GTERM_BUILD_COMMIT={commit}{suffix}");
    println!("cargo:rustc-env=GTERM_BUILD_TIME={time}");
}

/// Local time in the sandbox-agnostic way: `date` only, no external crates.
fn time_format() -> String {
    Command::new("date")
        .args(["-u", "+%Y-%m-%d %H:%M:%S UTC"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}
