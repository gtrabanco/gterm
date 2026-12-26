//! Pure SSH connection-state derivation for the tab's status bar.
//!
//! The state machine is fed the typed events from gterm-ssh (`SshEvent`)
//! and nothing else: no I/O, no locks, no error-string parsing (feature 03,
//! D2). The app renders the derived state; this module never touches UI
//! types (invariant AI-002: the UI never does I/O — the machine is a pure
//! pure derivation the bar reads each frame).

use gterm_ssh::SshEvent;

/// Connection state of the SSH surface, derived from typed events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ConnectionState {
    /// No client exists yet (app start).
    #[default]
    Idle,
    /// A connect attempt is in flight (event `Connecting`).
    Connecting,
    /// Authenticated and alive (events `Connected`).
    Connected,
    /// Authentication was refused (event `AuthFailed`). Terminal until the
    /// user reconnects: the trailing `Closed` must not overwrite it.
    AuthFailed,
    /// The known_hosts MITM guard refused the server key (event
    /// `HostKeyChanged`). Terminal until the user reconnects.
    HostKeyRejected,
    /// Not connected: dropped after being connected, or a connect attempt
    /// ended without authenticating (event `Closed`).
    Disconnected,
}

/// Status-dot semantic. The app maps it to theme colors — never color-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    Idle,
    Busy,
    Ok,
    Err,
}

/// The bar's state: the machine state plus the last event's reason text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionStatus {
    pub state: ConnectionState,
    /// Reason of the most recent event that carried one (a refusal text,
    /// the MITM guard note, or an operation error) — shown next to the word.
    pub reason: Option<String>,
}

impl ConnectionStatus {
    pub fn new() -> Self {
        Self::default()
    }

    /// One machine step per typed event. Exec/output/upload/session events
    /// do not move the connection machine.
    pub fn apply(&mut self, event: &SshEvent) {
        match event {
            SshEvent::Connecting => {
                self.state = ConnectionState::Connecting;
                self.reason = None;
            }
            SshEvent::Connected => {
                self.state = ConnectionState::Connected;
                self.reason = None;
            }
            SshEvent::AuthFailed { reason } => {
                self.state = ConnectionState::AuthFailed;
                self.reason = Some(reason.clone());
            }
            SshEvent::HostKeyChanged { note } => {
                self.state = ConnectionState::HostKeyRejected;
                self.reason = Some(note.clone());
            }
            SshEvent::Error(e) => {
                // A mid-session op error is visible on the bar without
                // ending the connection (S3: no error stays swallowed).
                self.reason = Some(e.clone());
            }
            SshEvent::Closed => match self.state {
                ConnectionState::Connected | ConnectionState::Connecting => {
                    self.state = ConnectionState::Disconnected;
                }
                // A refusal observed before the close stays readable on the
                // bar — the close is its epilogue, not a new state.
                _ => {}
            },
            _ => {}
        }
    }

    /// The state word shown in the bar (host key peeked and matched the
    /// old value, so the word repeats the guard's own phrase).
    pub fn word(&self) -> &'static str {
        match self.state {
            ConnectionState::Idle => "idle",
            ConnectionState::Connecting => "connecting",
            ConnectionState::Connected => "connected",
            ConnectionState::AuthFailed => "auth failed",
            ConnectionState::HostKeyRejected => "host key changed",
            ConnectionState::Disconnected => "disconnected",
        }
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Failure/lost states offer the manual reconnect affordance (D3).
    pub fn failure(&self) -> bool {
        matches!(
            self.state,
            ConnectionState::AuthFailed
                | ConnectionState::HostKeyRejected
                | ConnectionState::Disconnected
        )
    }

    pub fn dot(&self) -> Dot {
        match self.state {
            ConnectionState::Idle => Dot::Idle,
            ConnectionState::Connecting => Dot::Busy,
            ConnectionState::Connected => Dot::Ok,
            _ => Dot::Err,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth_failed_event() -> SshEvent {
        SshEvent::AuthFailed {
            reason: "authentication failed: wrong password — 2 attempts".to_string(),
        }
    }

    fn host_key_event() -> SshEvent {
        SshEvent::HostKeyChanged {
            note: "host key changed; refusing connection".to_string(),
        }
    }

    #[test]
    fn connecting_arrives_before_connected_and_is_shown() {
        // AC1 machine part: Connecting is derived from the typed event
        // before Connected arrives.
        let mut s = ConnectionStatus::new();
        assert_eq!(s.state, ConnectionState::Idle);
        s.apply(&SshEvent::Connecting);
        assert_eq!(s.state, ConnectionState::Connecting);
        assert_eq!(s.word(), "connecting");
        assert_eq!(s.dot(), Dot::Busy);
        assert_eq!(s.reason(), None);
        // Connected has not arrived — the state stays Connecting.
        assert!(!s.failure());
        s.apply(&SshEvent::Connected);
        assert_eq!(s.state, ConnectionState::Connected);
        assert_eq!(s.word(), "connected");
        assert_eq!(s.dot(), Dot::Ok);
    }

    #[test]
    fn auth_failure_shows_the_honest_reason() {
        // AC2 machine part: the refusal text travels verbatim to the bar.
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&auth_failed_event());
        assert_eq!(s.state, ConnectionState::AuthFailed);
        assert_eq!(s.word(), "auth failed");
        assert_eq!(
            s.reason(),
            Some("authentication failed: wrong password — 2 attempts")
        );
        assert_eq!(s.dot(), Dot::Err);
        assert!(s.failure());
    }

    #[test]
    fn host_key_refusal_is_a_named_security_visible_state() {
        // AC3 machine part: the MITM guard text reaches the state verbatim.
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&host_key_event());
        assert_eq!(s.state, ConnectionState::HostKeyRejected);
        assert_eq!(s.word(), "host key changed");
        assert_eq!(s.reason(), Some("host key changed; refusing connection"));
        assert_eq!(s.dot(), Dot::Err);
        assert!(s.failure());
    }

