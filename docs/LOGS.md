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