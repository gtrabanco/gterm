//! Async SSH client on a background tokio runtime. The UI talks to it over
//! plain channels; events come back over `std::sync::mpsc` (invariant #4).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use russh::keys::PrivateKeyWithHashAlg;
use russh::keys::PublicKeyOrCertificate;
use russh::keys::agent::client::AgentClient;
use russh::{Disconnect, client};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc as tokio_mpsc;

use crate::auth::{
    AuthFailure, AuthPolicy, MAX_KEYBOARD_INTERACTIVE_PROMPTS, failure_message_after_attempts,
};
use crate::target::ResolvedTarget;

/// Credentials gathered by the connect dialog for one connection.
#[derive(Debug, Clone, Default)]
pub struct SshCredentials {
    /// `None` when the user left the password field empty: the auth flow then
    /// reports "no password configured" instead of trying an empty password.
    pub password: Option<String>,
    /// Overrides the known-hosts file (default `~/.ssh/known_hosts`). The app
    /// leaves it unset; tests pass a throwaway file so a suite run never
    /// writes to the user's real known-hosts.
    pub known_hosts: Option<PathBuf>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum SshEvent {
    /// The connection task started; the handshake and authentication follow.
    /// Emitted before any network wait so the UI can show progress
    /// immediately (feature 03, D2).
    Connecting,
    Connected,
    /// Authentication was refused, carrying feature-01's honest failure
    /// message verbatim (`failure_message_after_attempts`) — the status bar
    /// shows it without parsing error strings (feature 03, D2).
    AuthFailed {
        reason: String,
    },
    /// The known_hosts MITM guard refused the server key (host seen before
    /// under a different key). `note` names the refusal verbatim
    /// (feature 03, D4).
    HostKeyChanged {
        note: String,
    },
    /// An exec started; the app prints a synthetic prompt line for the block.
    ExecStarted(String),
    Output(Vec<u8>),
    ExecDone(i32),
    /// A remote interactive session (PTY + shell channel) opened successfully.
    SessionStarted,
    /// The remote side closed the session, or the open request failed.
    SessionClosed,
    UploadProgress {
        total: u64,
        sent: u64,
    },
    UploadDone(String),
    Error(String),
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SshOp {
    Exec(String),
    /// Open a remote interactive session: a PTY (`cols`×`rows`) plus a shell
    /// channel on the already-authenticated connection — no second auth, one
    /// session per client. Further `StartSession` ops while one is open are
    /// refused.
    StartSession {
        cols: u32,
        rows: u32,
    },
    /// Forward raw stdin bytes to the live session. Dropped when no session
    /// is open (the app only forwards while `SessionStarted` is in force).
    SessionInput(Vec<u8>),
    /// Tell the remote PTY the window changed (`window_change`). Dropped when
    /// no session is open.
    SessionResize {
        cols: u32,
        rows: u32,
    },
    /// Close the interactive session channel; the connection stays up so exec
    /// and upload keep working afterwards.
    EndSession,
    /// Internal-only: the session watcher reports the channel died (remote
    /// closed it or the connection dropped). The app never sends this.
    SessionDied,
    /// Upload a local file to a remote directory (path or "." for cwd).
    Upload {
        local_path: String,
        remote_dir: String,
    },
    Close,
}

struct ClientHandler {
    /// Hosts are learned on first use; a key mismatch is rejected. Personal
    /// tool trade-off: no interactive prompt for MVP.
    known_hosts: PathBuf,
    host: String,
    port: u16,
    /// Guard refusals (host key changed), shared with `run`: `client::connect`
    /// consumes the handler and returns no handler on failure, so a plain
    /// field would be dropped unread — exactly the swallowed-error bug this
    /// crate had (feature 03, D4).
    errors: Arc<std::sync::Mutex<Vec<String>>>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pubkey = match server_public_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            PublicKeyOrCertificate::Certificate(cert) => cert.public_key().clone().into(),
        };
        let known = russh::keys::known_hosts::check_known_hosts_path(
            &self.host,
            self.port,
            &pubkey,
            &self.known_hosts,
        )
        .unwrap_or(false);
        if known {
            return Ok(true);
        }
        // Learn on first use: append "host port key" if the host is absent.
        if let Some(dir) = self.known_hosts.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let pub_openbsd = pubkey.to_openssh().unwrap_or_default();
        if let Ok(existing) = std::fs::read_to_string(&self.known_hosts) {
            if existing
                .lines()
                .any(|l| l.split_whitespace().nth(2) == Some(&pub_openbsd))
            {
                return Ok(true);
            }
            // Host seen before with a different key: reject (MITM guard).
            if existing.lines().any(|l| {
                l.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
                    == format!("{} {}", self.host, self.port)
            }) {
                self.errors
                    .lock()
                    .expect("host-key refusal notes mutex")
                    .push("host key changed; refusing connection".to_string());
                return Ok(false);
            }
        }
        let line = format!("{} {} {}\n", self.host, self.port, pub_openbsd);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.known_hosts)
        {
            let _ = f.write_all(line.as_bytes());
        }
        Ok(true)
    }
}

