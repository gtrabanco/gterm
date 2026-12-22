//! Auth policy for the non-interactive SSH flow: how many attempts are made
//! and how a failure is named to the user. Pure logic — no I/O, so it is
//! unit-testable without an SSH server.

/// Maximum number of authentication attempts that reach the server. Three is
/// the conventional allowance (OpenSSH's `NumberOfPasswordPrompts` is 3); the
/// cap guarantees a wrong credential can never spin in a silent loop.
pub const MAX_AUTH_ATTEMPTS: usize = 3;

/// How many keyboard-interactive info-requests a single login may answer.
/// One-shot by design: the server asks once, we answer once, we never re-prompt.
pub const MAX_KEYBOARD_INTERACTIVE_PROMPTS: usize = 1;

/// The reason an authentication attempt did not succeed. Each kind has its own
/// status text, so "no password configured" never reads as "wrong password".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    /// No password was supplied for this connection and no key-based method
    /// worked. Distinguishable from a wrong password on purpose (S1).
    NoPasswordConfigured,
    /// A password was supplied and the server rejected it.
    WrongPassword,
    /// The server offered keyboard-interactive but the exchange did not
    /// complete — including a second prompt, which the one-shot rule refuses.
    KeyboardInteractiveRefused,
    /// Every allowed attempt was used without success.
    AttemptsExhausted,
}

/// Decision state for one connection's authentication. `attempt()` is the only
/// way to consume an attempt, so the cap cannot be bypassed by a caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthPolicy {
    pub max_attempts: usize,
    used: usize,
}

impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            max_attempts: MAX_AUTH_ATTEMPTS,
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
}

/// Short copy naming the failure kind.
pub fn failure_kind_line(failure: AuthFailure) -> &'static str {
    match failure {
        AuthFailure::NoPasswordConfigured => "no password configured",
        AuthFailure::WrongPassword => "wrong password",
        AuthFailure::KeyboardInteractiveRefused => "keyboard-interactive authentication refused",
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
        AuthFailure::KeyboardInteractiveRefused => {
            "authentication failed: keyboard-interactive authentication refused".to_string()
        }
        AuthFailure::AttemptsExhausted => format!(
            "authentication failed: too many authentication attempts (max {MAX_AUTH_ATTEMPTS})"
        ),
    }
}

/// The text for a connection that ended without success: the last concrete kind
/// when there is one, plus how many attempts reached the server (S3).
pub fn failure_message_after_attempts(last: Option<AuthFailure>, attempts: usize) -> String {
    match last {
        Some(kind) if attempts > 1 => format!(
            "authentication failed: {} — {attempts} attempts",
            failure_kind_line(kind)
        ),
        Some(kind) => failure_message(kind),
        None => failure_message(AuthFailure::AttemptsExhausted),
    }
}
