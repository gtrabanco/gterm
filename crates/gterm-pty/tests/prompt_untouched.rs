//! The shell integration must never rewrite the user's prompt. gterm v0.1
//! renders the grid as-is: if the integration blanked PS1, the pane shows a
//! bare stream with no prompt glyph (regression fixed after the v0.1
//! rollback) and the Warp input box that motivated blanking is gone.

use gterm_pty::ZSH_INTEGRATION;

#[test]
fn integration_never_touches_the_prompt() {
    // The whole point of the fix: no prompt variable is rewritten.
    assert!(
        !ZSH_INTEGRATION.contains("PS1="),
        "integration must not set PS1; the user's prompt is theirs"
    );
    assert!(
        !ZSH_INTEGRATION.contains("PS2="),
        "integration must not set PS2"
    );
    assert!(
        !ZSH_INTEGRATION.contains("RPS1="),
        "integration must not set RPS1"
    );

    // Block bracketing still fully wired.
    assert!(ZSH_INTEGRATION.contains("133;A"));
    assert!(ZSH_INTEGRATION.contains("133;B"));
    assert!(ZSH_INTEGRATION.contains("133;C"));
    assert!(ZSH_INTEGRATION.contains("133;D"));
    assert!(ZSH_INTEGRATION.contains("precmd __gterm_command_done"));
    assert!(ZSH_INTEGRATION.contains("precmd __gterm_prompt_start"));
    assert!(ZSH_INTEGRATION.contains("preexec __gterm_command_start"));
}
