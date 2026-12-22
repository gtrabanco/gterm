//! Auth policy for the non-interactive SSH flow: how many attempts are made
//! and how a failure is named to the user. Pure logic — no I/O, so it is
//! unit-testable without an SSH server.

/// Maximum number of authentication attempts per connection. Three is the
/// conventional allowance (OpenSSH's `NumberOfPasswordPrompts` is 3); the cap
/// guarantees a wrong credential can never spin in a silent loop.
pub const MAX_AUTH_ATTEMPTS: usize = 3;

/// How many keyboard-interactive info-requests a single login may answer.
/// One-shot by design: the server asks once, we answer once, we never re-prompt.
pub const MAX_KEYBOARD_INTERACTIVE_PROMPTS: usize = 1;

/// The reason an authentication attempt did not succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    /// No password was supplied for this connection and no key-based method
    /// worked. Distinguishable from a wrong password on purpose (S1).
    NoPasswordConfigured,
    /// A password was supplied and the server rejected it.
    WrongPassword,
    /// The server offered keyboard-interactive but the flow did not complete.
    KeyboardInteractiveUnsupported,
    /// Every allowed attempt was used without success.
    AttemptsExhausted,
}

/// Decision state for one connection's authentication. `attempt()` is the only
/// way to consume an attempt, so the cap cannot be bypassed by a caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthPolicy {
    pub max_attempts: usize,
    pub keyboard_interactive_single_shot: bool,
    pub max_keyboard_interactive_prompts: usize,
    used: usize,
}

impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            max_attempts: MAX_AUTH_ATTEMPTS,
            keyboard_interactive_single_shot: true,
            max_keyboard_interactive_prompts: MAX_KEYBOARD_INTERACTIVE_PROMPTS,
            used: 0,
        }
    }
}

impl AuthPolicy {
    /// Consumes one attempt. Returns `false` once the cap is reached, which is
    /// the caller's signal to stop authenticating and report the failure.
    pub fn attempt(&mut self) -> bool {
        if self.used >= self.max_attempts {
            return false;
        }
        self.used += 1;
        true
    }

    /// Attempts consumed so far.
    pub fn attempts_used(&self) -> usize {
        self.used
    }

    /// Whether a further keyboard-interactive info-request may be answered.
    pub fn keyboard_interactive_prompts_left(&self) -> usize {
        if self.keyboard_interactive_single_shot {
            self.max_keyboard_interactive_prompts
        } else {
            usize::MAX
        }
    }
}

/// Short copy naming the failure kind — the phrase the status window shows.
pub fn failure_kind_line(failure: AuthFailure) -> &'static str {
    match failure {
        AuthFailure::NoPasswordConfigured => "no password configured",
        AuthFailure::WrongPassword => "wrong password",
        AuthFailure::KeyboardInteractiveUnsupported => {
            "keyboard-interactive authentication refused"
        }
        AuthFailure::AttemptsExhausted => "too many authentication attempts",
    }
}

/// Full status text for a failure: the kind is always present so the user can
/// tell "no password configured" from "wrong password" (S1).
pub fn failure_message(failure: AuthFailure) -> String {
    match failure {
        AuthFailure::NoPasswordConfigured => {
            "authentication failed: no password configured".to_string()
        }
        AuthFailure::WrongPassword => {
            "authentication failed: wrong password (user or password incorrect?)".to_string()
        }
        AuthFailure::KeyboardInteractiveUnsupported => {
            "authentication failed: keyboard-interactive authentication refused".to_string()
        }
        AuthFailure::AttemptsExhausted => format!(
            "authentication failed: too many authentication attempts (max {MAX_AUTH_ATTEMPTS})"
        ),
    }
}

/// The final text for a connection that exhausted its attempts: names the last
/// concrete kind when there is one, otherwise the cap itself (S3).
pub fn failure_message_after_attempts(last: Option<AuthFailure>, attempts: usize) -> String {
    match last {
        Some(kind) if attempts >= MAX_AUTH_ATTEMPTS => {
            format!("{} (after {attempts} attempts)", failure_message(kind))
        }
        Some(kind) => failure_message(kind),
        None => failure_message(AuthFailure::AttemptsExhausted),
    }
}