/// Owns the connection and its background runtime.
pub struct SshClient {
    op_tx: tokio_mpsc::UnboundedSender<SshOp>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SshClient {
    /// Connects asynchronously and starts serving ops. Connection progress
    /// and later events arrive on `events`. `credentials` carries the password
    /// the connect dialog collected; the UI never contacts the host itself
    /// (invariant #4).
    pub fn start(
        target: ResolvedTarget,
        credentials: SshCredentials,
        events: Sender<SshEvent>,
    ) -> Self {
        let (op_tx, op_rx) = tokio_mpsc::unbounded_channel();
        let thread = std::thread::Builder::new()
            .name("gterm-ssh".to_string())
            .spawn({
                let op_tx = op_tx.clone();
                move || {
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()
                        .expect("tokio runtime");
                    rt.block_on(async move {
                        // `run` reports every connect/auth failure itself as
                        // a typed event (AuthFailed/HostKeyChanged/Error)
                        // followed by Closed; nothing is swallowed here.
                        let _ = run(target, credentials, op_tx, op_rx, events).await;
                    });
                }
            })
            .expect("spawn ssh thread");
        Self {
            op_tx,
            thread: Some(thread),
        }
    }

    pub fn send(&self, op: SshOp) {
        let _ = self.op_tx.send(op);
    }
}

impl Drop for SshClient {
    fn drop(&mut self) {
        let _ = self.op_tx.send(SshOp::Close);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

async fn run(
    target: ResolvedTarget,
    credentials: SshCredentials,
    op_tx: tokio_mpsc::UnboundedSender<SshOp>,
    mut op_rx: tokio_mpsc::UnboundedReceiver<SshOp>,
    events: Sender<SshEvent>,
) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let known_hosts = credentials
        .known_hosts
        .clone()
        .unwrap_or_else(|| Path::new(&home).join(".ssh").join("known_hosts"));

    // Typed progress first: the UI shows "connecting" before any network
    // wait (feature 03, D2).
    let _ = events.send(SshEvent::Connecting);

    let config = Arc::new(client::Config::default());
    let handler_errors = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let handler = ClientHandler {
        known_hosts,
        host: target.host.clone(),
        port: target.port,
        errors: Arc::clone(&handler_errors),
    };
    let addr = (target.host.as_str(), target.port);
    let mut session = match client::connect(config, addr, handler).await {
        Ok(s) => s,
        Err(e) => {
            // A handshake failure with guard notes is the known_hosts MITM
            // refusal (russh answers `check_server_key == false` with
            // `Error::UnknownKey` after kex): name it as such instead of a
            // bare connect error (feature 03, D4). Only a guard refusal
            // produces notes, so the mapping stays honest.
            let notes = handler_errors
                .lock()
                .expect("host-key refusal notes mutex")
                .clone();
            if let Some(note) = notes.into_iter().next() {
                let _ = events.send(SshEvent::HostKeyChanged { note });
            } else {
                let _ = events.send(SshEvent::Error(format!("connect: {e}")));
            }
            let _ = events.send(SshEvent::Closed);
            return Ok(());
        }
    };

    if let Err(reason) = authenticate(&mut session, &target, &home, &credentials).await {
        // Auth refused: feature-01's already-honest message travels verbatim
        // (feature 03, D2). The connection — and the event stream — ends
        // after the refusal, as the old Error + Closed path did.
        let _ = events.send(SshEvent::AuthFailed { reason });
        let _ = events.send(SshEvent::Closed);
        return Ok(());
    }

    let _ = events.send(SshEvent::Connected);
    let mut sess = SessionState::default();

    while let Some(op) = op_rx.recv().await {
        match op {
            SshOp::Exec(cmd) => {
                if sess.open {
                    let _ = events.send(SshEvent::Error(
                        "a remote session is active; end it before running commands".to_string(),
                    ));
                    continue;
                }
                if let Err(e) = exec(&mut session, &events, &cmd).await {
                    let _ = events.send(SshEvent::Error(e));
                }
            }
            SshOp::StartSession { cols, rows } => {
                if sess.open {
                    // One session per client (D1): a second request is refused
                    // with a visible message instead of silently replacing a
                    // live shell.
                    let _ = events.send(SshEvent::Error(
                        "a remote session is already active on this connection".to_string(),
                    ));
                    continue;
                }
                if let Err(e) =
                    start_session(&mut session, &events, &op_tx, cols, rows, &mut sess).await
                {
                    // A failed open leaves no half-open state behind.
                    sess = SessionState::default();
                    let _ = events.send(SshEvent::Error(e));
                }
            }
            SshOp::SessionInput(bytes) => {
                if let Some(tx) = &sess.input_tx {
                    let _ = tx.send(bytes);
                }
            }
            SshOp::SessionResize { cols, rows } => {
                if let Some(tell) = &sess.tell_tx {
                    let _ = tell.send(SessionTell::Resize(cols, rows));
                }
            }
            SshOp::EndSession => {
                if sess.open {
                    end_session(&mut sess, &events).await;
                }
            }
            SshOp::Upload {
                local_path,
                remote_dir,
            } => {
                if sess.open {
                    let _ = events.send(SshEvent::Error(
                        "a remote session is active; end it before uploading".to_string(),
                    ));
                    continue;
                }
                if let Err(e) = upload(&mut session, &events, &local_path, &remote_dir).await {
                    let _ = events.send(SshEvent::Error(e));
                }
            }
            SshOp::SessionDied => {
                // Remote-initiated close (reader saw the channel end): clear
                // the state and say so (D3 — status line, tab keeps
                // scrollback, reconnect from the ssh dialog).
                if sess.open {
                    sess = SessionState::default();
                    let _ = events.send(SshEvent::SessionClosed);
                }
            }
            SshOp::Close => {
                if sess.open {
                    end_session(&mut sess, &events).await;
                }
                let _ = session
                    .disconnect(Disconnect::ByApplication, "bye", "en")
                    .await;
                break;
            }
        }
    }
    let _ = events.send(SshEvent::Closed);
    Ok(())
}

async fn authenticate(
    session: &mut client::Handle<ClientHandler>,
    target: &ResolvedTarget,
    home: &str,
    credentials: &SshCredentials,
) -> Result<(), String> {
    // The cap counts authentication attempts that actually reached the server.
    // Local misses (no agent, a missing or passphrase-protected key file) cost
    // nothing, so a user with no password and no keys still gets a "no password
    // configured" message instead of a spurious "too many attempts".
    let mut policy = AuthPolicy::default();

    // 1. ssh-agent identities.
    if let Ok(mut agent) = AgentClient::connect_env().await
        && let Ok(identities) = agent.request_identities().await
    {
        for identity in identities {
            if !policy.attempt() {
                break;
            }
            let hash = session
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let auth = session
                .authenticate_publickey_with(
                    target.user.clone(),
                    identity.public_key().into_owned(),
                    hash,
                    &mut agent,
                )
                .await;
            match auth {
                Ok(r) if r.success() => return Ok(()),
                Err(e) => {
                    // Agent declined to sign; keep trying others.
                    let _ = e;
                }
                Ok(_) => {}
            }
        }
    }
    // 2. Config/default identity files, unencrypted only.
    for idf in &target.identity_files {
        let path = crate::target::expand_home(idf, home);
        let key = match russh::keys::load_secret_key(&path, None) {
            Ok(k) => k,
            Err(_) => continue, // missing or passphrase-protected
        };
        if !policy.attempt() {
            break;
        }
        let hash = session
            .best_supported_rsa_hash()
            .await
            .ok()
            .flatten()
            .flatten();
        let auth = session
            .authenticate_publickey(
                target.user.clone(),
                PrivateKeyWithHashAlg::new(Arc::new(key), hash),
            )
            .await
            .map_err(|e| format!("auth: {e}"))?;
        if auth.success() {
            return Ok(());
        }
    }

    // 3. Password, when the dialog supplied one. The value never leaves this
    //    function: it is not logged and never echoed into the status window.
    let has_password = credentials
        .password
        .as_deref()
        .is_some_and(|p| !p.is_empty());
    let mut password_denied = false;
    let mut password_untried = false;
    if has_password {
        let password = credentials.password.as_deref().unwrap_or_default();
        match password_phase(session, target, password, &mut policy).await? {
            PasswordOutcome::Accepted => return Ok(()),
            PasswordOutcome::Denied => password_denied = true,
            PasswordOutcome::NoBudget => password_untried = true,
        }
    }

    // 4. keyboard-interactive: one server prompt, one answer, never a loop.
    //    A password host whose password was wrong already said so; only ask the
    //    server this question once, and only while an attempt remains.
    let mut keyboard_rejected = false;
    match keyboard_interactive_phase(session, target, credentials, &mut policy).await? {
        KeyboardOutcome::Accepted => return Ok(()),
        KeyboardOutcome::Rejected => keyboard_rejected = true,
        KeyboardOutcome::NoBudget => {}
    }

    let last_failure = if password_denied {
        AuthFailure::WrongPassword
    } else if keyboard_rejected {
        AuthFailure::KeyboardInteractiveRefused
    } else if password_untried {
        AuthFailure::AttemptsExhausted
    } else {
        AuthFailure::NoPasswordConfigured
    };

    Err(failure_message_after_attempts(
        Some(last_failure),
        policy.attempts_used(),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasswordOutcome {
    Accepted,
    Denied,
    /// The budget was spent by earlier methods; the password was never tried.
    NoBudget,
}

/// Runs the password method once, consuming one attempt. Retrying the same
/// password is pointless — the server would reject it again — so a denial ends
/// the phase and the caller reports "wrong password" instead of looping.
async fn password_phase(
    session: &mut client::Handle<ClientHandler>,
    target: &ResolvedTarget,
    password: &str,
    policy: &mut AuthPolicy,
) -> Result<PasswordOutcome, String> {
    if !policy.attempt() {
        return Ok(PasswordOutcome::NoBudget);
    }
    let result = session
        .authenticate_password(target.user.clone(), password)
        .await
        .map_err(|e| format!("auth: {e}"))?;
    if result.success() {
        return Ok(PasswordOutcome::Accepted);
    }
    Ok(PasswordOutcome::Denied)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyboardOutcome {
    Accepted,
    /// The server offered the method and the exchange did not succeed — a
    /// refusal, or a second prompt the one-shot rule will not answer.
    Rejected,
    /// The attempt budget was already spent; the method was never tried.
    NoBudget,
}

/// Keyboard-interactive with a one-shot prompt (S2): the first info-request is
/// answered once with the password, and a follow-up request is refused instead
/// of re-prompting. A server that never offers the method answers `Failure`.
async fn keyboard_interactive_phase(
    session: &mut client::Handle<ClientHandler>,
    target: &ResolvedTarget,
    credentials: &SshCredentials,
    policy: &mut AuthPolicy,
) -> Result<KeyboardOutcome, String> {
    if !policy.attempt() {
        return Ok(KeyboardOutcome::NoBudget);
    }
    let mut response = session
        .authenticate_keyboard_interactive_start(target.user.clone(), None)
        .await
        .map_err(|e| format!("auth: {e}"))?;
    let mut answered = 0usize;
    loop {
        match response {
            russh::client::KeyboardInteractiveAuthResponse::Success => {
                return Ok(KeyboardOutcome::Accepted);
            }
            russh::client::KeyboardInteractiveAuthResponse::Failure { .. } => {
                return Ok(KeyboardOutcome::Rejected);
            }
            russh::client::KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                if answered >= MAX_KEYBOARD_INTERACTIVE_PROMPTS {
                    // One-shot: a second prompt is refused, never answered.
                    return Ok(KeyboardOutcome::Rejected);
                }
                let Some(password) = credentials.password.as_deref() else {
                    return Ok(KeyboardOutcome::Rejected);
                };
                answered += 1;
                // One prompt, one answer: the password is the only secret we
                // hold (a server asking for user then password is unusual; the
                // username is sent up front).
                let responses: Vec<String> = prompts.iter().map(|_| password.to_string()).collect();
                response = session
                    .authenticate_keyboard_interactive_respond(responses)
                    .await
                    .map_err(|e| format!("auth: {e}"))?;
            }
        }
    }
}

/// Live interactive-session handles owned by the op loop. `input_tx` feeds the
/// dedicated stdin writer task (INV-004 pattern: sends never block — russh's
/// async writer awaits the remote flow-control window); `tell_tx` carries
/// resize tells and the app's End to that same task.
#[derive(Default)]
struct SessionState {
    open: bool,
    input_tx: Option<tokio_mpsc::UnboundedSender<Vec<u8>>>,
    tell_tx: Option<tokio_mpsc::UnboundedSender<SessionTell>>,
}

/// Messages the op loop sends to the live session's writer task.
enum SessionTell {
    /// The remote PTY window changed; forward as `window_change`.
    Resize(u32, u32),
    /// The app ended the session: stop writing, close the channel.
    End,
}

/// Term value requested for the remote PTY: the same family gterm asks the
/// local OS for, so terminfo-based remote programs behave like local ones.
const SESSION_TERM: &str = "xterm-256color";

/// Opens the interactive session on `session` (D1): one PTY request sized
/// `cols`×`rows`, one shell request, each confirmed by the server, then spawns
/// the stdin writer and the output reader and reports `SessionStarted` — all
/// on the already-authenticated connection, with no re-auth. Any refused or
/// dropped request tears the channel down before returning, so no half-open
/// shell lingers remotely (INV-014).
async fn start_session(
    session: &mut client::Handle<ClientHandler>,
    events: &Sender<SshEvent>,
    op_tx: &tokio_mpsc::UnboundedSender<SshOp>,
    cols: u32,
    rows: u32,
    sess: &mut SessionState,
) -> Result<(), String> {
    let mut channel = session
        .channel_open_session()
        .await
        .map_err(|e| format!("session channel: {e}"))?;

    channel
        .request_pty(true, SESSION_TERM, cols, rows, 0, 0, &[])
        .await
        .map_err(|e| format!("pty request: {e}"))?;
    channel
        .request_shell(true)
        .await
        .map_err(|e| format!("shell request: {e}"))?;

    // Both requests asked the server for a reply: consume exactly the two
    // confirmations in order, so a failure names the right request and a
    // confirmation is never mistaken for session data.
    for what in ["pty", "shell"] {
        match channel.wait().await {
            Some(russh::ChannelMsg::Success) => {}
            Some(russh::ChannelMsg::Failure) => {
                let _ = channel.close().await;
                return Err(format!("remote refused the {what} request"));
            }
            _ => {
                let _ = channel.close().await;
                return Err(format!(
                    "connection closed awaiting the {what} confirmation"
                ));
            }
        }
    }

    let (tell_tx, tell_rx) = tokio_mpsc::unbounded_channel::<SessionTell>();
    let (input_tx, input_rx) = tokio_mpsc::unbounded_channel::<Vec<u8>>();
    let (death_tx, death_rx) = tokio_mpsc::unbounded_channel::<()>();

    // Dedicated stdin writer (invariant #4's pattern, borrowed from
    // gterm-pty's make_writer): raw bytes only, in its own task so entering
    // input can never block the op loop. The write half lives in this task:
    // resize tells go out as `window_change` on the same channel, ordered
    // behind pending stdin writes. On End (or a dead channel) the task stops,
    // closes the channel and exits; the reader then reports the death.
    let (mut read_half, write_half) = channel.split();
    let mut writer = write_half.make_writer();
    let mut tell_rx = tell_rx;
    let mut input_rx = input_rx;
    tokio::spawn(async move {
        loop {
            tokio::select! {
                maybe = input_rx.recv() => match maybe {
                    Some(bytes) => {
                        if writer.write_all(&bytes).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                },
                maybe = tell_rx.recv() => match maybe {
                    Some(SessionTell::Resize(c, r)) => {
                        let _ = write_half.window_change(c, r, 0, 0).await;
                    }
                    Some(SessionTell::End) | None => break,
                },
            }
        }
        let _ = write_half.close().await;
    });

    // Reader: forward output to the UI until the channel has no more
    // messages (the remote closed the session or the connection dropped),
    // then signal the watcher.
    let read_events = events.clone();
    tokio::spawn(async move {
        loop {
            match read_half.wait().await {
                Some(russh::ChannelMsg::Data { data }) => {
                    let _ = read_events.send(SshEvent::Output(data.to_vec()));
                }
                Some(russh::ChannelMsg::ExtendedData { data, .. }) => {
                    let _ = read_events.send(SshEvent::Output(data.to_vec()));
                }
                Some(russh::ChannelMsg::ExitStatus { .. }) => {}
                Some(russh::ChannelMsg::Eof) => {}
                Some(russh::ChannelMsg::WindowAdjusted { .. }) => {}
                Some(_) => {}
                None => break,
            }
        }
        let _ = death_tx.send(());
    });

    // Watcher: the single teardown owner for a remote-initiated close. Drop
    // the app-side queues (the writer task exits) and tell the op loop, which
    // clears the state and reports SessionClosed. On an app-requested End the
    // op loop already cleared state, so the late death is a no-op there.
    let died_op_tx = op_tx.clone();
    let mut death_rx = death_rx;
    let watcher_input_tx = input_tx.clone();
    let watcher_tell_tx = tell_tx.clone();
    tokio::spawn(async move {
        if death_rx.recv().await.is_some() {
            // Drop this watcher's handles: when the op loop's own handles are
            // gone too (open session), the writer task exits and stdin closes.
            drop(watcher_input_tx);
            drop(watcher_tell_tx);
            let _ = died_op_tx.send(SshOp::SessionDied);
        }
    });

    sess.open = true;
    sess.input_tx = Some(input_tx);
    sess.tell_tx = Some(tell_tx);
    let _ = events.send(SshEvent::SessionStarted);
    Ok(())
}

/// Ends the live session on the app's behalf (EndSession op): tell the writer
/// task to stop and close the channel, clear the op loop's state immediately,
/// and report SessionClosed synchronously with the op (D3 — status line now,
/// scrollback kept, reconnect from the ssh dialog). The channel close echoes
/// back as a no-op `SessionDied`, so a quick reconnect is never blocked on
/// the round trip.
async fn end_session(sess: &mut SessionState, events: &Sender<SshEvent>) {
    if let Some(tell) = sess.tell_tx.take() {
        let _ = tell.send(SessionTell::End);
    }
    sess.open = false;
    sess.input_tx = None;
    let _ = events.send(SshEvent::SessionClosed);
}

async fn exec(
    session: &mut client::Handle<ClientHandler>,
    events: &Sender<SshEvent>,
    cmd: &str,
) -> Result<(), String> {
    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| format!("channel: {e}"))?;
    let _ = events.send(SshEvent::ExecStarted(cmd.to_string()));
    channel
        .exec(true, cmd)
        .await
        .map_err(|e| format!("exec: {e}"))?;
    let mut code = 0i32;
    let mut closed = false;
    let mut channel = channel;
    while !closed {
        match channel.wait().await {
            Some(russh::ChannelMsg::Data { data }) => {
                let _ = events.send(SshEvent::Output(data.to_vec()));
            }
            Some(russh::ChannelMsg::ExtendedData { data, .. }) => {
                let _ = events.send(SshEvent::Output(data.to_vec()));
            }
            Some(russh::ChannelMsg::ExitStatus { exit_status }) => {
                code = exit_status as i32;
            }
            Some(russh::ChannelMsg::Eof) => {}
            Some(russh::ChannelMsg::Close) => closed = true,
            None => closed = true,
            _ => {}
        }
    }
    let _ = events.send(SshEvent::ExecDone(code));
    Ok(())
}

async fn upload(
    session: &mut client::Handle<ClientHandler>,
    events: &Sender<SshEvent>,
    local_path: &str,
    remote_dir: &str,
) -> Result<(), String> {
    let mut file = tokio::fs::File::open(local_path)
        .await
        .map_err(|e| format!("open {local_path}: {e}"))?;
    let total = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let file_name = Path::new(local_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "upload.bin".to_string());

    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| format!("channel: {e}"))?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| format!("sftp subsystem: {e}"))?;
    let sftp = SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| format!("sftp: {e}"))?;

    // "." resolves to the login cwd; use it when no explicit dir given.
    let dir = if remote_dir.is_empty() || remote_dir == "." {
        sftp.canonicalize(".").await.unwrap_or_default()
    } else {
        remote_dir.to_string()
    };
    let remote_path = format!("{}/{}", dir.trim_end_matches('/'), file_name);

    let mut remote = sftp
        .open_with_flags(
            &remote_path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await
        .map_err(|e| format!("open remote {remote_path}: {e}"))?;

    let mut sent: u64 = 0;
    let mut buf = vec![0u8; 32 * 1024];
    let mut last_report = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .await
            .map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            break;
        }
        remote
            .write_all(&buf[..n])
            .await
            .map_err(|e| format!("write: {e}"))?;
        sent += n as u64;
        if sent - last_report >= 64 * 1024 {
            last_report = sent;
            let _ = events.send(SshEvent::UploadProgress { total, sent });
        }
    }
    remote.shutdown().await.map_err(|e| format!("close: {e}"))?;
    let _ = events.send(SshEvent::UploadProgress { total, sent });
    let _ = events.send(SshEvent::UploadDone(remote_path));
    Ok(())
}

// Re-export for the app crate.
pub use crate::target::{SshConfig, SshTarget, expand_home, parse_target, resolve};
