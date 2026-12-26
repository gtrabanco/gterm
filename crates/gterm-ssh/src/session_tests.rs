//! Integration tests for the remote interactive session surface (feature 02,
//! P1): a real russh server on a loopback socket, the real `SshClient` state
//! machine against it. These pin the D1/D4 contract: one session per client,
//! no re-auth on session start, `SessionActive` refusals, stdin forwarding,
//! `window_change` on resize, and honest close semantics.

use crate::client::{SshClient, SshCredentials, SshEvent, SshOp};
use crate::target::ResolvedTarget;
use rand::rng;
use russh::keys::{Algorithm, PrivateKey};
use russh::server::Server as _;
use russh::{Channel, ChannelId, Pty, server};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const TMO: Duration = Duration::from_secs(10);
pub(crate) const TEST_PASSWORD: &str = "sesame";

/// Counters shared with every connection's handler.
#[derive(Clone)]
pub(crate) struct TestServerFactory {
    auths: Arc<AtomicUsize>,
    ptys: Arc<AtomicUsize>,
    shells: Arc<AtomicUsize>,
    window_changes: Arc<AtomicUsize>,
}

impl TestServerFactory {
    /// Zeroed counters for tests exercising only the connect/auth path.
    pub(crate) fn new() -> Self {
        Self {
            auths: Arc::new(AtomicUsize::new(0)),
            ptys: Arc::new(AtomicUsize::new(0)),
            shells: Arc::new(AtomicUsize::new(0)),
            window_changes: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl server::Server for TestServerFactory {
    type Handler = TestServer;
    fn new_client(&mut self, _: Option<SocketAddr>) -> Self::Handler {
        TestServer {
            auths: self.auths.clone(),
            ptys: self.ptys.clone(),
            shells: self.shells.clone(),
            window_changes: self.window_changes.clone(),
        }
    }
}

/// Accepts the test password; accepts session channels, confirms PTY and
/// shell requests, counts window changes, echoes stdin back, and answers
/// exec with a fixed line.
pub(crate) struct TestServer {
    auths: Arc<AtomicUsize>,
    ptys: Arc<AtomicUsize>,
    shells: Arc<AtomicUsize>,
    window_changes: Arc<AtomicUsize>,
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        _user: &str,
        password: &str,
    ) -> Result<server::Auth, Self::Error> {
        self.auths.fetch_add(1, Ordering::SeqCst);
        Ok(if password == TEST_PASSWORD {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(Pty, u32)],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.ptys.fetch_add(1, Ordering::SeqCst);
        let _ = session.channel_success(channel);
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.shells.fetch_add(1, Ordering::SeqCst);
        let _ = session.channel_success(channel);
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.window_changes.fetch_add(1, Ordering::SeqCst);
        let _ = session.channel_success(channel);
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        // Echo stdin back so the test can prove the input round trip.
        session.data(channel, data.to_vec())?;
        // A remote-initiated close trigger for the D3 test: the "shell" exits
        // when the user types quit, like a real remote shell would.
        if data == b"quit\r" {
            session.close(channel)?;
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let _ = session.channel_success(channel);
        session.data(channel, b"exec-ok\n".to_vec())?;
        session.close(channel)?;
        Ok(())
    }
}

/// Loopback SSH server on an ephemeral port: a fresh random host key per
/// spawn. Shared with feature-03's connection-state contract tests
/// (`connection_tests.rs`) — one harness, no duplicated server code.
pub(crate) async fn spawn_server(factory: TestServerFactory) -> ResolvedTarget {
    let host_key = PrivateKey::random(&mut rng(), Algorithm::Ed25519).unwrap();
    let mut config = server::Config::default();
    config.keys.push(host_key);
    config.inactivity_timeout = None;
    config.auth_rejection_time = Duration::from_millis(10);
    let config = Arc::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (socket, _) = match listener.accept().await {
                Ok(v) => v,
                Err(_) => break,
            };
            let mut factory = factory.clone();
            let config = config.clone();
            tokio::spawn(async move {
                let handler = factory.new_client(None);
                let _ = server::run_stream(config, socket, handler).await;
            });
        }
    });
    ResolvedTarget {
        user: "gabe".to_string(),
        host: addr.ip().to_string(),
        port: addr.port(),
        identity_files: Vec::new(),
    }
}

/// Hermetic client against the loopback server: password auth, throwaway
/// known-hosts file, no ssh-agent. Returns the client, its event receiver
/// and the temp-dir guard. Waits for `Connected` so later assertions race
/// only with ops sent after the handshake.
fn connect_client(target: &ResolvedTarget) -> (SshClient, Receiver<SshEvent>, TempGuard) {
    // The auth flow tries the agent before the password; an agent on this
    // machine could spend the attempt budget. Tests are hermetic: no agent.
    // SAFETY: test-only, before any SSH activity is spawned in this process;
    // the gterm-ssh test binary runs no other agent-dependent code.
    unsafe { std::env::remove_var("SSH_AUTH_SOCK") };
    let guard = TempGuard::new();
    let known_hosts = guard.path.join("known_hosts");
    let (tx, rx) = std::sync::mpsc::channel();
    let client = SshClient::start(
        target.clone(),
        SshCredentials {
            password: Some(TEST_PASSWORD.to_string()),
            known_hosts: Some(known_hosts),
        },
        tx,
    );
    let first = rx.recv_timeout(TMO).unwrap();
    // Feature 03 (D2): Connecting now precedes Connected on every connection.
    assert!(
        matches!(first, SshEvent::Connecting),
        "expected Connecting first, got {first:?}"
    );
    let second = rx.recv_timeout(TMO).unwrap();
    match second {
        SshEvent::Connected => {}
        SshEvent::Error(e) => panic!("connect failed: {e}"),
        other => panic!("expected Connected second, got {other:?}"),
    }
    (client, rx, guard)
}

/// Keeps the throwaway known-hosts directory alive for the whole test and
/// cleans it up afterwards.
pub(crate) struct TempGuard {
    pub(crate) path: std::path::PathBuf,
    #[allow(dead_code)] // dropped last: the RemoveDirOnDrop keeps the dir alive
    cleanup: tempfile_cleanup::Handle,
}

impl TempGuard {
    pub(crate) fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "gterm-ssh-test-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            cleanup: tempfile_cleanup::Handle(dir.clone()),
            path: dir,
        }
    }
}

