# Feature map

> **Seeded at bootstrap, maintained by the lane's docs step.** One row per
> user-facing flow, seeded from the repository evidence (README §Status,
> `crates/gterm/src/app.rs`); every unit that adds, changes or removes a
> user-facing flow updates its row in the same change.

Why this exists: the repository is judged by the jobs it does for its users,
and a flow nobody can name is a flow nobody can verify. The map is the
shortest answer to what exists, how a user reaches it, and what evidence
demonstrates it.

A row whose evidence cell is empty is the honest state of a flow nobody has
verified yet: write it `none — <why>` rather than leaving a placeholder, and
let the lane's docs step earn the evidence later. The evidence driver for this
project is **manual**: captures are produced by the owner on the Mac (the
sandbox cannot run the GUI), so an `artifact: screenshot` criterion fails
closed with `manual:` until the owner attaches the capture.

## The map

```text
feature-map@1
```

| flow | what-exists | how-a-user-reaches-it | evidence | status |
|---|---|---|---|---|
| Local zsh pane with OSC 133 blocks | a working shell session whose output is grouped into blocks with headers | open gterm → shell starts via ZDOTDIR shim | `cargo test -p gterm-pty -- --ignored` live PTY smoke test; owner capture on the Mac (`manual:`) | shipped |
| Per-block copy menu | copy a block's output (snapshot first, grid fallback while any of the block's lines still live — never empty with visible output; wrapped/multi-line commands drop their whole command region), command, or both; rerun the command on the block's own channel (local PTY `command + \r`, SSH-origin blocks `SshOp::Exec`); non-applicable actions render disabled, never hidden | click a block → popup menu | `cargo test -p gterm-core` (`copy_output_*` tests: snapshot primary, eviction fallback, fully-gone empty, multi-line drop, huge-output trim, no output, UTF-8/emoji, session block, heuristic block) + `cargo test -p gterm` (`rerun_routes_by_block_origin`, menu disabled-render pins, ⌘C-no-selection through `copy_output`); owner capture (`manual:`) | shipped |
| Git branch + dirty badge | each block shows the branch and dirty state active at prompt time | automatic, from `133;A;git=branch:dirty` metadata | `git_metadata_attached_to_blocks`, `prompt_metadata_carries_cwd_and_git_into_blocks` (`crates/gterm-core/src/blocks/tests.rs`) | shipped |
| Mouse line selection + copy | select lines with the mouse, copy the selection | drag over output → ⌘C | owner capture (`manual:` — no automated test pins selection) | shipped |
| Scrollback + live resize | ring-buffer scrollback with stable absolute line numbers; window resize keeps the grid glued | scroll / resize the window | `wrap_and_scrollback`, `grid_text_range_and_eviction` (`crates/gterm-core/src/term/tests.rs`) | shipped |
| SSH exec into block output | run a remote command and get its output as a regular block with copy/rerun | SSH dialog → exec a command | `crates/gterm-ssh` unit tests; owner capture (`manual:`) | shipped |
| sftp drag & drop upload | drop a file onto the window → background upload with progress | drag a file from Finder onto the gterm window | `crates/gterm-ssh/src/client.rs` upload task; owner capture (`manual:`) | shipped |
| SSH connection state + manual reconnect | always-visible bottom status bar (dot + state word + last-event reason, hover for full text); Reconnect button / ⌘K open the pre-filled Connect dialog — no auto-reconnect | connect to a host (or fail: wrong password / changed key) → read the bar; Reconnect / ⌘K from a failed state | `cargo test -p gterm connection_state` (9 derivation tests) + app pump tests (`auth_failure_lands_on_the_bar_in_one_pump`, `reconnect_opens_the_dialog_with_the_destination_prefilled`); visible-bar layout owner capture (`manual:`) | shipped |
| Keyboard focus returns after overlays | after closing the block menu (button, outside click, Escape), the SSH dialog (✕, Connect) or the log window's Dismiss, no widget holds egui focus and the next keystroke reaches the shell; Escape closes the menu without leaking `\x1b` | click a block → open the menu → Escape → type; close the SSH dialog → type | `cargo test -p gterm` — 12 focus decision tests (`close_menu_button_surrenders_focus`, `escape_with_menu_open_closes_and_consumes`, `escape_with_menu_open_closes_without_forwarding_bytes`, `keys_besides_escape_still_reach_the_shell_while_the_menu_is_open`, `other_keys_and_no_menu_do_not_claim_the_escape_close`, `ssh_dialog_open_still_blocks_terminal_keys`, `ssh_dialog_close_uses_the_same_helper`, `dismiss_close_uses_the_same_helper`, `outside_click_close_surrenders_focus`, `every_close_site_routes_through_the_single_close_path`, `menu_button_close_path_leaves_the_next_key_to_the_shell`, `dialog_close_returns_the_next_keystroke_to_the_shell`); visible typing-after-overlay owner capture (`manual:`) | shipped |
| Config via TOML | optional `~/.config/gterm/config.toml`; missing file = working defaults, values clamped | create/edit the config file | `crates/gterm-core/src/config.rs` unit tests (defaults + clamping) | shipped |
| Tabs / splits | not built — v0.3 scope | — | roadmap #8 | planned |
| Configurable keybindings | not built — phase 2 scope | — | roadmap #10 | planned |
