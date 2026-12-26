use super::*;
use crate::term::Term;

/// Feeds bytes, then delivers the events they produced with the grid state
/// as of that chunk — exactly what the app loop does.
fn step(term: &mut Term, tracker: &mut BlockTracker, bytes: &[u8]) {
    term.advance(bytes);
    let events = term.take_events();
    tracker.on_events(&events, term.grid());
}

/// Runs full prompt/command/output/finish cycles the way the injected zsh
/// integration does.
fn run_osc_cycle(commands: &[(&str, &str, i32)], extra_prompt: &str) -> (BlockTracker, Term) {
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    for (cmd, output, code) in commands {
        step(
            &mut term,
            &mut tracker,
            format!("\x1b]133;A{extra_prompt}\x07").as_bytes(),
        );
        step(&mut term, &mut tracker, b"~ $ ");
        step(&mut term, &mut tracker, b"\x1b]133;B\x07");
        step(&mut term, &mut tracker, cmd.as_bytes());
        step(&mut term, &mut tracker, b"\x1b]133;C\x07");
        let crlf_output = output.replace('\n', "\r\n");
        step(
            &mut term,
            &mut tracker,
            format!("\r\n{crlf_output}\r\n").as_bytes(),
        );
        step(
            &mut term,
            &mut tracker,
            format!("\x1b]133;D;{code}\x07").as_bytes(),
        );
    }
    (tracker, term)
}

// ---- feature 05 (issue #6): Block::copy_output — one copy decision ----
// Snapshot primary; grid fallback over the stored range skipping the
// evicted prefix; empty only when every line is gone. S1's criterion: no
// block whose 'Copy output' returns empty while any of its output is
// visible.

#[test]
fn copy_output_snapshot_is_primary_with_command_region_dropped() {
    // Snapshot present: copy serves the stored text minus the `cmd_lines`
    // command lines — output only — never touching the grid.
    let (tracker, _term) = run_osc_cycle(&[("ls -la", "file1\nfile2", 0)], "");
    let b = &tracker.blocks()[0];
    assert!(b.text.is_some());
    assert_eq!(b.output_from_snapshot(), "file1\nfile2");
}

#[test]
fn copy_output_falls_back_to_still_living_grid_lines() {
    // Snapshot None (range evicted before close) but output lines still
    // in the ring: copy rebuilds the surviving portion, command lines
    // dropped, evicted prefix skipped, empty only when fully gone.
    let mut term = Term::new(10, 3, 2);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ ");
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"old");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    // 40 output lines through a 2-line scrollback: the close-time
    // text_range covers rows whose start is already gone -> text None.
    for i in 0..40 {
        step(&mut term, &mut tracker, format!("out{i}\r\n").as_bytes());
    }
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = tracker.blocks()[0].clone();
    assert_eq!(b.text, None, "precondition: close-time snapshot lost");
    // The surviving tail reconstructs: every still-living output line of
    // the block's range copies, in order, without interior loss — while
    // the evicted prefix never reappears. The exact first surviving row
    // is the ring's state at close; the tail always ends at out39.
    let copied = b.copy_output(term.grid());
    let nums: Vec<u32> = copied
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.strip_prefix("out").unwrap().parse().unwrap())
        .collect();
    assert!(!nums.is_empty(), "visible output copies non-empty");
    assert_eq!(*nums.last().unwrap(), 39, "tail is verbatim to the end");
    assert_eq!(nums[0], 39 - (nums.len() as u32 - 1), "no interior loss");
}

#[test]
fn copy_output_empty_only_when_every_line_is_gone() {
    // The declared end state: after later blocks push the first block's
    // whole range out of the ring, copy is empty — never a panic.
    let mut term = Term::new(10, 3, 2);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ ");
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    for i in 0..40 {
        step(&mut term, &mut tracker, format!("out{i}\r\n").as_bytes());
    }
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = tracker.blocks()[0].clone();
    // Ten later blocks push the first block's rows out of the 2-line ring.
    for i in 0..10 {
        step(
            &mut term,
            &mut tracker,
            format!("\x1b]133;A\x07$ l{i}\x1b]133;C\x07\r\nx{i}\r\n\x1b]133;D;0\x07").as_bytes(),
        );
    }
    assert_eq!(
        b.copy_output(term.grid()),
        "",
        "every line evicted -> empty"
    );
}