mod tempfile_cleanup {
    use std::path::PathBuf;
    pub struct Handle(pub PathBuf);
    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Drains events until accumulated `Output` contains `needle`.
fn drain_until_output_contains(rx: &Receiver<SshEvent>, needle: &str) {
    let deadline = Instant::now() + TMO;
    let mut acc = String::new();
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(SshEvent::Output(bytes)) => {
                acc.push_str(&String::from_utf8_lossy(&bytes));
                if acc.contains(needle) {
                    return;
                }
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(e) => panic!("recv error waiting for {needle:?}: {e:?}"),
        }
    }
    panic!("timed out waiting for output containing {needle:?}; got {acc:?}");
}

/// Drains events until one matches `pred` (skipping unrelated ones such as
/// the late no-op `SessionDied` echo).
fn wait_for(rx: &Receiver<SshEvent>, pred: impl Fn(&SshEvent) -> bool, label: &str) {
    let deadline = Instant::now() + TMO;
    loop {
        let now = Instant::now();
        assert!(now < deadline, "timed out waiting for {label}");
        match rx.recv_timeout(deadline - now) {
            Ok(ev) => {
                if pred(&ev) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => panic!("timed out waiting for {label}"),
            Err(e) => panic!("recv error waiting for {label}: {e:?}"),
        }
    }
}

async fn started_session() -> (SshClient, Receiver<SshEvent>, TempGuard, TestServerFactory) {
    let factory = TestServerFactory {
        auths: Arc::new(AtomicUsize::new(0)),
        ptys: Arc::new(AtomicUsize::new(0)),
        shells: Arc::new(AtomicUsize::new(0)),
        window_changes: Arc::new(AtomicUsize::new(0)),
    };
    let target = spawn_server(factory.clone()).await;
    let (client, rx, guard) = connect_client(&target);
    client.send(SshOp::StartSession { cols: 80, rows: 24 });
    let ev = rx.recv_timeout(TMO).unwrap();
    assert_eq!(ev, SshEvent::SessionStarted);
    (client, rx, guard, factory)
}

/// OB-1 (S1): StartSession opens a PTY + shell on the already-authenticated
/// connection and stdin is forwarded to the remote shell.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_opens_pty_shell_and_forwards_stdin() {
    let (client, rx, _guard, factory) = started_session().await;

    client.send(SshOp::SessionInput("hello session\r".as_bytes().to_vec()));
    drain_until_output_contains(&rx, "hello session");

    assert_eq!(
        factory.auths.load(Ordering::SeqCst),
        1,
        "session start must not re-authenticate (D1: one auth per client)"
    );
    assert_eq!(factory.ptys.load(Ordering::SeqCst), 1, "one pty request");
    assert_eq!(
        factory.shells.load(Ordering::SeqCst),
        1,
        "one shell request"
    );
}

