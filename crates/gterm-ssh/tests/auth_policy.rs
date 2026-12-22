//! Pinned behaviour for the non-interactive auth policy: retry cap (S3) and
//! the distinguishable failure kinds (S1). Pure logic — no SSH server.

use gterm_ssh::auth::{
    AuthFailure, AuthPolicy, MAX_AUTH_ATTEMPTS, failure_kind_line, failure_message,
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
    assert!(
        wrong.contains("user or password incorrect"),
        "wrong-password text names both causes: {wrong}"
    );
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
        failure_kind_line(AuthFailure::KeyboardInteractiveUnsupported),
        "keyboard-interactive authentication refused"
    );
}

#[test]
fn keyboard_interactive_prompt_is_one_shot() {
    let policy = AuthPolicy::default();
    assert!(policy.keyboard_interactive_single_shot);
    assert_eq!(policy.max_keyboard_interactive_prompts, 1);
}

#[test]
fn attempts_are_bounded_before_any_network_work() {
    let mut policy = AuthPolicy::default();
    assert!(policy.attempt());
    assert!(policy.attempt());
    assert!(policy.attempt());
    assert!(!policy.attempt(), "the cap must stop further attempts");
}
