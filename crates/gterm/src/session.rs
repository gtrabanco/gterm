//! Session window: the app-side state of a remote interactive SSH session.
//!
//! Pure state and forwarding decisions (no I/O), so the session window rules
//! — what to send to gterm-ssh, when to forward keys, when to resize the
//! remote PTY, how the living block opens and closes (D2/D4/D5) — are
//! pinned by tests without a running GUI.

use gterm_ssh::SshOp;

/// App-side state of the remote interactive session (D5).
pub struct SessionWindow {
    /// The session owns the keyboard and the grid's bracketing gate.
    active: bool,
    /// Last size sent to the remote PTY, so a resize is only sent on change.
    size: (u16, u16),
    /// The single living session block id (D2), while the session is open.
    block_id: Option<u64>,
}

impl SessionWindow {
    pub fn new() -> Self {
        Self {
            active: false,
            size: (0, 0),
            block_id: None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The op that starts a session at the current grid size (D4: the initial
    /// `request_pty` size is the grid's).
    pub fn start_op(&self, cols: u16, rows: u16) -> SshOp {
        SshOp::StartSession {
            cols: cols as u32,
            rows: rows as u32,
        }
    }

    /// `SessionStarted` arrived (D2): the session owns the keyboard, the
    /// heuristic gate is suspended, and the single living block is opened at
    /// `requested_cmd` (the command line the session was typed as). The size
    /// the PTY was opened with is remembered so the next resize only fires on
    /// an actual change.
    pub fn on_started(&mut self, cols: u16, rows: u16, block_id: u64) {
        self.active = true;
        self.size = (cols, rows);
        self.block_id = Some(block_id);
    }

    /// `SessionClosed` arrived (D3): the session stops owning the keyboard,
    /// the block closes and the gate is restored.
    pub fn on_closed(&mut self) -> bool {
        let was = self.active;
        self.active = false;
        self.block_id = None;
        self.size = (0, 0);
        was
    }

    /// A grid resize while a session is open (D4/S3): forward `window_change`
    /// only when the size actually changed from the last one sent.
    pub fn on_resize(&mut self, cols: u16, rows: u16) -> Option<SshOp> {
        if !self.active || (cols, rows) == self.size {
            return None;
        }
        self.size = (cols, rows);
        Some(SshOp::SessionResize {
            cols: cols as u32,
            rows: rows as u32,
        })
    }

    /// Keyboard bytes while a session is active (D5): only then are they
    /// forwarded as raw session input; exec tabs keep the PTY path.
    pub fn forward_keys(&self, bytes: &[u8]) -> Option<SshOp> {
        if !self.active || bytes.is_empty() {
            return None;
        }
        Some(SshOp::SessionInput(bytes.to_vec()))
    }
}

impl Default for SessionWindow {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_uses_the_current_grid_size() {
        let w = SessionWindow::new();
        assert_eq!(
            w.start_op(120, 36),
            SshOp::StartSession {
                cols: 120,
                rows: 36
            }
        );
        assert!(!w.is_active());
        assert!(w.forward_keys(b"x").is_none(), "no forwarding before start");
    }

    #[test]
    fn started_activates_and_resize_only_on_change() {
        let mut w = SessionWindow::new();
        w.on_started(120, 36, 7);
        assert!(w.is_active());
        assert_eq!(w.block_id, Some(7));
        // Same size as the PTY was opened with: nothing to send.
        assert_eq!(w.on_resize(120, 36), None);
        // A real change fires window_change once, then remembers it.
        assert_eq!(
            w.on_resize(100, 30),
            Some(SshOp::SessionResize {
                cols: 100,
                rows: 30
            })
        );
        assert_eq!(w.on_resize(100, 30), None);
    }

    #[test]
    fn keys_are_forwarded_only_while_active() {
        let mut w = SessionWindow::new();
        assert!(w.forward_keys(b"ls").is_none());
        w.on_started(80, 24, 1);
        assert_eq!(
            w.forward_keys(b"ls"),
            Some(SshOp::SessionInput(b"ls".to_vec()))
        );
        assert_eq!(w.forward_keys(b""), None);
        assert!(w.on_closed());
        assert!(w.forward_keys(b"ls").is_none());
        assert_eq!(w.on_resize(100, 30), None, "no resize after close");
    }

    #[test]
    fn closed_session_keeps_no_block() {
        let mut w = SessionWindow::new();
        w.on_started(80, 24, 4);
        assert!(w.block_id.is_some());
        assert_eq!(w.block_id, Some(4));
        w.on_closed();
        assert!(w.block_id.is_none());
        assert!(!w.is_active());
        // A second close is a no-op, so the app never double-closes a block.
        assert!(!w.on_closed());
    }
}
