# gterm

A personal macOS terminal emulator in Rust: Warp-style blocks, fast git
prompt, SSH with sftp drag & drop — 100% native (egui/wgpu, no webviews),
no cloud, no telemetry.

## Status: MVP

Working: local zsh pane with OSC 133 shell integration, block grouping with
per-block copy menu (output / command / both / rerun), git branch + dirty
badge on blocks, mouse line selection + copy, scrollback, live PTY resize,
SSH exec into block output, remote interactive SSH sessions (PTY + shell
channel per tab: `ssh host` at the local prompt opens one; keys, resize and
alt-screen ride the same grid, one living session block until it closes),
sftp drag & drop upload with progress, an always-visible SSH status bar
(dot + state word + last-event reason) with an explicit manual reconnect
(Reconnect button / ⌘K, both opening the pre-filled Connect dialog) — no
silent auto-reconnect, no swallowed SSH errors.

Known gaps (tracked for phase 2): no tabs/splits, no configurable
keybindings yet, paste is plaintext only, block menu copy uses the egui
clipboard path, SSH blocks don't inherit the remote git state.

## Build & run

```sh
cargo run --release -p gterm
```

Config (optional): `~/.config/gterm/config.toml`

```toml
font_family = "SF Mono"   # falls back to Menlo
font_size = 13.0
theme = "dark"
scrollback = 10000
shell = "zsh"
block_headers = true
```

## Architecture

```
crates/
  gterm-core/   Pure logic, no I/O: grid model (ring scrollback with stable
                absolute line numbers), vte ANSI performer, OSC 133 block
                tracker with prompt heuristics fallback, TOML config.
                16 unit tests pin the behavior here.
  gterm-pty/    portable-pty session + ZDOTDIR shim that injects the zsh
                shell integration without touching user dotfiles. Reader
                thread streams chunks; writes are mutex-guarded.
  gterm-ssh/    russh client on a private tokio runtime thread: interactive
                session channel (request_pty + request_shell, stdin
                forwarding, window_change resize), exec streaming, sftp
                upload, ssh_config resolution, agent auth, known_hosts
                learn-on-first-use with MITM rejection.
  gterm/        eframe/egui app: grid renderer (styled runs per line),
                block chrome (rounded outline + command chip + exit dot +
                git badge), copy/rerun popup menu, selection, key/mouse
                handling, drag & drop upload.
```

Data flow: `PTY/SSH bytes -> gterm-core Term (vte) -> Grid + BlockTracker ->
app renders grid and block overlays; 'Copy output' serves the block's stored
snapshot first and falls back to the grid's still-living portion of the
block's line range only when no snapshot was retained (invariant #2; the
command lines never copy)`.

Every non-applicable action in the block menu renders disabled, never hidden
(a session block's Rerun, Copy output on a block with no output region, Copy
command + output without a stored snapshot).

### Architecture decisions

1. **egui (eframe) over wgpu/Metal instead of hand-rolled Core Text.**
   Retained widgets give menus, text fields and windows for free; the grid
   itself is drawn manually (one painter.text call per styled run), so we
   keep full control of cell layout while egui handles windowing/IME.
   Startup budget (<100 ms) is dominated by window creation either way.

2. **Own grid on top of the `vte` parser crate.** Reusing alacritty's grid
   would fight its model when mapping blocks to absolute lines. Our grid
   keeps a `VecDeque` scrollback with absolute line indices; blocks store
   `(start_abs, end_abs)` and snapshot their text at close time, so blocks
   survive scroll eviction (invariant #2 in AGENTS.md).

3. **OSC 133 as the primary block source, heuristics only as fallback.**
   The zsh integration is auto-injected through a ZDOTDIR shim that sources
   the user's real `.zshenv`/`.zshrc` and then appends the gterm hooks —
   the user's dotfiles are never modified. The hook emits `133;A` (prompt
   start, with `git=branch:dirty` metadata), `133;B`+`133;C` on preexec,
   `133;D;<code>` on the next precmd. Without integration, a conservative
   prompt-marker heuristic brackets blocks (accepts a false-positive risk
   only in fallback mode). OSC events always override heuristics.

4. **russh, not spawning /usr/bin/ssh.** In-process connection means the
   session, the exec output and the sftp upload are ours to schedule: the
   session's stdin writer, resize and output reader and the sftp upload
   each run as background tokio tasks with progress events, never
   blocking the UI thread (invariant #4). Auth order: ssh-agent identities,
   then unencrypted identity files from ssh_config. Host keys use the
   user's `~/.ssh/known_hosts` (learn on first use; reject on key change).

5. **SSH output renders into the same terminal grid.** gterm prints a
   synthetic `ssh $ cmd` prompt line and feeds synthetic OSC 133 events
   around the exec stream, so remote commands show up as regular blocks
   with the same copy/rerun UX. An interactive session (PTY + shell
   channel) is one living block instead: `ssh host` at the prompt opens
   it, heuristic bracketing is suspended while it runs and the block
   closes when the session ends (rerun disabled for it).

6. **The status bar shows the connection, not silence.** gterm-ssh emits
   typed state events (`Connecting` / `Connected` / `AuthFailed`,
   `HostKeyChanged`, `Error`, `Closed`); a pure state machine in `gterm`
   derives the bar's state and last-reason text each frame, so every
   failure — including the host-key refusal — is legible without opening
   logs. Reconnect is manual only, through the pre-filled Connect dialog.
   The password never reaches the bar (the machine consumes typed events,
   never credential strings).

7. **Keyboard focus is surrendered at every overlay close.** No widget is
   ever granted focus (no hidden TextEdit — a focused TextEdit routes macOS
   KeyDown through AppKit IME, which hung the window); instead the focused
   widget's id is surrendered when the block menu, the SSH dialog or the
   log window closes, so `handle_keys`' gate (`focused().is_none()`) passes
   and the next keystroke reaches the shell. Escape closes the block menu
   and is consumed — no `\x1b` leaks to the PTY from the close itself.
   Every new overlay routes its close through the same shared helper.

8. **Config is TOML with total defaults.** Missing file = working defaults
   (`SF Mono`, dark, 10k scrollback). Values are clamped, not rejected.

## Tests

```sh
cargo test --workspace
cargo test -p gterm-pty -- --ignored   # live PTY smoke test (needs a shell)
```

Tests pin expected behavior first and are never modified to pass
(AGENTS.md). Pure logic (grid, ANSI, blocks, heuristics, config, ssh
target parsing) is fully covered; I/O paths have a live PTY smoke test.

## Roadmap

Tracked as GitHub issues + milestones (v0.1 → v0.4). The rule that got us
here: one step at a time, each step used for a full day on the real Mac
before the next lands. CI (fmt + clippy -D warnings + tests) guards every
push to main.

- [x] v0.1 — MVP rollback: pty + renderer + blocks + git prompt,
      SSH exec + sftp drag & drop (last verified build, 3496af6)
- [x] v0.1 — stability fixes carried over: no system-font fallback
      (startup freeze on macOS 27), build stamp on stderr
- [~] v0.2 — daily robustness: SSH auth/keyboard-interactive, remote
      interactive PTY session, visible connection state, focus after
      overlays (#2–#5 done), copy/rerun edge cases (#6 done), scrollback perf
      budget (#7) remains
- [ ] v0.3 — Warp look rebuilt in verified increments: top bar, sidebar
      tabs, block cards, pinned input, file viewer (#8)
- [ ] v0.4 — own features: sftp v2 (progress/cancel/queue), workflows
      palette, AI block integration with a local provider (#9–#11)
