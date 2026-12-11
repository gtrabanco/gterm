//! Reproduces "typing `ssh host` in a local tab shows nothing": the shell's
//! child process output must reach the PTY pipe, including ssh's verbose
//! stderr and its exit marker.

use std::time::{Duration, Instant};

use gterm_pty::PtySession;

#[test]
#[ignore = "requires ssh + sshd on localhost"]
fn ssh_child_output_reaches_the_pipe() {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
    let (mut session, pipe) = PtySession::spawn(&shell, 80, 24, 1000, false).expect("spawn");
    std::thread::sleep(Duration::from_millis(500));
    // \r is Enter; zsh/bash begin execution on CR in a PTY.
    session.write(
        b"echo PTY_ALIVE; \
          ssh -v -o ConnectTimeout=3 -o BatchMode=yes -o StrictHostKeyChecking=no \
          localhost true 2>&1; \
          echo SSH_EXITED=$?\r",
    );
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut got = String::new();
    while Instant::now() < deadline {
        match pipe.recv() {
            Some(chunk) => {
                if chunk.is_empty() {
                    break; // EOF
                }
                got.push_str(&String::from_utf8_lossy(&chunk));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
        if got.contains("SSH_EXITED") {
            break;
        }
    }
    session.kill();
    assert!(
        got.contains("PTY_ALIVE"),
        "even the shell's own echo was missing: {got:?}"
    );
    assert!(
        got.contains("SSH_EXITED"),
        "ssh never finished/exited or its output never arrived: {got:?}"
    );
    assert!(
        got.contains("OpenSSH_") || got.contains("debug1"),
        "ssh -v diagnostics missing from the pipe: {got:?}"
    );
}
