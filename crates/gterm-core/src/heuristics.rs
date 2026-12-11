//! Prompt-line heuristics for shells without OSC 133 integration.
//!
//! Deliberately conservative: a false positive merges command output into a
//! block; a false negative just means no block until the next real prompt.
//!
//! Rule: a prompt marker (`$`, `%`, `#`, `❯`, `➜`, `»`) only counts when it
//! sits at the start of the line or right after a path-like character
//! (whitespace, `/`, `~`). This rejects program output like `cost: 42$` or
//! `END$` while accepting `~ $`, `user@host:~#`, `❯ cmd`.

const PROMPT_MARKERS: [&str; 7] = ["$", "%", "#", "❯", "➜", "»", "> "];

/// Position (byte index) just after the prompt marker on a prompt-looking
/// line, skipping spaces: where the typed command starts. `None` when the
/// line does not look like a prompt.
pub fn prompt_marker_pos(text: &str) -> Option<usize> {
    let trimmed = text.trim_end();
    if trimmed.is_empty() {
        return None;
    }
    let mut best: Option<usize> = None;
    for marker in PROMPT_MARKERS {
        if let Some(pos) = trimmed.rfind(marker) {
            let prev_ok = pos == 0
                || trimmed[..pos]
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace() || c == '/' || c == '~')
                    .unwrap_or(false);
            if prev_ok {
                let after = pos + marker.len();
                best = Some(match best {
                    Some(b) => b.max(after),
                    None => after,
                });
            }
        }
    }
    let start = best?;
    let rest = &text[start..];
    Some(start + (rest.len() - rest.trim_start().len()))
}

/// Heuristic: does this line look like a shell prompt?
pub fn looks_like_prompt(text: &str) -> bool {
    prompt_marker_pos(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_classic_prompts() {
        assert!(looks_like_prompt("~ $"));
        assert!(looks_like_prompt("~ $ ls -la"));
        assert!(looks_like_prompt("gtrabanco@mac ~ %"));
        assert!(looks_like_prompt("gtrabanco@mac ~/dev % cargo build"));
        assert!(looks_like_prompt("❯"));
        assert!(looks_like_prompt("❯ git status"));
        assert!(looks_like_prompt("➜  gterm git:(main)"));
        assert!(looks_like_prompt("server:~# "));
        assert!(looks_like_prompt("$ cat file"));
        assert!(looks_like_prompt("~/projects/gterm $"));
    }

    #[test]
    fn rejects_output_lines() {
        assert!(!looks_like_prompt(""));
        assert!(!looks_like_prompt("hello world"));
        assert!(!looks_like_prompt("  compiled 42 modules in 3.2s"));
        assert!(!looks_like_prompt("error: could not compile"));
        assert!(!looks_like_prompt("total 48"));
        assert!(!looks_like_prompt("cost: 42$"));
        assert!(!looks_like_prompt("END$"));
        assert!(!looks_like_prompt(
            "drwxr-xr-x  12 user  staff   384B Jan  1 10:00 ."
        ));
    }

    #[test]
    fn marker_pos_finds_command_start() {
        assert_eq!(prompt_marker_pos("~ $ ls -la"), Some(4));
        assert_eq!(prompt_marker_pos("❯ git status"), Some(4));
        assert_eq!(prompt_marker_pos("hello"), None);
        assert_eq!(prompt_marker_pos("~ $"), Some(3));
        assert_eq!(prompt_marker_pos("$ cat file"), Some(2));
    }

    #[test]
    fn marker_pos_skips_spaces() {
        assert_eq!(prompt_marker_pos("➜  gterm git:(main)"), Some(5));
    }
}
