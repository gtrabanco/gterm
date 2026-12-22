//! PTY session management plus the ZDOTDIR shim that injects the gterm
//! shell integration without touching the user's dotfiles.

use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

pub const ZSH_INTEGRATION: &str = include_str!("../shell/zsh/integration.zsh");

/// Files for the ZDOTDIR shim. `orig_zdotdir` is the user's real ZDOTDIR
/// (or $HOME when unset); the shim sources it and then layers the gterm
/// integration on top.
pub fn shim_files(orig_zdotdir: &str) -> Vec<(String, String)> {
    let integration = ZSH_INTEGRATION;
    vec![
        (
            ".zshenv".to_string(),
            format!(
                "# gterm zsh shim - sourced before the user's own files.\n\
                 export GTERM_ORIG_ZDOTDIR=\"{orig}\"\n\
                 if [[ -f \"$GTERM_ORIG_ZDOTDIR/.zshenv\" ]]; then\n\
                 \x20 source \"$GTERM_ORIG_ZDOTDIR/.zshenv\"\n\
                 fi\n",
                orig = orig_zdotdir
            ),
        ),
        (
            ".zshrc".to_string(),
            "# gterm zsh shim - sources the user's rc, then the integration.\n\
                 ZDOTDIR=\"$GTERM_ORIG_ZDOTDIR\"\n\
                 if [[ -f \"$ZDOTDIR/.zshrc\" ]]; then\n\
                 \x20 source \"$ZDOTDIR/.zshrc\"\n\
                 elif [[ -f \"$HOME/.zshrc\" ]]; then\n\
                 \x20 source \"$HOME/.zshrc\"\n\
                 fi\n\
                 source \"$GTERM_INTEGRATION_DIR/integration.zsh\"\n"
                .to_string(),
        ),
        ("integration.zsh".to_string(), integration.to_string()),
    ]
}

/// Materialize the shim under `dir` (created if missing). Returns the dir.
pub fn write_shim(dir: &PathBuf, orig_zdotdir: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for (name, content) in shim_files(orig_zdotdir) {
        std::fs::write(dir.join(name), content)?;
    }
    Ok(dir.clone())
}

/// A running local shell session. Owns the PTY master; the reader thread
/// streams output chunks over `out_tx` and a dedicated writer thread drains
/// `in_tx` into the PTY (invariant #4: no I/O, not even writes, can ever
/// block the UI thread — a `write_all` against a full tty input buffer
/// froze the window on the first keystroke when a stuck shell stopped
/// reading). Writes from the app are cheap channel sends, never blocking:
/// an unbounded std channel buffers keystrokes even while the writer is
/// stalled.
pub struct PtySession {
    pty: Box<dyn MasterPty + Send>,
    /// Handle to the writer thread; dropped on `Drop` to end that loop.
    in_tx: std::sync::mpsc::Sender<Vec<u8>>,
    child: Box<dyn Child + Send + Sync>,
}

impl PtySession {
    pub fn spawn(
        shell: &str,
        cols: u16,
        rows: u16,
        _scrollback: usize,
        out_tx: Sender<Vec<u8>>,
    ) -> Result<Self, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())?;

        // ZDOTDIR shim under the user's cache dir.
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        let orig_zdotdir = std::env::var("ZDOTDIR").unwrap_or_else(|_| home.clone());
        let shim_dir = dirs::cache_dir()
            .map(|d| d.join("gterm").join("zsh-shim"))
            .unwrap_or_else(|| std::env::temp_dir().join("gterm-zsh-shim"));
        write_shim(&shim_dir, &orig_zdotdir).map_err(|e| e.to_string())?;

        let mut cmd = CommandBuilder::new(shell);
        cmd.args(["-l", "-i"]);
        cmd.env("ZDOTDIR", shim_dir.to_string_lossy().to_string());
        cmd.env("GTERM_ORIG_ZDOTDIR", &orig_zdotdir);
        cmd.env(
            "GTERM_INTEGRATION_DIR",
            shim_dir.to_string_lossy().to_string(),
        );
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("LANG", "en_US.UTF-8");

        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        // Writer thread: the only place that touches the PTY input side.
        let (in_tx, in_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            for chunk in in_rx {
                if writer.write_all(&chunk).is_err() {
                    break;
                }
            }
        });

        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if out_tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            pty: pair.master,
            in_tx,
            child,
        })
    }

    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        self.in_tx
            .send(data.to_vec())
            .map_err(|_| "pty writer gone".to_string())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        self.pty
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())
    }

    pub fn wait(&mut self) -> Option<portable_pty::ExitStatus> {
        self.child.wait().ok()
    }

    /// Terminate the shell process.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shim_files_reference_user_rc_and_integration() {
        let files = shim_files("/Users/x");
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, [".zshenv", ".zshrc", "integration.zsh"]);
        let zshrc = &files[1].1;
        assert!(zshrc.contains("source \"$ZDOTDIR/.zshrc\""));
        assert!(zshrc.contains("integration.zsh"));
        let zshenv = &files[0].1;
        assert!(zshenv.contains("source \"$GTERM_ORIG_ZDOTDIR/.zshenv\""));
        let integration = &files[2].1;
        assert!(integration.contains("133;A"));
        assert!(integration.contains("133;D"));
        assert!(integration.contains("precmd __gterm_command_done"));
    }

    #[test]
    fn write_shim_materializes_files() {
        let dir = std::env::temp_dir().join(format!("gterm-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = write_shim(&dir, "/home/tester").unwrap();
        assert!(path.join(".zshenv").exists());
        assert!(path.join("integration.zsh").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Real PTY smoke test: spawn the login shell and expect echo output.
    /// Ignored by default (needs a real shell on PATH).
    #[test]
    #[ignore = "requires a shell on PATH"]
    fn spawns_shell_and_reads_output() {
        let (tx, rx) = std::sync::mpsc::channel();
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let mut session = PtySession::spawn(&shell, 80, 24, 1000, tx).expect("spawn shell");
        // Write a command and give the shell time to echo it.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let _ = session.write(b"echo GTERM_OK\r");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut got = String::new();
        while std::time::Instant::now() < deadline {
            if let Ok(bytes) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
                got.push_str(&String::from_utf8_lossy(&bytes));
                if got.contains("GTERM_OK") {
                    break;
                }
            }
        }
        assert!(got.contains("GTERM_OK"), "shell output: {got:?}");
        session.kill();
    }
}
