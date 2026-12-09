# gterm — AGENTS.md

Personal macOS terminal emulator in Rust. Single-user project, no production
target audience. Optimize for: fast startup (<100ms), low memory (<100MB),
blocks like Warp, SSH + sftp drag & drop. Everything must be 100% native
(egui/wgpu rendering, no webviews, no HTML).

## Architecture

```
crates/
  gterm-core/   Pure logic: grid model, vte ANSI handler, block parser,
                config (TOML), ssh target parsing. No I/O, no UI, no tokio.
                Fully unit-tested; this is where behavior lives.
  gterm-pty/    portable-pty wrapper + zsh shell integration (OSC 133)
                injected via a ZDOTDIR shim. Owns the PTY reader thread.
  gterm-ssh/    russh-based SSH: connection, exec channel streaming,
                sftp upload as a background tokio task. Reports progress
                over channels; never blocks the UI thread.
  gterm/        The app (eframe/egui). Rendering, input, block UI,
                clipboard, window management. Depends on the crates above.
```

Data flow: `PTY/SSH bytes -> gterm-core Term (vte Perform) -> Grid + BlockTracker
-> app renders grid, overlays block chrome, copies from block snapshots`.

## Invariants

1. **gterm-core is pure.** No std::process, no network, no GPU, no tokio.
   Deterministic given its inputs. All terminal semantics and block logic
   are testable here without a PTY.
2. **Block text is snapshotted at close time.** Scrollback is a ring buffer;
   once lines fall off, only the block's stored text remains. Blocks closed
   before their lines scroll out keep exact text.
3. **OSC 133 is the primary block source, heuristics are the fallback.**
   The shell integration (ZDOTDIR shim) emits 133;A (prompt start, optional
   `;git=branch:dirty` metadata), 133;B (command start), 133;C (output
   start), 133;D;exit. If no integration is seen, `heuristics.rs` detects
   prompt-looking lines to bracket blocks. Never let a heuristic override
   an OSC 133 block.
4. **The UI thread never does I/O.** PTY reads and SSH/sftp work happen on
   background threads/tasks that push events through channels.
5. **Copy comes from block state, not from re-reading the screen.**
   Rerun = write `command + \n` to the PTY.
6. **macOS-first, cross-platform by accident.** SF Mono default font,
   ⌘-based shortcuts, login shell = zsh. Don't add abstractions for other
   OSes unless they are free.

## Way of working

- Tests first for pure logic (block parser, heuristics, config, ssh target
  parsing, sftp path handling). Tests are pinned to expected behavior;
  never modify a test to make code pass.
- Commits in `main`, small and per-feature. Conventional-ish subjects
  (`feat:`, `fix:`, `docs:`, `test:`).
- MVP gates the work: pty + renderer + blocks + git prompt first. Phase 2
  (AI integration, TOML config surface) starts only once the MVP is usable
  daily.
- Comments and docs in English; keep code free of generated-metadata.
- Config lives in `~/.config/gterm/config.toml` (font, theme, keybindings,
  scrollback). Defaults must work with no config file at all.
