# Session Log

Entries are appended in chronological order. Each entry records what the session set out to do, what was decided, and where to resume.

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

## 2026-12-11T17:35:51Z — main — narrative

**Summary:** Research session on Warp's architecture and Rust vs Swift/SwiftUI for terminal performance. Confirmed that Warp was originally built on Electron, rewritten entirely in Rust with GPU rendering (Metal on macOS), and uses a custom Rust UI framework (collaboration with Nathan Sobo, Atom co-founder). Mapped Warp's design decisions directly onto gterm's current architecture — both use Rust + GPU rendering + shell integration + block model, confirming gterm is on the right track.

**Decisions:**
- No code changes; purely informational. Warp's pivot from Electron → Rust validates gterm's choice of Rust over Swift/SwiftUI for a performance-critical terminal.
- Warp's custom UI framework (not egui) was built to support their IDE-style editing features (multi-cursor, inline completion). gterm's use of egui/wgpu is the pragmatic tradeoff — same GPU path, far less custom UI work.
- Key performance insight: Warp's ~1.9ms redraw time comes from rasterizing glyphs once and minimizing GPU state changes/draw calls, not from the language itself.

**Next:** No action items. The session answered the user's question and confirmed gterm's architectural direction is sound.

→ Next: /clear (or your agent's context reset) is now safe — the session is captured
  · resume later → no specific next step; this was a research/knowledge session

## 2026-12-11T17:35:54Z — main — narrative

**Summary:** Sesión de diagnóstico y corrección de dos problemas críticos de gterm: (1) freeze total de la ventana por re-enter lock en egui Context (ya arreglado), y (2) diagnóstico del problema persistente donde escribir `ssh agent` en una pestaña local no muestra salida alguna. El freeze está cerrado; el tema ssh local se instrumentó con `GTERM_PTY_TRACE` para diagnóstico definitivo en la máquina del usuario.

**Decisions:**
- **Freeze resuelto (commit afbb515):** `ctx.input()` toma un WRITE lock en egui Context; dentro de ese closure, `ctx.layer_id_at()` pedía un READ lock en el mismo thread → re-enter deadlock (parking_lot → `__psynch_cvwait`). Fix: separar los dos lock acquisitions, extraer `interact_pos` primero. Confirmado por usuario: "Bien ya arrancó y puedo escribir".
- **Stamp de build (0a9535c):** `build.rs` embebe hash del commit + tiempo UTC, impreso `[gterm] build <hash> at <time>` al inicio. Mitiga la trampa de binario estale (el usuario corría `target/debug` con fix solo en `release`). Siempre verificar esa línea primero.
- **SSH dialog UX (7222a9d):** timeout 15s de conexión+autenticación, banner persistente de `Failed` en vez de toast de 4s.
- **Diagnóstico ssh local:** No se tocó la ruta de pestaña local (exec-only en SSH dialog). El caso real del usuario es `ssh agent` en pestaña local → proceso hijo de la PTY. Sandbox Linux ejecuta CR correctamente; no reproducible aquí. Se instrumentó `GTERM_PTY_TRACE=1` → `/tmp/gterm-pty.log` con dirección (in/out), byte count y head escapado de cada chunk. Decisivo: si ssh escribe y se pierde en parser/render, si la salida nunca llega a la tubería, o si solo falla render.
- **Trampa del test PTY:** `got.contains("SSH_EXITED")` siempre true cuando la LÍNEA ESCRITA contiene ese texto (se echo). Afirmar en el marker apareciendo DOS veces o en texto específico de output (OpenSSH_ version string).

**Next:**
- Usuario: `git pull && cargo build --release`, luego `GTERM_PTY_TRACE=1 GTERM_DEBUG=1 ./target/release/gterm`, tipear `ssh -v agent`, pasar `/tmp/gterm-pty.log` y `gterm.log` al agente.
- Con el log: si "out" chunks contienen ssh debug1 → bug de parser/render; si no → proceso/PTY loss en macOS (posible `~/.zshrc` o shim ZDOTDIR).
- Feature pendiente: sesión SSH interactiva con PTY remoto (shell/pty requests, line discipline, alt-screen) — uso principal del usuario, hoy las pestañas SSH son solo exec por comando.

→ Next: /clear (or your agent's context reset) is now safe — the session is captured
  · resume later → `GTERM_PTY_TRACE=1 ./target/release/gterm` en la máquina del usuario, tipear `ssh -v`, pasar /tmp/gterm-pty.log + gterm.log
## 2026-12-11T17:41:00Z — main — manual

- **Commits:** 3 (`1bf85d9f…e9420725`)

- **Files:** docs/LOGS.md

- **Summary:** Diagnóstico y corrección del freeze de gterm (egui RwLock re-entry), build stamp anti-binarios stale, SSH dialog UX, y instrumentación GTERM_PTY_TRACE para diagnóstico de ssh en pestaña local.

---
## 2026-12-11T17:41:25Z — main — manual
- **Commits:** 0
- **Files:** —
- **Summary:** Diagnóstico y corrección del freeze de gterm (egui RwLock re-entry), build stamp anti-binarios stale, SSH dialog UX, y instrumentación GTERM_PTY_TRACE para diagnóstico de ssh en pestaña local.

---
## 2026-12-11T18:00Z — main — auto
- **Commits:** 2 (branch `warp-redesign`, no merged yet)
- **Files:** `crates/gterm-core/src/config.rs`, `crates/gterm/src/app.rs`, `crates/gterm/src/main.rs`
- **Summary:** Diagnóstico del freeze post-render — la GUI se dibuja pero queda con cursor de carga. El log mostraba frames 1-10 rápidos y luego silencio; se añadió instrumentación para pinchar el punto exacto: heartbeat de `logic()` (distingue ui bloqueado de bucle muerto), auto-`sample` macOS en stalls >500ms, y modo `GTERM_MINIMAL=1` para bisección de chrome vs core. Se confirmaron: el bug no es el PTY pipe (el harness de la Mac del usuario confirma 5.9ms, RSS plano), no es DA1 (guarded), no es la escritura (writer thread). Sospecha: interacción egui/panel con eventos de ventana o startup de zsh en los frames 11-59.
- **Decisions:** Mantener el freeze en debug activo — es la prioridad #1. Todo el trabajo de la rama `warp-redesign` (34 commits, chrome + freeze fixes) debe pasar por validación de usuario antes de continuar con roadmap (splits, keybindings, themes). El modo `GTERM_MINIMAL` es la bisección clave: si funciona con minimal y no con chrome completo, el bug está en top bar/sidebar/file view; si cuelga en ambos, el problema es más profundo (wgpu/egui/ventana).
- **Next:** El usuario ejecuta `GTERM_DEBUG=1 GTERM_MINIMAL=1 ./target/release/gterm 2>gterm.log` en su Mac, reporta beats vs frames, y si se produce un gterm-stall.txt con el stack exacto. Con eso se localiza el punto y se aplica el fix preciso.

--- session-captured ---
