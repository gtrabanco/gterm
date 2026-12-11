//! Async SSH client on a background tokio runtime. The UI talks to it over
//! plain channels; events come back over `std::sync::mpsc` (invariant #4).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use russh::keys::PublicKeyOrCertificate;
use russh::keys::agent::client::AgentClient;
use russh::keys::PrivateKeyWithHashAlg;
use russh::{client, Disconnect};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc as tokio_mpsc;

use crate::target::ResolvedTarget;

#[derive(Debug, Clone)]
pub enum SshEvent {
    Connected,
    /// An exec started; the app prints a synthetic prompt line for the block.
    ExecStarted(String),
    Output(Vec<u8>),
    ExecDone(i32),
    UploadProgress { total: u64, sent: u64 },
    UploadDone(String),
    Error(String),
    Closed,
}

#[derive(Debug, Clone)]
pub enum SshOp {
    Exec(String),
    /// Upload a local file to a remote directory (path or "." for cwd).
    Upload { local_path: String, remote_dir: String },
    Close,
}

struct ClientHandler {
    /// Hosts are learned on first use; a key mismatch is rejected. Personal
    /// tool trade-off: no interactive prompt for MVP.
    known_hosts: PathBuf,
    host: String,
    port: u16,
    errors: Vec<String>,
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
            if existing
                .lines()
                .any(|l| l.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
                    == format!("{} {}", self.host, self.port))
            {
                self.errors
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
    /// and later events arrive on `events`.
    pub fn start(target: ResolvedTarget, events: Sender<SshEvent>) -> Self {
        let (op_tx, op_rx) = tokio_mpsc::unbounded_channel();
        let thread = std::thread::Builder::new()
            .name("gterm-ssh".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("tokio runtime");
                rt.block_on(async move {
                    if let Err(e) = run(target, op_rx, events.clone()).await {
                        let _ = events.send(SshEvent::Error(e));
                        let _ = events.send(SshEvent::Closed);
                    }
                });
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
    mut op_rx: tokio_mpsc::UnboundedReceiver<SshOp>,
    events: Sender<SshEvent>,
) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let known_hosts = Path::new(&home).join(".ssh").join("known_hosts");

    let addr = (target.host.as_str(), target.port);
    // Bounded connect+auth: an unreachable host must fail loudly in seconds,
    // not park the silent UI for the kernel's TCP timeout (~75s+).
    const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
    let connect = async {
        let config = Arc::new(client::Config::default());
        let handler = ClientHandler {
            known_hosts: known_hosts.clone(),
            host: target.host.clone(),
            port: target.port,
            errors: Vec::new(),
        };
        let mut session = client::connect(config, addr, handler)
            .await
            .map_err(|e| format!("connect {}: {e}", target.host))?;
        authenticate(&mut session, &target, &home)
            .await
            .map_err(|e| format!("auth {}: {e}", target.host))?;
        Ok::<_, String>(session)
    };
    let mut session = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return Err(e),
        Err(_) => {
            return Err(format!(
                "connect {}: timed out after {}s",
                target.host,
                CONNECT_TIMEOUT.as_secs()
            ))
        }
    };

    let _ = events.send(SshEvent::Connected);

    while let Some(op) = op_rx.recv().await {
        match op {
            SshOp::Exec(cmd) => {
                if let Err(e) = exec(&mut session, &events, &cmd).await {
                    let _ = events.send(SshEvent::Error(e));
                }
            }
            SshOp::Upload { local_path, remote_dir } => {
                if let Err(e) = upload(&mut session, &events, &local_path, &remote_dir).await {
                    let _ = events.send(SshEvent::Error(e));
                }
            }
            SshOp::Close => {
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
) -> Result<(), String> {
    // 1. ssh-agent identities.
    if let Ok(mut agent) = AgentClient::connect_env().await {
        if let Ok(identities) = agent.request_identities().await {
            for identity in identities {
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
    }
    // 2. Config/default identity files, unencrypted only.
    for idf in &target.identity_files {
        let path = crate::target::expand_home(idf, home);
        let key = match russh::keys::load_secret_key(&path, None) {
            Ok(k) => k,
            Err(_) => continue, // missing or passphrase-protected
        };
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
    Err(format!(
        "no authentication method worked for {}@{}:{}",
        target.user, target.host, target.port
    ))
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
    while !closed {        match channel.wait().await {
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
    let total = file
        .metadata()
        .await
        .map(|m| m.len())
        .unwrap_or(0);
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
    let remote_path = format!(
        "{}/{}",
        dir.trim_end_matches('/'),
        file_name
    );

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
        let n = file.read(&mut buf).await.map_err(|e| format!("read: {e}"))?;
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
    remote
        .shutdown()
        .await
        .map_err(|e| format!("close: {e}"))?;
    let _ = events.send(SshEvent::UploadProgress { total, sent });
    let _ = events.send(SshEvent::UploadDone(remote_path));
    Ok(())
}

// Re-export for the app crate.
pub use crate::target::{parse_target, resolve, expand_home, SshConfig, SshTarget};
