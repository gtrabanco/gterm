# Session Log

Entries are appended in chronological order. Each entry records what the session set out to do, what was decided, and where to resume.

## 2026-12-11T17:35:51Z — main — narrative

**Summary:** Research session on Warp's architecture and Rust vs Swift/SwiftUI for terminal performance. Confirmed that Warp was originally built on Electron, rewritten entirely in Rust with GPU rendering (Metal on macOS), and uses a custom Rust UI framework (collaboration with Nathan Sobo, Atom co-founder). Mapped Warp's design decisions directly onto gterm's current architecture — both use Rust + GPU rendering + shell integration + block model, confirming gterm is on the right track.

**Decisions:**
- No code changes; purely informational. Warp's pivot from Electron → Rust validates gterm's choice of Rust over Swift/SwiftUI for a performance-critical terminal.
- Warp's custom UI framework (not egui) was built to support their IDE-style editing features (multi-cursor, inline completion). gterm's use of egui/wgpu is the pragmatic tradeoff — same GPU path, far less custom UI work.
- Key performance insight: Warp's ~1.9ms redraw time comes from rasterizing glyphs once and minimizing GPU state changes/draw calls, not from the language itself.

**Next:** No action items. The session answered the user's question and confirmed gterm's architectural direction is sound.

→ Next: /clear (or your agent's context reset) is now safe — the session is captured
  · resume later → no specific next step; this was a research/knowledge session

## 2026-12-11T17:35:47Z — main — narrative

**Summary:** Rollback de gterm al último build verificado (3496af6), blindaje anti-regresión con CI, corrección de dos regresiones de la v0.1 (prompt invisible + freeze en click), y conversión de todas las features en issues con hitos. La app arranca, escribe, ejecuta SSH (incluyendo ssh_config), blocks, copy/rerun, drag & drop sftp — funcional a diario excepto el freeze por click que queda como #12.

**Decisions:**
- El rediseño Warp completo (`warp-redesign` rama) no se reintegra; se reconstruye en pasos separados con la regla del día de uso real antes de cada nuevo paso (#8).
- CI (`.github/workflows/ci.yml`) con `fmt --check + clippy -D warnings + test` bloquea cada push a main — 4m23s, verde desde la primera ejecución.
- Clippy `-D warnings` instalado con el workspace ya limpio; de haberse puesto una puerta ruidosa, la primera CI fallaría y nadie la miraría.
- El zsh integration no puede depender de una feature que no existe en la rama actual: `PS1=''` fue corregido porque el input box de Warp que lo justificaba vive en `warp-redesign` (#2b2c62c).
- Diagnóstico se materializa como issues con evidencia, no como fixes inmediatos (user instruction).

**Next:**
- #13: cambiar `strip = "symbols"` → `debuginfo` en `Cargo.toml` (una línea) → spindumps simbolizables a partir de entonces
- #12: caracterizar el freeze en click (reproducible? solo con menú? en tab SSH? con output en pantalla?) → aplicar hipótesis ordenadas por coste
- #14: watchdog thread auto-sample del main thread en freeze (puede paralelizarse)
- Usuario: cerrar #1 cuando 50 clicks en bloques no congelen y el día de uso sea limpio