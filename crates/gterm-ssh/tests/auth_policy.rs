//! Pinned behaviour for the non-interactive auth policy: the retry cap (S3)
//! and the distinguishable failure kinds (S1). Pure logic — no SSH server.

use gterm_ssh::auth::{
    AuthFailure, AuthPolicy, MAX_AUTH_ATTEMPTS, failure_kind_line, failure_message,
    failure_message_after_attempts,
};

#[test]
fn retry_cap_is_three_attempts() {
    assert_eq!(MAX_AUTH_ATTEMPTS, 3);
    assert_eq!(AuthPolicy::default().max_attempts, MAX_AUTH_ATTEMPTS);
}

#[test]
fn no_password_and_wrong_password_are_different_kinds() {
    let no_password = failure_message(AuthFailure::NoPasswordConfigured);
    let wrong = failure_message(AuthFailure::WrongPassword);
    assert_ne!(no_password, wrong);
    assert!(
        no_password.contains("no password configured"),
        "{no_password}"
    );
    assert!(wrong.contains("wrong password"), "{wrong}");
    assert!(wrong.contains("user or password incorrect"), "{wrong}");
}

#[test]
fn failure_kind_line_is_stable_copy() {
    assert_eq!(
        failure_kind_line(AuthFailure::NoPasswordConfigured),
        "no password configured"
    );
    assert_eq!(
        failure_kind_line(AuthFailure::WrongPassword),
        "wrong password"
    );
    assert_eq!(
        failure_kind_line(AuthFailure::KeyboardInteractiveRefused),
        "keyboard-interactive authentication refused"
    );
}

#[test]
fn attempts_are_bounded_before_any_network_work() {
    let mut policy = AuthPolicy::default();
    assert!(policy.attempt() && policy.attempt() && policy.attempt());
    assert!(!policy.attempt(), "the cap must stop further attempts");
    assert_eq!(policy.attempts_used(), MAX_AUTH_ATTEMPTS);
}

#[test]
fn the_cap_is_what_reports_the_attempt_count() {
    assert_eq!(
        failure_message_after_attempts(Some(AuthFailure::WrongPassword), 3),
        "authentication failed: wrong password — 3 attempts"
    );
    assert_eq!(
        failure_message_after_attempts(Some(AuthFailure::NoPasswordConfigured), 1),
        "authentication failed: no password configured"
    );
    assert_eq!(
        failure_message_after_attempts(None, 0),
        "authentication failed: too many authentication attempts (max 3)"
    );
}