/// D1: a second StartSession while one is open is refused and the first
/// session keeps working.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn second_start_session_is_refused() {
    let (client, rx, _guard, _factory) = started_session().await;

    client.send(SshOp::StartSession {
        cols: 100,
        rows: 30,
    });
    wait_for(
        &rx,
        |e| matches!(e, SshEvent::Error(m) if m.contains("already active")),
        "the SessionActive refusal",
    );
    client.send(SshOp::SessionInput(b"still alive\r".to_vec()));
    drain_until_output_contains(&rx, "still alive");
}

/// D1: exec ops while a session is open are refused, never queued.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn exec_while_session_active_is_refused() {
    let (client, rx, _guard, _factory) = started_session().await;

    client.send(SshOp::Exec("echo hi".to_string()));
    wait_for(
        &rx,
        |e| matches!(e, SshEvent::Error(m) if m.contains("session is active")),
        "the SessionActive exec refusal",
    );
}

/// D3: EndSession reports SessionClosed and the connection stays usable —
/// exec works again afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn end_session_reports_closed_and_restores_exec() {
    let (client, rx, _guard, _factory) = started_session().await;

    client.send(SshOp::EndSession);
    wait_for(
        &rx,
        |e| matches!(e, SshEvent::SessionClosed),
        "SessionClosed",
    );

    client.send(SshOp::Exec("echo hi".to_string()));
    wait_for(&rx, |e| matches!(e, SshEvent::ExecDone(_)), "ExecDone");
}

/// D4 (S3): a resize op while the session is open reaches the server as a
/// window_change request.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resize_while_active_reaches_server() {
    let (client, _rx, _guard, factory) = started_session().await;

    client.send(SshOp::SessionResize {
        cols: 100,
        rows: 40,
    });
    let deadline = Instant::now() + TMO;
    while factory.window_changes.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "window_change never reached the server"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// D3: when the remote closes the session by itself (the shell exits), the
/// client reports SessionClosed without the app asking, clears the state,
/// and the connection still serves exec afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_close_reports_session_closed() {
    let (client, rx, _guard, _factory) = started_session().await;

    // The test server's shell exits on "quit\r" (see TestServer::data).
    client.send(SshOp::SessionInput(b"quit\r".to_vec()));
    wait_for(
        &rx,
        |e| matches!(e, SshEvent::SessionClosed),
        "SessionClosed after the remote closed the channel",
    );

    // The tab keeps the connection: a plain exec still completes.
    client.send(SshOp::Exec("echo hi".to_string()));
    wait_for(
        &rx,
        |e| matches!(e, SshEvent::ExecDone(_)),
        "ExecDone after remote close",
    );
}

/// D4: resize ops without an open session are dropped silently (no error
/// event, no crash) — the app only sends them while active, but the client
/// must stay honest if one slips through.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resize_without_session_is_dropped() {
    let target = spawn_server(TestServerFactory {
        auths: Arc::new(AtomicUsize::new(0)),
        ptys: Arc::new(AtomicUsize::new(0)),
        shells: Arc::new(AtomicUsize::new(0)),
        window_changes: Arc::new(AtomicUsize::new(0)),
    })
    .await;
    let (client, rx, _guard) = connect_client(&target);

    client.send(SshOp::SessionResize {
        cols: 120,
        rows: 40,
    });
    // Nothing observable must come back; give the loop a moment then assert
    // the queue is still empty and the client serves a normal exec.
    std::thread::sleep(Duration::from_millis(150));
    assert!(
        matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
        "no event expected for a dropped resize"
    );
    client.send(SshOp::Exec("echo hi".to_string()));
    wait_for(&rx, |e| matches!(e, SshEvent::ExecDone(_)), "ExecDone");
}
