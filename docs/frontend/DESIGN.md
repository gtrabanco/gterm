# Design / visual system *(optional)*

> Kept at upgrade (2026-12-19) because the v0.3 objective rebuilds the visual
> surface (issue #8): top bar, sidebar tabs, block cards, pinned input, file
> viewer — each increment lands with one day of real use. Fill as the system
> materializes; nothing here authorizes code.

## Principles

- **Warp-style blocks, native speed.** The command block is the unit of UI;
  chrome (borders, badges, toolbar) never blocks input or repaint.
- **100% native.** Everything renders via egui/wgpu — no webviews, no HTML,
  no abstraction for non-macOS platforms.
- **Response budget over polish.** A freeze costs more than a rough edge
  (the v0.1 rollback decision set this precedence); visual increments ride
  behind the perf budget, never ahead of it.
- **SF Mono, ⌘-shortcuts, zsh conventions.** macOS-first by charter.

## Tokens

- Font: SF Mono (default), sizes and colors live in the app config
  (`~/.config/gterm/config.toml`, clamped values — see gterm-core's config
  module). No hardcoded colors outside config defaults.
- Spacing/keyboard shortcuts live with the input map in the `gterm` crate;
  document the token source here when v0.3 lands the system.

## Components & patterns

- **Blocks** — prompt/command/output bracketed by OSC 133 (primary source,
  heuristics fallback; see the architecture invariants AI-002 and the
  block-guide document `docs/architecture/ARCHITECTURE.md`).
- **Overlays** — SSH connection state, sftp progress: reported over channels,
  rendered on the UI thread's frame loop (the UI never does I/O).
-Increments land one at a time with a full day of real use before the next
  (issue #8's rule; the roadmap's v0.3 row owns the order).