#[test]
fn copy_output_multiline_typed_command_copies_output_only() {
    // S2 multilínea edge through the real wrap path: a long command on a
    // 20-col terminal wraps into 3 storage lines and close records
    // cmd_lines = 3 (INV-004); the copy drops all three and serves the
    // output lines only.
    let mut term = Term::new(20, 24, 1000);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ ");
    step(
        &mut term,
        &mut tracker,
        b"for i in 1 2 3; do echo i=$i; done\r\n",
    );
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    step(&mut term, &mut tracker, b"i=1\r\ni=2\r\ni=3\r\n");
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = tracker.blocks()[0].clone();
    assert_eq!(b.command, "for i in 1 2 3; do echo i=$i; done");
    assert!(
        b.text.as_deref().unwrap().contains("echo i=$i;"),
        "wrapped command lines are storage lines in the snapshot"
    );
    assert_eq!(b.cmd_lines, 2, "INV-004: grid wrap = storage lines");
    assert_eq!(b.copy_output(term.grid()), "i=1\ni=2\ni=3", "output only");
}

#[test]
fn copy_output_serves_snapshot_trim_on_huge_output() {
    // S2 recorte edge: the snapshot's close-time trim (text_range tail over
    // a tiny ring) is the declared trim — copy serves it verbatim.
    let mut term = Term::new(30, 3, 2);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ seq 50\r\n");
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    for i in 0..50 {
        step(&mut term, &mut tracker, format!("{i}\r\n").as_bytes());
    }
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = tracker.blocks()[0].clone();
    let copied = b.copy_output(term.grid());
    // The close-time trim is the declared trim: the surviving numbered
    // lines copy verbatim, consecutively, ending at the block's last.
    let nums: Vec<u32> = copied
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.parse().unwrap())
        .collect();
    assert!(nums.len() >= 3, "huge output keeps a real tail: {copied:?}");
    assert_eq!(*nums.last().unwrap(), 49, "tail verbatim to the end");
    assert_eq!(nums[0], 49 - (nums.len() as u32 - 1), "no interior loss");
}

#[test]
fn copy_output_no_output_block_stays_empty_without_panicking() {
    // S2 bloque sin salida: no output between C and D; the close trims the
    // blank tail so the snapshot is prompt+command only; copy is empty.
    let (tracker, _term) = run_osc_cycle(&[("true", "", 0)], "");
    let b = &tracker.blocks()[0];
    assert_eq!(b.exit_code, Some(0));
    assert_eq!(b.output_from_snapshot(), "");
}

#[test]
fn copy_output_carries_utf8_and_emoji_verbatim() {
    // S2 UTF-8/emoji: snapshot cells carry chars; copy returns them intact.
    let (tracker, _term) = run_osc_cycle(&[("echo hola", " español ✓ 🌮", 0)], "");
    let b = &tracker.blocks()[0];
    assert_eq!(b.output_from_snapshot(), " español ✓ 🌮");
}

#[test]
fn copy_output_session_block_keeps_its_output() {
    // D2 session block through one decision: after close, copy serves the
    // region after the typed command line; the infra prompt line is part
    // of the command region, the session output is not eaten. Calibration
    // identity with CommandStart (INV-004): open_session_block's
    // cmd_end_hint lands on the last typed row, not the blank row below.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    tracker.set_bracketing_enabled(false);
    step(&mut term, &mut tracker, b"\x1b]133;A\x07~ $ ssh host\r\n");
    let id = tracker.open_session_block("ssh host", term.grid());
    step(&mut term, &mut tracker, b"remote output line\r\n");
    tracker.close_session_block(term.grid());
    let b = tracker
        .blocks()
        .iter()
        .find(|b| b.id == id)
        .unwrap()
        .clone();
    assert_eq!(b.output_from_snapshot(), "remote output line");
}

#[test]
fn heuristic_blocks_route_through_copy_output() {
    // The fallback source serves the same decision: copy is output-only.
    let (tracker, _term) = {
        let mut term = Term::new(80, 24, 1000);
        let mut tracker = BlockTracker::new();
        step(&mut term, &mut tracker, b"~ $ ");
        step(&mut term, &mut tracker, b"ls -la");
        step(&mut term, &mut tracker, b"\r\n");
        step(&mut term, &mut tracker, b"total 0");
        step(&mut term, &mut tracker, b"\r\n");
        step(&mut term, &mut tracker, b"~ $ ");
        (tracker, term)
    };
    let blocks = tracker.blocks();
    assert_eq!(blocks[0].source, BlockSource::Heuristic);
    assert_eq!(blocks[0].output_from_snapshot(), "total 0");
}

