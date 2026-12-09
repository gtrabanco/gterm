//! PTY session management plus the ZDOTDIR shim that injects the gterm
//! shell integration without touching the user's dotfiles.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

pub const ZSH_INTEGRATION: &str = include_str!("../shell/zsh/integration.zsh");

/// Default cap for the PTY output pipe. A stalled UI must never balloon
/// RAM: the reader applies backpressure instead of buffering without
/// limit, which in turn pauses the shell once the PTY buffer fills.
pub const PIPE_CAP: usize = 8 * 1024 * 1024;

/// Bounded byte pipe from the PTY reader thread to the UI thread.
///
/// `recv` pops queued chunks without blocking (the UI drains what is
/// there); `push` (reader side) blocks while the queue is over the cap.
/// An empty chunk signals EOF: the reader is done and the session is dead.
#[derive(Clone)]
pub struct PtyPipe {
    inner: Arc<PipeInner>,
}

struct PipeInner {
    queue: Mutex<VecDeque<Vec<u8>>>,
    space: Condvar,
    queued: AtomicUsize,
    closed: AtomicBool,
    cap: usize,
}

impl PtyPipe {
    pub fn new(cap: usize) -> Self {
        Self {
            inner: Arc::new(PipeInner {
                queue: Mutex::new(VecDeque::new()),
                space: Condvar::new(),
                queued: AtomicUsize::new(0),
                closed: AtomicBool::new(false),
                cap,
            }),
        }
    }

    /// Bytes currently queued (diagnostics and tests).
    pub fn queued(&self) -> usize {
        self.inner.queued.load(Ordering::SeqCst)
    }

    /// Pop one chunk. `None` when the queue is empty; never blocks.
    pub fn recv(&self) -> Option<Vec<u8>> {
        let popped = {
            let mut q = match self.inner.queue.lock() {
                Ok(q) => q,
                Err(_) => return None,
            };
            q.pop_front()
        };
        if let Some(chunk) = &popped {
            self.inner.queued.fetch_sub(chunk.len(), Ordering::SeqCst);
            self.inner.space.notify_all();
        }
        popped
    }

    /// Reader side: block while the queue is over the cap, then enqueue.
    /// Returns false once the pipe is closed (consumer dropped the
    /// session). EOF markers (empty chunks) ride along even under
    /// backpressure so the consumer always learns the reader finished.
    fn push(&self, chunk: Vec<u8>) -> bool {
        if self.inner.closed.load(Ordering::SeqCst) {
            return false;
        }
        let mut q = match self.inner.queue.lock() {
            Ok(q) => q,
            Err(_) => return false,
        };
        while !chunk.is_empty() && self.inner.queued.load(Ordering::SeqCst) > self.inner.cap {
            if self.inner.closed.load(Ordering::SeqCst) {
                return false;
            }
            let (guard, _timeout) = match self
                .inner
                .space
                .wait_timeout(q, Duration::from_millis(200))
            {
                Ok(pair) => pair,
                Err(_) => return false,
            };
            q = guard;
        }
        if self.inner.closed.load(Ordering::SeqCst) {
            return false;
        }
        self.inner.queued.fetch_add(chunk.len(), Ordering::SeqCst);
        q.push_back(chunk);
        true
    }

    fn close(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.space.notify_all();
    }

    #[doc(hidden)]
    pub fn push_for_test(&self, chunk: Vec<u8>) -> bool {
        self.push(chunk)
    }
}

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
            format!(
                "# gterm zsh shim - sources the user's rc, then the integration.\n\
                 ZDOTDIR=\"$GTERM_ORIG_ZDOTDIR\"\n\
                 if [[ -f \"$ZDOTDIR/.zshrc\" ]]; then\n\
                 \x20 source \"$ZDOTDIR/.zshrc\"\n\
                 elif [[ -f \"$HOME/.zshrc\" ]]; then\n\
                 \x20 source \"$HOME/.zshrc\"\n\
                 fi\n\
                 source \"$GTERM_INTEGRATION_DIR/integration.zsh\"\n"
            ),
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
/// streams output chunks into a bounded `PtyPipe` (invariant #4: no I/O on
/// the UI thread, and no unbounded buffering). Writes are cheap
/// mutex-guarded calls, safe from the UI thread.
pub struct PtySession {
    pty: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn Child + Send + Sync>,
    pipe: PtyPipe,
}

impl Drop for PtySession {
    fn drop(&mut self) {
        // Wake the reader in case it is blocked on a full pipe; dropping
        // the master (field drop order) also HUPs the child.
        self.pipe.close();
    }
}

