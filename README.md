# gterm

A personal macOS terminal emulator in Rust: Warp-style command blocks, a
pinned input box, tabs, a file viewer with syntax-highlighted previews, SSH
with sftp drag & drop — 100% native (egui, no webviews), no cloud, no
telemetry.

## What it looks like

- **Top bar** — custom macOS traffic lights (close / minimize / maximize,
  drag anywhere on the empty bar to move the window, double-click to
  maximize), sidebar toggle, tools menu, centered global search
  ("Search sessions, agents, files..."), download / inbox / avatar on the
  right.
- **Left sidebar (~330px, collapsible)** — "Search tabs..." input with a
  filter button and a "+" button, then one card per tab: terminal icon,
  title (last command or cwd, ellipsized), ⌘1..⌘9 shortcut hint, cwd line,
  git branch line. The active tab gets a lighter background and a border.
- **Main area** — a session chip row (user@host · shell version · cwd ·
  git branch), then a vertical scroll of **command blocks**, then the
  **pinned input box** at the bottom.
- **File viewer (⌘E or the download icon)** — tree of the session cwd; a
  click opens a read-only preview with full syntax highlighting.

## Blocks

Every command execution is one card, separated by a 1px divider — never a
raw continuous stream. Each card has a header

```
●  user@host   zsh 5.9   ~/dev/gterm   git:(main*)   (3.277s)
```

followed by the typed command in bold and the output below. Non-zero exit
codes paint a red indicator on the card's left edge and a red status dot.
Clicking a card selects it (blue-gray wash) and shows a ⋮ button plus a
scroll-to-bottom button. The ⋮ / right-click menu:

```
Copy ⌘C · Copy command ⇧⌘C · Copy output ⌥⇧⌘C
Copy prompt · Copy working directory · Copy git branch
─────────────────────────────────────────────
Share block ⇧⌘S · Share session
─────────────────────────────────────────────
Save as workflow ⌘S
─────────────────────────────────────────────
Find within block ⌘F · Toggle block filter ⌥⇧F · Toggle bookmark ⌘B
─────────────────────────────────────────────
Scroll to top of block ⇧⌘↑ · Scroll to bottom of block ⇧⌘↓
─────────────────────────────────────────────
Rerun
```

Copy always comes from the block's stored snapshot, never by re-reading the
screen. "Save as workflow" appends to `~/.config/gterm/workflows.toml`.

While you scroll up, a floating ↓ pill jumps back to the bottom. Alt-screen
apps (vim, htop, less) take over the main area as a full-bleed raw grid and
hand it back when they exit; mouse tracking (SGR) and bracketed paste are
passed through, so fzf inline and vim behave.

## Troubleshooting

If gterm ever heats up or eats RAM, run it with diagnostics and share the
log — it prints startup info, per-60-frame timings, PTY queue depths and
slow drains:

```sh
cargo build --release -p gterm
GTERM_DEBUG=1 ./target/release/gterm 2>gterm.log
```

The same pipeline can be driven headlessly (no window) to isolate shell vs
GUI load — `drain_max` should stay in the low milliseconds and `queue`
under the 8 MB cap even while flooding:

```sh
cargo run --release -p gterm --example headless -- 10          # idle shell
cargo run --release -p gterm --example headless -- 10 /bin/bash # pick a shell
GTERM_HEADLESS_FLOOD=1 cargo run --release -p gterm --example headless -- 10 /bin/bash
```

## The input box

The bottom card is gterm's own rendering of the live prompt zone. **Your
shell prompt is left untouched by default**: zle keeps doing what it is
best at — history (↑/↓), tab completion, multiline editing — and the card
renders whatever the shell echoed (your prompt glyph included). Ghost
autosuggestions are drawn from your executed-command history; press → at
the end of the line to accept. On SSH tabs (exec channels take whole
commands) the app owns a small line editor with history navigation instead.

For the pure Warp look (`❯` chevron, no shell prompt inside the card) opt
in with `blank_prompt = true` in the config. **Default is off** because
prompt frameworks (powerlevel10k, starship, ...) can fight a forced blank
prompt and spin redrawing.

## Keyboard

| Shortcut | Action |
| --- | --- |
| ⌘T / ⌘W | new tab / close tab |
| ⌘1..⌘9 | switch tab |
| ⌘F | find in session (⇧⏎ previous match) |
| ⌥⇧F | toggle block filter (only matching blocks render) |
| ⌘E | toggle file viewer |
| ⌘B | toggle bookmark on selected/last block |
| ⌘S / ⇧⌘S | save workflow / share block as markdown |
| ⇧⌘C / ⌥⇧⌘C | copy command / copy output |
| ⇧⌘↑ / ⇧⌘↓ | scroll to top/bottom of block |
| ⌘↑ / ⌘↓ | scroll to top/bottom |
| ⌘Q | quit |