#[test]
fn osc_blocks_capture_command_exit_and_text() {
    let (tracker, term) = run_osc_cycle(&[("ls -la", "file1\nfile2", 0)], "");
    let blocks = tracker.blocks();
    assert_eq!(blocks.len(), 1);
    let b = &blocks[0];
    assert_eq!(b.command, "ls -la");
    assert_eq!(b.exit_code, Some(0));
    assert_eq!(b.state, BlockState::Finished);
    assert_eq!(b.source, BlockSource::Osc);
    let text = b.text.as_deref().unwrap();
    assert!(text.starts_with("~ $ ls -la"));
    assert!(text.contains("file1"));
    assert!(text.contains("file2"));
    assert_eq!(b.output_from_snapshot(), "file1\nfile2");
    // The block ends before the line the next prompt will print on.
    assert_eq!(b.end_abs, 2);
    assert_eq!(term.grid().cursor_abs(), b.end_abs + 1);
}

#[test]
fn multiple_blocks_stay_in_order() {
    let (tracker, _) = run_osc_cycle(
        &[
            ("echo one", "one", 0),
            ("false", "", 1),
            ("echo three", "three", 0),
        ],
        "",
    );
    let blocks = tracker.blocks();
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0].command, "echo one");
    assert_eq!(blocks[1].command, "false");
    assert_eq!(blocks[1].exit_code, Some(1));
    assert_eq!(blocks[1].state, BlockState::Failed);
    assert_eq!(blocks[2].command, "echo three");
    assert!(blocks[0].end_abs < blocks[1].start_abs);
    assert!(blocks[1].end_abs < blocks[2].start_abs);
}

#[test]
fn git_metadata_attached_to_blocks() {
    let (tracker, _) = run_osc_cycle(&[("ls", "", 0)], ";git=feature/blocks:0");
    let b = &tracker.blocks()[0];
    assert_eq!(
        b.git,
        Some(GitInfo {
            branch: "feature/blocks".into(),
            dirty: false
        })
    );
}

#[test]
fn heuristic_fallback_brackets_blocks() {
    // No OSC at all: plain prompt output, like a shell without integration.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    for (cmd, output) in [("ls -la", "total 0"), ("echo hi", "hi")] {
        step(&mut term, &mut tracker, b"~ $ ");
        step(&mut term, &mut tracker, cmd.as_bytes());
        step(&mut term, &mut tracker, b"\r\n");
        step(&mut term, &mut tracker, output.as_bytes());
        step(&mut term, &mut tracker, b"\r\n");
    }
    // Heuristic blocks close when the next prompt line appears; the second
    // block stays open until then.
    assert!(!tracker.saw_osc());
    // First block is closed when the second prompt line appears.
    let blocks = tracker.blocks();
    assert!(!blocks.is_empty(), "expected at least one heuristic block");
    assert_eq!(blocks[0].source, BlockSource::Heuristic);
    assert_eq!(blocks[0].command, "ls -la");
    let text = blocks[0].text.as_deref().unwrap();
    assert!(text.starts_with("~ $ ls -la"));
    assert!(text.contains("total 0"));
    assert!(blocks[0].exit_code.is_none());
}

#[test]
fn heuristic_ignores_output_that_looks_like_prompt_markers() {
    // Common false positive: lines ending in `$` inside heredocs or prices.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    // Prompt, command `cat file`, output lines without prompt markers,
    // then a new prompt which must close the block.
    step(&mut term, &mut tracker, b"$ cat file\r\n");
    step(&mut term, &mut tracker, b"cost: 42$\r\n");
    step(&mut term, &mut tracker, b"$ next\r\n");
    let blocks = tracker.blocks();
    // The first prompt line at abs 0 is a prompt with command "cat file";
    // "cost: 42$" is output, not a prompt; "$ next" is the next prompt.
    let b0 = &blocks[0];
    assert_eq!(b0.command, "cat file");
    let text = b0.text.as_deref().unwrap();
    assert!(text.contains("cost: 42$"), "output inside block");
    assert!(!text.contains("next"), "next prompt not inside block");
}

#[test]
fn osc_takes_precedence_over_heuristics() {
    let (_tracker, _) = run_osc_cycle(&[("ls", "", 0)], "");
    // Even though output contains a line that looks like a prompt, OSC wins.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    step(
        &mut term,
        &mut tracker,
        b"\x1b]133;A\x07~ $ \x1b]133;B\x07echo weird\x1b]133;C\x07\r\n",
    );
    step(&mut term, &mut tracker, b"some $ prompt-ish line\r\n");
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let blocks = tracker.blocks();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].source, BlockSource::Osc);
    // Bare 133;B recovered the command from the grid at the recorded cursor.
    assert_eq!(blocks[0].command, "echo weird");
    assert!(blocks[0].text.as_deref().unwrap().contains("prompt-ish"));
}