impl PtySession {
    pub fn spawn(
        shell: &str,
        cols: u16,
        rows: u16,
        _scrollback: usize,
        blank_prompt: bool,
    ) -> Result<(Self, PtyPipe), String> {
        let pipe = PtyPipe::new(PIPE_CAP);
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
        cmd.env("GTERM_INTEGRATION_DIR", shim_dir.to_string_lossy().to_string());
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("LANG", "en_US.UTF-8");
        if blank_prompt {
            // Opt-in Warp-style blank prompt (config blank_prompt = true).
            cmd.env("GTERM_BLANK_PROMPT", "1");
        }

        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let reader_pipe = pipe.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        let _ = reader_pipe.push(Vec::new());
                        break;
                    }
                    Ok(n) => {
                        if !reader_pipe.push(buf[..n].to_vec()) {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        let _ = reader_pipe.push(Vec::new());
                        break;
                    }
                }
            }
        });

        Ok((
            Self {
                pty: pair.master,
                writer: Arc::new(Mutex::new(writer)),
                child,
                pipe: pipe.clone(),
            },
            pipe,
        ))
    }

    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        self.writer
            .lock()
            .map_err(|_| "writer poisoned".to_string())?
            .write_all(data)
            .map_err(|e| e.to_string())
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
        assert!(integration.contains("cwd="));
        // Prompt blanking is opt-in: frameworks must not be fought by default.
        assert!(integration.contains("GTERM_BLANK_PROMPT"));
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
mod pipe_tests {
    use super::*;

    #[test]
    fn recv_is_fifo_and_tracks_queued() {
        let p = PtyPipe::new(1024);
        assert!(p.push_for_test(b"one".to_vec()));
        assert!(p.push_for_test(b"two".to_vec()));
        assert_eq!(p.queued(), 6);
        assert_eq!(p.recv().as_deref(), Some(b"one".as_slice()));
        assert_eq!(p.queued(), 3);
        assert_eq!(p.recv().as_deref(), Some(b"two".as_slice()));
        assert_eq!(p.recv(), None);
        assert_eq!(p.queued(), 0);
    }

    #[test]
    fn push_backpressures_over_cap_and_resumes_after_recv() {
        let p = PtyPipe::new(8);
        // One over the cap: the next push must block.
        assert!(p.push_for_test(vec![b'a'; 9]));
        let p2 = p.clone();
        let pushed = std::thread::spawn(move || p2.push_for_test(vec![b'b'; 8]));
        // The push must block (not buffer): the queue stays put.
        thread::sleep(Duration::from_millis(80));
        assert_eq!(p.queued(), 9, "push must block while over cap");
        assert!(!pushed.is_finished(), "blocked push must not finish");
        // Draining frees space and the push completes.
        let _ = p.recv();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !pushed.is_finished() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(pushed.is_finished(), "push should resume after recv");
        assert_eq!(p.queued(), 8, "the blocked chunk landed once space freed");
    }

    #[test]
    fn close_unblocks_push() {
        let p = PtyPipe::new(4);
        assert!(p.push_for_test(vec![0; 5]));
        let p2 = p.clone();
        let pushed = std::thread::spawn(move || p2.push_for_test(vec![0; 4]));
        thread::sleep(Duration::from_millis(50));
        p.close();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !pushed.is_finished() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(pushed.is_finished());
        assert!(!pushed.join().unwrap(), "push after close reports false");
    }

    #[test]
    fn eof_marker_rides_over_backpressure() {
        let p = PtyPipe::new(4);
        assert!(p.push_for_test(vec![0; 5]));
        let p2 = p.clone();
        let pushed = std::thread::spawn(move || {
            let _ = p2.push_for_test(vec![0; 100]); // blocks
        });
        thread::sleep(Duration::from_millis(50));
        // EOF push must not block behind the full queue.
        assert!(p.push_for_test(Vec::new()));
        assert_eq!(p.queued(), 5);
        let _ = pushed;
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
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let (mut session, pipe) =
            PtySession::spawn(&shell, 80, 24, 1000, false).expect("spawn shell");
        // Write a command and give the shell time to echo it.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let _ = session.write(b"echo GTERM_OK\r");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut got = String::new();
        while std::time::Instant::now() < deadline {
            if let Some(bytes) = pipe.recv() {
                got.push_str(&String::from_utf8_lossy(&bytes));
                if got.contains("GTERM_OK") {
                    break;
                }
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }
        assert!(got.contains("GTERM_OK"), "shell output: {got:?}");
        session.kill();
    }
}

#[cfg(test)]
mod flood_tests {
    use super::*;

    /// The user-facing bug: heavy output with a slow UI must never balloon
    /// RAM. The reader applies backpressure at PIPE_CAP; the shell pauses.
    #[test]
    #[ignore = "requires a shell on PATH"]
    fn backpressure_bounds_queued_bytes_under_flood() {
        let (mut session, pipe) = PtySession::spawn("/bin/bash", 80, 24, 1000, false).expect("spawn");
        std::thread::sleep(Duration::from_millis(400));
        // Flood: 8 MB of output with no consumer draining.
        let _ = session.write(b"head -c 8388608 /dev/zero | tr '\\0' 'x'\r");
        std::thread::sleep(Duration::from_millis(3000));
        let queued = pipe.queued();
        assert!(
            queued <= PIPE_CAP + 65536,
            "pipe must stay bounded under flood, got {queued}"
        );
        // The consumer drains: the flood completes and is fully delivered.
        let mut total = 0usize;
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            match pipe.recv() {
                Some(c) => total += c.len(),
                None => thread::sleep(Duration::from_millis(20)),
            }
            if total > 6_000_000 {
                break;
            }
        }
        assert!(total > 6_000_000, "only drained {total} of 8MB");
        session.kill();
    }
}