    #[test]
    fn closed_after_connected_derives_disconnected() {
        // AC4 machine part: a dropped session derives Disconnected (from
        // which the bar offers Reconnect) — no reconnect is ever scheduled.
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&SshEvent::Connected);
        s.apply(&SshEvent::Output(b"out".to_vec()));
        assert_eq!(s.state, ConnectionState::Connected);
        s.apply(&SshEvent::Closed);
        assert_eq!(s.state, ConnectionState::Disconnected);
        assert_eq!(s.word(), "disconnected");
        assert!(s.failure());
        // Unrelated events never revive the connection by themselves.
        s.apply(&SshEvent::Output(b"more".to_vec()));
        s.apply(&SshEvent::SessionStarted);
        assert_eq!(s.state, ConnectionState::Disconnected);
    }

    #[test]
    fn closed_after_connecting_carries_the_last_error_reason() {
        // S3: a generic connect failure is not swallowed — its reason lands
        // on the bar (the Closed that follows never blanks it).
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&SshEvent::Error(
            "connect: Connection refused (os error 61)".to_string(),
        ));
        assert_eq!(
            s.reason(),
            Some("connect: Connection refused (os error 61)")
        );
        s.apply(&SshEvent::Closed);
        assert_eq!(s.state, ConnectionState::Disconnected);
        assert_eq!(
            s.reason(),
            Some("connect: Connection refused (os error 61)")
        );
    }

    #[test]
    fn failure_states_are_sticky_through_closed() {
        // A refusal observed before the close stays readable: the bar shows
        // `auth failed` + reason after the trailing Closed, not a bare
        // `disconnected` that would erase the cause.
        let mut auth = ConnectionStatus::new();
        auth.apply(&auth_failed_event());
        auth.apply(&SshEvent::Closed);
        assert_eq!(auth.state, ConnectionState::AuthFailed);
        assert_eq!(
            auth.reason(),
            Some("authentication failed: wrong password — 2 attempts")
        );

        let mut host = ConnectionStatus::new();
        host.apply(&host_key_event());
        host.apply(&SshEvent::Closed);
        assert_eq!(host.state, ConnectionState::HostKeyRejected);
        assert_eq!(host.reason(), Some("host key changed; refusing connection"));
    }

    #[test]
    fn mid_session_error_is_visible_without_ending_the_connection() {
        // S3/S4: op errors reach the bar (last-event reason) while the
        // connection stays alive.
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&SshEvent::Connected);
        s.apply(&SshEvent::Error("exec: command not found".to_string()));
        assert_eq!(s.state, ConnectionState::Connected);
        assert_eq!(s.reason(), Some("exec: command not found"));
    }

    #[test]
    fn session_and_exec_events_do_not_move_the_connection() {
        let mut s = ConnectionStatus::new();
        s.apply(&SshEvent::Connecting);
        s.apply(&SshEvent::Connected);
        for ev in [
            SshEvent::ExecStarted("ls".to_string()),
            SshEvent::Output(b"bytes".to_vec()),
            SshEvent::ExecDone(0),
            SshEvent::UploadProgress { total: 10, sent: 5 },
            SshEvent::UploadDone("f".to_string()),
            SshEvent::SessionStarted,
            SshEvent::SessionClosed,
        ] {
            s.apply(&ev);
            assert_eq!(s.state, ConnectionState::Connected);
        }
    }

    #[test]
    fn reconnect_affordance_only_on_failure_states() {
        // D3: Reconnect is offered exactly when the connection is gone.
        for (ev, offered) in [
            (None, false),
            (Some(SshEvent::Connecting), false),
            (Some(SshEvent::Connected), false),
            (Some(auth_failed_event()), true),
            (Some(host_key_event()), true),
            (Some(SshEvent::Closed), true),
        ] {
            let mut s = ConnectionStatus::new();
            if let Some(ev) = ev {
                s.apply(&SshEvent::Connecting);
                s.apply(&SshEvent::Connected);
                if !matches!(ev, SshEvent::Closed) {
                    // Failure events replace the fictional alive state; the
                    // plain Closed drops a connected one.
                    s = ConnectionStatus::new();
                    s.apply(&SshEvent::Connecting);
                }
                s.apply(&ev);
            }
            assert_eq!(s.failure(), offered, "state {:?}", s.state);
        }
    }
}
