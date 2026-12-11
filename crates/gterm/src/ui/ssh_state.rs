//! SSH handshake lifecycle shared by the session model and the UI.

/// Persistent connection state for an SSH tab. Rendered as a banner (see
/// `GtermApp::ssh_status_ui`) instead of a 4-second toast, so slow connects
/// and failures are never silent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshConnectionState {
    /// TCP/KEX/auth in progress, shown until Connected/Error.
    Connecting,
    /// Handshake done; exec/upload channels serving.
    Connected,
    /// Auth, transport, or timeout error; the session is dead.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_distinguishable_and_carry_errors() {
        assert_ne!(SshConnectionState::Connecting, SshConnectionState::Connected);
        let s = SshConnectionState::Failed("connect box: timed out".into());
        assert_eq!(s, SshConnectionState::Failed("connect box: timed out".into()));
        assert_ne!(
            s,
            SshConnectionState::Failed("other error".into()),
            "error text is part of the state identity"
        );
    }
}