#[test]
fn copy_output_when_command_line_wraps() {
    // A long command wraps over two lines; block text starts at the prompt.
    // Real flow: user types (zle echoes), presses Enter, then the hook emits
    // 133;B with the cursor already on the fresh line.
    let mut term = Term::new(20, 24, 1000);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ ");
    step(
        &mut term,
        &mut tracker,
        b"echo a-very-long-command-value\r\n",
    );
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    step(&mut term, &mut tracker, b"ok\r\n");
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = &tracker.blocks()[0];
    let text = b.text.as_deref().unwrap();
    // The snapshot keeps the visual wrap; the command field is unwrapped.
    assert!(text.contains("a-very-long-c"));
    assert!(text.contains("ommand-value"));
    assert_eq!(b.command, "echo a-very-long-command-value");
    assert!(text.contains("ok"));
}

#[test]
fn empty_block_text_when_lines_scrolled_out() {
    // Extreme case: block range evicted from a tiny scrollback.
    let mut term = Term::new(10, 3, 2);
    let mut tracker = BlockTracker::new();
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    step(&mut term, &mut tracker, b"$ ");
    step(&mut term, &mut tracker, b"\x1b]133;B\x07");
    step(&mut term, &mut tracker, b"old");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07");
    // Push > scrollback lines of output.
    for i in 0..40 {
        step(&mut term, &mut tracker, format!("out{i}\r\n").as_bytes());
    }
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    let b = &tracker.blocks()[0];
    assert_eq!(b.text, None);
    assert_eq!(b.command, "old");
}

#[test]
fn prompt_metadata_carries_cwd_and_git_into_blocks() {
    let (tracker, _) = run_osc_cycle(&[("pwd", "/repo/sub", 0)], ";cwd=/repo/sub;git=main:1");
    let b = &tracker.blocks()[0];
    assert_eq!(b.cwd.as_deref(), Some("/repo/sub"));
    assert_eq!(b.git.as_ref().unwrap().branch, "main");
    assert!(b.git.as_ref().unwrap().dirty);
}

#[test]
fn prompt_zone_reports_idle_prompt_line() {
    let (mut tracker, mut term) = run_osc_cycle(&[("ls", "a", 0)], "");
    assert!(tracker.prompt_zone().is_none(), "no prompt seen yet");
    step(&mut term, &mut tracker, b"\x1b]133;A\x07");
    let zone = tracker.prompt_zone().expect("idle prompt zone");
    assert_eq!(zone, term.grid().cursor_abs());
}

#[test]
fn bracketing_gate_defaults_on_and_suppresses_heuristics_while_disabled() {
    // D2: the session window suspends the heuristic fallback; the gate is
    // additive and default-on, so a fresh tracker brackets as before.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    assert!(tracker.bracketing_enabled());
    tracker.set_bracketing_enabled(false);
    assert!(!tracker.bracketing_enabled());
    // Prompt-looking lines arriving while the gate is off create nothing.
    step(
        &mut term,
        &mut tracker,
        b"~ $ echo hi\r\nhi\r\n~ $ ls\r\ntotal 0\r\n",
    );
    assert!(
        tracker.blocks().is_empty(),
        "no heuristic blocks mid-session"
    );
    // Re-enabling restores the fallback for whatever arrives afterwards.
    tracker.set_bracketing_enabled(true);
    step(&mut term, &mut tracker, b"~ $ next\r\n");
    assert!(!tracker.blocks().is_empty());
}

#[test]
fn bracketing_gate_does_not_block_osc_blocks() {
    // The gate covers the heuristic pass only: OSC 133 stays primary.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    tracker.set_bracketing_enabled(false);
    step(&mut term, &mut tracker, b"\x1b]133;A\x07~ $ ");
    step(&mut term, &mut tracker, b"\x1b]133;B\x07echo x");
    step(&mut term, &mut tracker, b"\x1b]133;C\x07\r\nx\r\n");
    step(&mut term, &mut tracker, b"\x1b]133;D;0\x07");
    assert_eq!(tracker.blocks().len(), 1);
    assert_eq!(tracker.blocks()[0].source, BlockSource::Osc);
}