Everything else goes to the shell, including Ctrl keys and (on Linux/BSD)
Alt-as-Meta prefixes.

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
blank_prompt = false
```

## Architecture

```
crates/
  gterm-core/   Pure logic, no I/O: grid model (ring scrollback with stable
                absolute line numbers, real alternate-screen buffer, mouse
                tracking modes), vte ANSI performer, OSC 133 block tracker
                with prompt heuristics fallback, pure block-layout geometry,
                TOML config. Fully unit-tested; behavior lives here.
  gterm-pty/    portable-pty session + ZDOTDIR shim that injects the zsh
                shell integration without touching user dotfiles. Reader
                thread streams chunks (EOF = empty chunk); writes are
                mutex-guarded.
  gterm-ssh/    russh client on a private tokio runtime thread: exec
                streaming, sftp upload, ssh_config resolution, agent auth,
                known_hosts learn-on-first-use with MITM rejection.
  gterm/        eframe/egui app. One Session per tab (PTY or SSH); Warp
                chrome split into ui/ modules: topbar, sidebar, chips,
                blocks (cards, headers, menus), input (pinned prompt box),
                find, fileview (syntect highlighting), menu, toast, icons
                (hand-drawn vector icons, no icon font).
```

Data flow: `PTY/SSH bytes -> gterm-core Term (vte) -> Grid + BlockTracker ->
gterm-core Layout (pure geometry) -> ui/blocks renders cards; copy always
comes from block snapshots, never by re-reading the screen`.

### Architecture decisions

1. **egui (eframe) for chrome, painter-level control for the terminal.**
   Panels give the top bar / sidebar / file viewer for free; the grid and
   block cards are drawn manually per styled run, so block geometry and hit
   testing come from one pure layout (`gterm-core::layout`), unit-tested
   without a window.

2. **Own grid on top of the `vte` parser crate.** Our grid keeps a
   `VecDeque` scrollback with absolute line indices plus a real alternate
   screen buffer; blocks store `(start_abs, end_abs)` and snapshot their
   text at close time, so blocks survive scroll eviction (invariant #2 in
   AGENTS.md).

3. **OSC 133 as the primary block source, heuristics only as fallback.**
   The zsh integration is auto-injected through a ZDOTDIR shim that sources
   the user's real `.zshenv`/`.zshrc` and then appends the gterm hooks —
   the user's dotfiles are never modified. The hook emits `133;A` (prompt
   start with `cwd=...;git=branch:dirty` metadata, and blanks the prompt so
   the app owns input visuals), `133;B`+`133;C` on preexec (B carries the
   command), `133;D;<code>` on the next precmd. Without integration, a
   conservative prompt-marker heuristic brackets blocks. OSC events always
   override heuristics.

4. **The shell stays the line editor.** Warp-style "own editor with
   completion" means reimplementing zle; instead gterm owns the *rendering*
   of the input (pinned card, caret, ghost suggestions) and forwards
   keystrokes, so history, completion and multiline keep native shell
   behavior. SSH tabs use an app-owned single-line editor because exec
   channels take whole commands.

5. **russh, not spawning /usr/bin/ssh.** In-process connection means the
   exec output and the sftp upload are ours to schedule: uploads run as a
   background tokio task with progress events, never blocking the UI thread
   (invariant #4). Auth order: ssh-agent identities, then unencrypted
   identity files from ssh_config. Host keys use the user's
   `~/.ssh/known_hosts` (learn on first use; reject on key change).

6. **SSH exec output renders as regular blocks.** gterm prints a synthetic
   `ssh $ cmd` prompt line and feeds synthetic OSC 133 events around the
   exec stream, so remote commands get the same copy/rerun UX (rerun goes
   back over SSH).

7. **Config is TOML with total defaults.** Missing file = working defaults
   (`SF Mono`, dark, 10k scrollback). Values are clamped, not rejected.

## Tests

```sh
cargo test --workspace
cargo test -p gterm-pty -- --ignored   # live PTY smoke test (needs a shell)
```

Tests pin expected behavior first and are never modified to pass
(AGENTS.md). Pure logic (grid, ANSI, alt screen, mouse modes, blocks,
layout geometry, heuristics, config, ssh target parsing, session helpers)
is fully covered; I/O paths have a live PTY smoke test.

## Roadmap

- [x] MVP: pty + renderer + blocks + git prompt
- [x] MVP: SSH exec + sftp drag & drop
- [x] Warp chrome: top bar, sidebar, tabs, block cards, pinned input,
      find/filter, file viewer, alt-screen raw mode
- [ ] Splits / panes
- [ ] Configurable keybindings + theme palettes
- [ ] Phase 2: AI block integration (local provider, output back into the
      block)
