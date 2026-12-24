# Architecture

gterm is a personal macOS terminal emulator: an egui/wgpu front end over a
strictly layered Rust workspace. The pattern is **layered with a pure core** —
the same shape the template calls hexagonal-lite: a deterministic core that
knows nothing about I/O, wrapped by adapters that own it.

Data flow: `PTY/SSH bytes -> gterm-core Term (vte Perform) -> Grid + BlockTracker
-> app renders grid, overlays block chrome, copies from block snapshots`.

## Modules / layers

The workspace is four crates (`Cargo.toml` members); the dependency direction
is `gterm` → `{gterm-pty, gterm-ssh}` → `gterm-core`, never sideways.

| Module / layer | Responsibility | May depend on | Must NOT depend on |
|---|---|---|---|
| `gterm-core` | Pure logic: grid model (ring scrollback with stable absolute line numbers), vte ANSI performer, OSC 133 block tracker with prompt-heuristics fallback, TOML config, SSH target parsing | nothing outside the crate | std::process, network, GPU, tokio, egui — **any I/O or UI** |
| `gterm-pty` | portable-pty wrapper + zsh shell integration (OSC 133) injected via a ZDOTDIR shim; owns the PTY reader thread | gterm-core | the UI crate, russh |
| `gterm-ssh` | russh-based SSH: connection, one interactive session channel per client (PTY + shell: `request_pty`/`request_shell`, stdin forwarding, `window_change` resize, remote-close watch), exec channel streaming, sftp upload as a background tokio task; progress over channels | gterm-core | the UI crate, portable-pty |
| `gterm` | The app (eframe/egui 0.38): rendering, input, block chrome UI, clipboard, window management | gterm-core, gterm-pty, gterm-ssh | any crate depending on gterm (nothing) |

## Dependency rules (invariants)

- `gterm-core` is pure: no `std::process`, no network, no GPU, no tokio.
  Deterministic given its inputs; every terminal and block semantic is
  testable here without a PTY. *(boundaries core-purity, ui-no-io —
  their enforcement lives in `ARCHITECTURAL_INVARIANTS.md` AI-001/AI-002 and
  `BOUNDARY_ENFORCEMENT.md`)*
- **The UI thread never does I/O.** PTY reads and SSH/sftp work happen on
  background threads/tasks that push events through channels; the egui thread
  only drains channels and paints.
- Copy always comes from block snapshots, never by re-reading the screen
  (block text is snapshotted at close time).
- **OSC 133 is the primary block source; heuristics are the fallback and may
  never override an OSC 133 block.**
- macOS-first, cross-platform by accident: SF Mono default font, ⌘-based
  shortcuts, zsh login shell. No abstractions for other OSes unless free.

## Diagram

```
            ┌───────────────────────────────────────────────┐
            │                  gterm (app)                  │
            │  egui/wgpu render · input · block chrome      │
            │  drains event channels, paints the grid       │
            └──────┬───────────────────────────┬────────────┘
                   │ gterm-core                │ gterm-core
            ┌──────▼─────────┐        ┌────────▼─────────┐
            │   gterm-pty    │        │   gterm-ssh      │
            │ portable-pty   │        │ russh (tokio)    │
            │ reader thread  │        │ session/exec/sftp│
            └──────┬─────────┘        └────────┬─────────┘
                   │ gterm-core                │ gterm-core
            ┌──────▼───────────────────────────▼────────────┐
            │                 gterm-core                    │
            │  grid · vte · OSC 133 tracker · config ·      │
            │  ssh target parsing  — NO I/O, NO UI          │
            └───────────────────────────────────────────────┘
```

## Promoting a decision

Unchanged from the scaffold: a `unit-only` decision stays in the unit folder's
`decisions.md`; a `cross-unit` decision is promoted to exactly one permanent
owner doc — this document (structure), `ARCHITECTURAL_INVARIANTS.md`
(long-lived checkable property), or `AGENTS.md` `## Inviolable rules` (a law
every session obeys) — and cited, never copied.