#[test]
fn session_block_opens_at_start_and_closes_at_end_with_rerun_disabled() {
    // D2/OB-5: an interactive session is one living block, closed when the
    // session ends; it is not an exec block, so rerun is disabled for it.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    tracker.set_bracketing_enabled(false);
    step(&mut term, &mut tracker, b"\x1b]133;A\x07~ $ ssh host\r\n");
    let id = tracker.open_session_block("ssh host", term.grid());
    assert!(!tracker.bracketing_enabled());
    // Session bytes land in the grid; no heuristic block appears even when
    // the remote prints prompt-looking lines.
    step(&mut term, &mut tracker, b"remote ~ $ vim file\r\n");
    assert_eq!(tracker.blocks().len(), 0, "session stays one living block");
    assert_eq!(tracker.open_block_id(), Some(id));
    // Close at session end: one block, rerun disabled, text snapshotted.
    tracker.close_session_block(term.grid());
    let blocks = tracker.blocks();
    assert_eq!(blocks.len(), 1);
    let b = &blocks[0];
    assert_eq!(b.id, id);
    assert_eq!(b.command, "ssh host");
    assert!(!b.rerun_enabled);
    assert!(b.text.as_deref().unwrap().contains("vim file"));
    assert!(tracker.open_block_id().is_none());
}

#[test]
fn exec_blocks_keep_rerun_enabled() {
    let (tracker, _) = run_osc_cycle(&[("ls", "a", 0)], "");
    assert!(tracker.blocks()[0].rerun_enabled);
}

#[test]
fn remote_alt_screen_passthrough_over_the_session_pipe() {
    // S4/OB-4: the remote DECSET 1049 switches the shared grid to the
    // alternate screen exactly like the local one, and the session block
    // stays the single living region while it is up.
    let mut term = Term::new(80, 24, 1000);
    let mut tracker = BlockTracker::new();
    tracker.set_bracketing_enabled(false);
    step(&mut term, &mut tracker, b"\x1b]133;A\x07~ $ ssh host\r\n");
    let id = tracker.open_session_block("ssh host", term.grid());
    // The tracker consumes the term events on every step; the alt-screen
    // flags are observable through the tracker-facing signal below.
    step(&mut term, &mut tracker, b"\x1b[?1049h");
    assert!(
        tracker.alt_screen(),
        "the session pipe surfaces DECSET 1049"
    );
    // Remote vim paints; nothing brackets while the gate is off.
    step(&mut term, &mut tracker, b"\x1b[2J\x1b[H~ vim remote ~\r\n");
    assert_eq!(tracker.blocks().len(), 0);
    assert_eq!(tracker.open_block_id(), Some(id));
    // Leaving the alt screen restores the primary grid.
    step(&mut term, &mut tracker, b"\x1b[?1049l");
    assert!(!tracker.alt_screen());
    tracker.close_session_block(term.grid());
    assert_eq!(tracker.blocks().len(), 1);
    assert!(tracker.blocks()[0].text.is_some());
}

#[test]
fn full_screen_remote_redraw_keeps_primary_region_intact() {
    // S2/S5 shape: a full-screen remote app repaints the alternate screen
    // over and over; the primary grid keeps the session region unbroken so
    // the session block snapshots honest text when the session ends.
    let mut term = Term::new(40, 10, 1000);
    let mut tracker = BlockTracker::new();
    tracker.set_bracketing_enabled(false);
    step(&mut term, &mut tracker, b"\x1b]133;A\x07~ $ ssh host\r\n");
    let id = tracker.open_session_block("ssh host", term.grid());
    step(&mut term, &mut tracker, b"\x1b[?1049h");
    for frame in 0..5 {
        step(
            &mut term,
            &mut tracker,
            format!("\x1b[2J\x1b[Hvim frame {frame}\r\n").as_bytes(),
        );
    }
    step(&mut term, &mut tracker, b"\x1b[?1049l");
    step(&mut term, &mut tracker, b"\r\nlogout\r\n");
    tracker.close_session_block(term.grid());
    let blocks = tracker.blocks();
    assert_eq!(blocks.len(), 1, "one session block, no mid-stream brackets");
    assert_eq!(blocks[0].id, id);
    assert_eq!(blocks[0].command, "ssh host");
    assert!(!blocks[0].rerun_enabled);
    let text = blocks[0].text.as_deref().unwrap();
    assert!(text.contains("ssh host"), "primary prompt line is kept");
    assert!(text.contains("logout"), "post-alt-screen output is inside");
}
