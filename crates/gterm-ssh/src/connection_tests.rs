//! Integration tests for the typed connection-state event contract (feature
//! 03, P1 — decisions D2/D4): `Connecting` arrives before the handshake,
//! `AuthFailed { reason }` carries feature-01's honest failure message, and
//! `HostKeyChanged { note }` names the known_hosts MITM guard after a key
//! mismatch. Reuses feature-02's loopback harness unchanged.

use crate::client::{SshClient, SshCredentials, SshEvent};
use crate::session_tests::{TEST_PASSWORD, TempGuard, TestServerFactory, spawn_server};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const TMO: Duration = Duration::from_secs(10);

/// Tests are hermetic: no ssh-agent may spend the attempt budget before the
/// password (same rationale as session_tests; SAFETY: runs before this test
/// spawns any SSH activity).
fn no_agent() {
    unsafe { std::env::remove_var("SSH_AUTH_SOCK") };
}

/// Receives the next event, failing with `what` if none arrives in time.
fn next_event(rx: &Receiver<SshEvent>, what: &str) -> SshEvent {
    match rx.recv_timeout(TMO) {
        Ok(ev) => ev,
        Err(e) => panic!("no event waiting for {what}: {e:?}"),
    }
}

/// Connect-success order contract (AC1, D2): `Connecting` precedes
/// `Connected`, and nothing else arrives before the app sends an op.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn connect_success_emits_connecting_then_connected() {
    no_agent();
    let target = spawn_server(TestServerFactory::new()).await;
    let guard = TempGuard::new();
    let (tx, rx) = std::sync::mpsc::channel();
    let _client = SshClient::start(
        target,
        SshCredentials {
            password: Some(TEST_PASSWORD.to_string()),
            known_hosts: Some(guard.path.join("known_hosts")),
        },
        tx,
    );

    let first = next_event(&rx, "Connecting");
    assert!(
        matches!(first, SshEvent::Connecting),
        "expected Connecting first, got {first:?}"
    );
    let second = next_event(&rx, "Connected");
    assert!(
        matches!(second, SshEvent::Connected),
        "expected Connected after Connecting, got {second:?}"
    );
    // Quiet after the handshake: no further event until an op is sent.
    match rx.recv_timeout(Duration::from_millis(300)) {
        Err(RecvTimeoutError::Timeout) => {}
        other => panic!("unexpected event before any op: {other:?}"),
    }
}

/// Auth-failure contract (AC2, D2): a wrong password yields Connecting →
/// `AuthFailed { reason }` with feature-01's honest message — the one-shot
/// keyboard-interactive answer (feature-01's policy) consumes a second server
/// attempt, so the honest text carries the attempt count — then Closed.
/// `Connected` never arrives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn auth_failure_emits_authfailed_with_honest_reason() {
    no_agent();
    let target = spawn_server(TestServerFactory::new()).await;
    let guard = TempGuard::new();
    let (tx, rx) = std::sync::mpsc::channel();
    let _client = SshClient::start(
        target,
        SshCredentials {
            password: Some("not-the-password".to_string()),
            known_hosts: Some(guard.path.join("known_hosts")),
        },
        tx,
    );

    let first = next_event(&rx, "Connecting");
    assert!(
        matches!(first, SshEvent::Connecting),
        "expected Connecting first, got {first:?}"
    );
    let second = next_event(&rx, "AuthFailed");
    match &second {
        SshEvent::AuthFailed { reason } => {
            assert_eq!(reason, "authentication failed: wrong password — 2 attempts");
        }
        other => panic!("expected AuthFailed with the honest reason, got {other:?}"),
    }
    assert_eq!(next_event(&rx, "Closed"), SshEvent::Closed);
}

/// Host-key refusal contract (AC3, D4): a known_hosts entry for the same
/// host:port under a different key refuses the handshake — Connecting →
/// `HostKeyChanged { note }` named with the exact guard string, then Closed;
/// no `Connected`, and authentication is never reached.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_key_refusal_emits_hostkeychanged_with_guard_string() {
    let target = spawn_server(TestServerFactory::new()).await;
    let guard = TempGuard::new();
    let known_hosts: PathBuf = guard.path.join("known_hosts");
    // Pre-seed the throwaway known_hosts with the same host:port under a
    // forged key: exactly the mismatch the MITM guard rejects.
    std::fs::write(
        &known_hosts,
        format!(
            "{} {} ssh-ed25519 AAAAForgedKeyForTest\n",
            target.host, target.port
        ),
    )
    .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let _client = SshClient::start(
        target,
        SshCredentials {
            password: Some(TEST_PASSWORD.to_string()),
            known_hosts: Some(known_hosts),
        },
        tx,
    );

    let first = next_event(&rx, "Connecting");
    assert!(
        matches!(first, SshEvent::Connecting),
        "expected Connecting first, got {first:?}"
    );
    let second = next_event(&rx, "HostKeyChanged");
    match &second {
        SshEvent::HostKeyChanged { note } => {
            assert_eq!(note, "host key changed; refusing connection");
        }
        other => panic!("expected HostKeyChanged with the guard string, got {other:?}"),
    }
    assert_eq!(next_event(&rx, "Closed"), SshEvent::Closed);
}
