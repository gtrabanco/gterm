---
type: feature
scope: standard
ac-hash: 114f2d4b6f2b85f29b1f5de525e12048bc150ccf2dfb01bbd75bda7af88cf735
roadmap_summary: visible honest SSH connection state in the tab (status bar, typed events, manual reconnect, no swallowed errors)
---

# Feature 03 — ssh-connection-state

> One-line: show the SSH tab's real connection state (connecting / connected / auth failed / disconnected) with the last event's reason in an always-visible status bar, propagate every gterm-ssh error to it (including the swallowed host-key refusal), and add explicit manual reconnect — no silent auto-reconnect.

```text
doc-provenance@1
written_by: agentic-workflow@5.0.1
schema: @gtrabanco/agentic-workflow-schema@5.0.1
format: unit-doc@2
grammars: {"findings-table":1,"log-kind":1,"obligations":1,"unit-doc":1}
created_by: {"tool":"pi","model":{"name":"GLM","version":"5.3 Flash"},"reasoning_effort":"max"}
```

```text
retention-declaration@1
path | disposition
TASKS.md | trimmable · legacy carrier
PLAN.md | trimmable
progress.md | trimmable · legacy carrier
ACCEPTANCE.md | trimmable · legacy carrier
testing.md | trimmable
CHECKLIST.md | trimmable
BRIEF.md | trimmable
pr-body.md | trimmable
external-verify.md | trimmable
review-findings.md | trimmable
planning-findings.md | trimmable
SPEC.md | kept
decisions.md | kept
known-issues.md | kept
planning-obligations.md | kept
planning-evidence.md | kept
architecture-notes.md | kept
sources.md | kept
research.md | kept
```

## Specs

Requirements quote the requester's (forge issue #4's) own words verbatim.

**S1 — Visible honest connection state.**
> "'Tab silenciosa' no admisible: la pestaña debe mostrar el estado real (connecting / connected / auth failed / desconectado) y el motivo del último error, sin tener que abrir logs."

**S2 — Explicit manual reconnect, no silent auto-reconnect.**
> "Reconexión manual explícita (botón/atajo), sin auto-reconnect silencioso."

**S3 — No swallowed errors: gterm-ssh errors propagate to the status.**
> "Los errores de gterm-ssh se propagan al status (hoy algunos se tragan)."

**S4 — Under-one-second legibility.**
> "Criterio: cualquier fallo de conexión es legible en la UI en menos de un segundo tras producirse."

## Acceptance criteria

Induced from the issue's scenarios; each verified where the sandbox can verify it, `manual:` where only the Mac's GUI can.

- **AC1** — Connecting to a reachable host shows `connecting` in the status bar immediately, then `connected` on success — the bar is visible without opening any log window. Machine part: state derivation test asserts `Connecting` is derived from the new typed event before `Connected` arrives (`cargo test -p gterm connection_state`, exits 0); visible-bar layout: `manual:` owner check.
- **AC2** — A wrong password / refused auth shows `auth failed` with feature-01's honest reason text (`authentication failed: wrong password (user or password incorrect?)`) in the bar and the log history. Machine part: loopback test asserts `AuthFailed { reason }` carries the exact failure message (`cargo test -p gterm-ssh`, exits 0).
- **AC3** — A host whose key changed (MITM guard) shows the refusal as a named reason (`host key changed; refusing connection`) — not a bare generic connect error. Machine part: loopback test asserts `HostKeyChanged` is emitted with the exact guard string (`cargo test -p gterm-ssh`, exits 0).
- **AC4** — A dropped connection shows `disconnected` and the status bar offers a Reconnect affordance; clicking it (or pressing ⌘K) opens the Connect dialog with the destination pre-filled; nothing reconnects by itself (no timer). Machine part: state test asserts `Disconnected` derives from `Closed` and that no reconnect is scheduled (`rg -ci "auto.?reconnect"` over `crates/` → 0 matches); the ⌘→K path: `manual:` owner check.
- **AC5** — Every failure legible under one second: an event pushed into the SSH channel is reflected in the derived state before the next draw (the pump runs in `logic()` each frame). Machine part: pump-path evidence (E-row: `drain_ssh` invoked from `logic()` before render, grep) + derivation test synthesizing the event stream (`cargo test -p gterm`, exits 0).
- **AC6** — Regression guard: dismissing the log window never blanks the bar; session/exec/sftp behavior of features 01/02 unchanged (gate green, no event-arm regressions). Machine part: `bash scripts/local-gate.mjs` exits 0.

## Impact

- **Consumes:** `gterm-ssh`'s event stream (`Connected`, `Error`, `Closed`; extended with the D2/D4 typed variants) and the existing connect-dialog path (`app.rs` `ssh_connect`, pre-fill behavior preserved).
- **Delivers:** `SshEvent::{Connecting, AuthFailed{reason}, HostKeyChanged{note}}` on `crates/gterm-ssh/src/client.rs` — the event contract future SSH units (08 sftp v2) read; a pure connection-state derivation + status-bar render in `crates/gterm` (UI states in `ssh_ui`/new status-bar fn); feature-02's recorded reconnect convention (D3) extended with ⌘K.
- **Stops being true:** "the tab is silent until you open logs" — the Dismiss-only check on the log window no longer gates visibility; "ClientHandler.errors is write-only" (the field gains its consumer); the `handle_keys` toggle list gains ⌘K.
- **Untouched:** session surface (D2/D3/D4/D5 of feature 02), sftp flow, exec path, auth policy (feature 01), block bracketing, key-forwarding while a session is active.

## Surfaces

- ssh-event-contract (crates/gterm-ssh/src/client.rs)
- app-connection-state (crates/gterm/src/app.rs)
- status-bar-chrome (crates/gterm/src/app.rs ssh_ui split)

## Integration surfaces

| Surface or consumer | Wiring this unit delivers | Status |
|---------------------|--------------------------|--------|
| `gterm` status bar (new UI region) | renders the typed connection state + last reason, Reconnect button enabled on failure states | planned — P2 |
| `gterm-ssh` event contract | adds `Connecting`, `AuthFailed{reason}`, `HostKeyChanged{note}` emitted from the connect/auth path | planned — P1 |
| `gterm` reconnect affordance | Reconnect button + ⌘K open the pre-filled Connect dialog (feature-02 D3 convention) | planned — P2 |
| `gterm-ssh` loopback tests | new state-transition cases ride the existing in-process russh harness | planned — P1 |

## Non-functional requirements

| Requirement | Applies to | Status |
|-------------|-----------|--------|
| stability (charter optimization target) | the state derivation is pure (no I/O, no locks); the bar renders each frame like the grid | planned — P2 |
| error states | every `SshEvent::Error`/`AuthFailed`/`HostKeyChanged` reaches the bar or the log window the frame it arrives (S3/S4) | planned — P2 |
| observability | the status bar is the observable; the log window keeps up to 5 history lines (pre-existing cap) | planned — P2 |
| security-by-default | the host-key refusal becomes a visible named state reason (D4); no secret ever rendered (password stays out of status text — invariant #4) | planned — P1/P2 |
| a11y / i18n-and-copy | status strings English copy (es/en not built per charter §i18n); dot color pairs state word, never color-only | planned — P2 |

## Retirements

none — the design states why nothing can be removed: the log window stays (verbose history, D1); no surface is superseded (the status bar is net-new chrome); `ClientHandler.errors` gains a consumer instead of a replacement.

## Non-goals

- No auto-reconnect of any kind (no timer, no retry loop) — the issue forbids it; pinned by grep in P3.
- No multi-tab/multi-connection model (single SSH client per app, unchanged).
- No modification of the auth policy, retry cap or failure texts of feature 01.
- No sftp v2 responsibilities (progress UI beyond the existing line, cancel, retries — feature 08).
- No execution phases touching session plumbing (feature 02's D1–D5 semantics stay exactly as merged).
- No new credential storage or secret surface (invariant: secrets live in the user's ssh-agent/known_hosts).

## Risk tier

- **Tier** — `standard` · **Task Size** — `{understood: true, contained_risk: "contained", resumable_from_diff: true, ceremony: "unit-doc", verification: "gates"}`
- **Named high-risk item** — none — not a high-tier unit (verdict 2026-12-26: `reason_kind: empty-change`, fail-closed upward, `signals: []`).

## Future

| Idea | Date | Status |
|------|------|--------|
| Per-tab SSH state once multiple connections exist (the bar shows the focused tab's state) | 2026-12-26 (design note, not owner-voiced) | open |

## Future cost

| Rule | Who it binds |
|------|--------------|
| `SshEvent` gains `Connecting`/`AuthFailed`/`HostKeyChanged` — future units matching on `SshEvent` arms must handle the new variants (exhaustive matches in Rust make this a compile error, the intended cost) | any unit touching `crates/gterm-ssh/src/client.rs` or `crates/gterm/src/app.rs` drain arms |
| The status bar is the single always-visible state surface — a future SSH unit must update the state machine, not add a second indicator | feature 08 (sftp v2), any multi-connection work |
| No auto-reconnect invariant — a future unit proposing reconnect automation changes this unit's Non-goal first | any unit |

## Applicable tests

Tests-first for the pure parts, per the charter's testing strategy: connection-state derivation (unit tests in `crates/gterm` next to the state module), status-bar state rendering inputs, the no-auto-reconnect grep pin, and gterm-ssh loopback tests for the new typed events (feature-01 harness). The visible-bar layout itself is manual on the Mac (charter: captures discarded).

## Known pre-existing issues

| issue/observation | affects |
|---|---|
| The log window lists newest-first, capped at 5 lines (`app.rs` `.iter().rev().take(5)`) | does-not-affect — this unit keeps the window as history; the bar carries the current state |
| The sftp upload progress is a ProgressBar inside the Connect dialog only | does-not-affect — sftp states beyond `Error` are feature 08's scope |
| `SshClient::drop` joins the worker synchronously; a disconnect during drop waits on tokio shutdown | does-not-affect — drop is not on the reconnect path (reconnect goes through `ssh_connect`, which replaces `self.ssh`) |

## Tasks

- P1 — gterm-ssh typed state events: emit `Connecting` when the connection task starts (before handshake), map the handshake/auth failure paths to `AuthFailed { reason }` (carrying feature-01's honest failure message) with `HostKeyChanged { note }` when `ClientHandler.errors` is non-empty, keep `Error(String)`/`Closed` semantics; loopback tests assert the event order for connect-success, auth-fail, host-key-refuse (validator: `cargo test -p gterm-ssh` exits 0)
  (Implements: S3, part of S1)
  - Relevant files: crates/gterm-ssh/src/client.rs, crates/gterm-ssh/src/session_tests.rs
- P2 — app connection state + status bar: pure state derivation module (`Idle → Connecting → Connected → AuthFailed/Disconnected` from the typed events, with last-reason text; unit-tested first), the bottom status bar (dot + state word + reason, constant visibility, no Dismiss), the Reconnect button (enabled on failure states) and ⌘K both opening the pre-filled Connect dialog, all `drain_ssh` arms feeding the state machine, the swallowed-errors sweep completed (validator: `cargo test -p gterm` exits 0)
  (Implements: S1, S2, S3)
  - Relevant files: crates/gterm/src/app.rs, crates/gterm/src/connection_state.rs (new)
- P3 — verification and bounds: run the acceptance rows into Evidence, grep-pin the no-auto-reconnect invariant and the under-one-second event-to-render path (the pump runs in `logic()` before render), settle roadmap row 03, open the PR with `Closes #4` (validator: `rg -c "auto.?reconnect" crates/gterm/src crates/gterm-ssh/src` finds zero reconnect automation; `bash scripts/local-gate.mjs` exits 0)
  (Implements: S4)
  - Relevant files: crates/gterm/src/app.rs, docs/ROADMAP.md

### Planning evidence

| claim | source | status |
|---|---|---|
| The state machine can be derived with no error-string parsing because every transition maps to one typed event | D2 resolution; INV-001/006/007/008 | confirmed 2026-12-26 — E3: event order Connecting → Connected, AuthFailed carries the refusal |
| The bar renders the frame after the event arrives (under one second) | INV-003: `logic()` → `drain_ssh` → `request_repaint` per frame | planned → P3 grep evidence of the pump path + repro test feeding an event then asserting state before the next draw |
| The host-key refusal text reaches an event verbatim | INV-002: `client.rs:134-137` writes, nothing reads; D4 | confirmed 2026-12-26 — E3 asserts the exact string; F1 records why it needed a shared collector |
| Feature-02's reconnect convention is dialog-based with pre-fill (D3) | INV-012: feature-02 decisions D3 | confirmed (recorded decision) — P2's button/⌘K extend it |
| The log window discriminator: bar = now, window = history | D1 resolution; INV-004 | planned → P2 test pins that the bar state survives log dismissal |

### Obligations

| obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status |
|---|---|---|---|---|---|---|---|---|
| OB-1 | issue #4 (S1), D1 | the tab shows connecting/connected/auth-failed/disconnected + last reason without opening logs | P2 | P2 | gterm app | `cargo test -p gterm` | gate receipt + state tests (manual: owner reads the bar on the Mac) | planned |
| OB-2 | issue #4 (S2), D3 | explicit manual reconnect via button/shortcut; zero silent auto-reconnect | P2/P3 | P2/P3 | gterm app | `rg -c "auto.?reconnect" crates/` → 0 automation | grep pin + reconnect-through-dialog test | planned |
| OB-3 | issue #4 (S3), D2/D4 | every gterm-ssh error reaches the status surface; no swallowed collector fields | P1/P2 | P1/P2 | gterm-ssh + app | `cargo test -p gterm-ssh` | loopback tests: AuthFailed with honest text, HostKeyChanged exact string | verified |
| OB-4 | issue #4 (S4) | failure legible in the UI under one second | P3 | P3 | gterm app | `bash scripts/local-gate.mjs` | pump-path evidence + state-derivation same-frame test | planned |
| OB-5 | D1 | the log window stays as history; dismissing it never blanks the bar | P2 | P2 | gterm app | `cargo test -p gterm` | test: Dismiss clears log, bar state unchanged | planned |
| OB-6 | charter invariant #4 (AI-002) | the UI never does I/O: the state machine is pure derivation; the bar reads app fields only | P2 | P2 | gterm app | `cargo clippy --workspace --all-targets -- -D warnings` | gate receipt | planned |

## Triaged steps

> Pasted verbatim from `runner unit-route --triage 03-ssh-connection-state` (2026-12-26). This block is the machine's authoritative step list; the lane never re-derives, reorders or invents steps.

```text
TRIAGE — 03-ssh-connection-state (feature)
Steps: research, design, plan, implement, tests, evidence, review, docs
Tiers: research: cheap, design: strong, plan: cheap, implement: cheap, tests: strong, evidence: strong, review: strong, docs: cheap
Skipped: release: small scope
Profile: 1 applied, 0 refused (ceremony-profile@1 — AGENTS.md ## Project charter)
Budget: strong
Fused: design + plan — one investigate→orient→ask→decide pass, carriers separated (activity-fusion@1)
```

The router's relay line (verbatim): `relay: bootstrap-needed` · `relay-seam: ask (relay.seam; absent = relays)` — the seam question was answered by the owner's standing instruction (L1: relay legs; INV-010) and recorded in unit-01 D3 / unit-02 L1; the lane does not re-ask. Legs: 4 = 3 phases + 1 coherence review.

## Findings

| id | S# / file:line | axis | severity | impact | class | route |
|---|---|---|---|---|---|---|
| F1 | INV-002 · `crates/gterm-ssh/src/client.rs` (ClientHandler.errors) | correctness | medium | refused host keys were structurally unreachable post-handshake: `client::connect` consumes the handler and returns no handler on failure, so the collected MITM-guard strings died with the handler — swallowed by construction, not by a missing call site | fixed-now (P1) | shared via `Arc<Mutex<Vec<String>>>`; `run` reads the notes after a failed handshake and emits `HostKeyChanged` (D4) |

## Log

- **L1** — 2026-12-26, the request, verbatim:
  ```
  03
  ```
  (owner shorthand naming roadmap row 03 = forge issue #4 — visible honest SSH connection state; standing instructions from unit-02 L1 govern the pipeline: clef-2 decides, relay legs execute)
- **E1** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-gate03-base.json` (baseline, main @ 4a4d212) · exit 0 · gate PASSED (3 steps) — baseline green before any change.
- **L2** — 2026-12-26, relay leg 1 (P1, tier cheap) executed tests-first: typed connection-state events on `gterm-ssh`. Discovery (F1): `ClientHandler.errors` was unreachable by construction (handler consumed by `client::connect`), so D4 is implemented with shared refusal notes; the app-side wrapper that re-sent `run()`'s `Err` as a generic `Error` is gone — `run` reports connect/auth failures itself (`HostKeyChanged` when guard notes exist, `AuthFailed { reason }` on auth refusal, `Error("connect: …")` otherwise), always followed by `Closed`. Auth-failure text travels verbatim from feature-01 (`failure_message_after_attempts`); the attempt count stays honest (loopback: 2 — password + one-shot keyboard-interactive). New `connection_tests.rs` reuses the feature-02 loopback harness unchanged (visibility-only `pub(crate)` on `TestServerFactory`/`TestServer`/`spawn_server`/`TempGuard`/`TEST_PASSWORD`); `session_tests::connect_client` learns the new first-event order (Connecting precedes Connected) — the deliberate contract change (D2), recorded here, not a test-to-pass edit.
- **E2** — 2026-12-26, RED evidence: `cargo test -p gterm-ssh --no-run` with `connection_tests.rs` in place before the implementation — compile errors name exactly the contract under test: `no variant, associated function, or constant named Connecting found for enum SshEvent` (×3), `no variant named AuthFailed found for enum SshEvent`, `no variant named HostKeyChanged found for enum SshEvent`.
- **P1** — 2026-12-26, worktree `.worktrees/03-ssh-connection-state` (branch `feat/03-ssh-connection-state` @ a2fe79b), step P1 implemented: `SshEvent::{Connecting, AuthFailed{reason}, HostKeyChanged{note}}` emitted from `run()`; `gterm`'s `drain_ssh` gains minimal honest log arms (P2 replaces them with the derived state machine); `Error(String)`/`Closed` op-loop semantics untouched.
- **E3** — 2026-12-26, `cargo test -p gterm-ssh` · exit 0 · 15 lib tests green — 12 pre-existing + 3 new contract cases: `connect_success_emits_connecting_then_connected` (AC1 machine part: event order Connecting → Connected, quiet afterwards), `auth_failure_emits_authfailed_with_honest_reason` (AC2: reason == `authentication failed: wrong password — 2 attempts`), `host_key_refusal_emits_hostkeychanged_with_guard_string` (AC3: note == `host key changed; refusing connection`) — plus 5 auth-policy + 0 doc-tests; workspace 61→64 tests, none dropped.
- **E4** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-p1-gate.json` (P1 head) · exit 0 · gate PASSED (3 steps): fmt, clippy `-D warnings` (0 findings), tests green.

## Next

Triaged steps below; relay legs (owner standing answer) run the phases: legs 1–3 = P1/P2/P3, leg 4 = coherence review + final duty (push, PR `Closes #4`, /review-change receipt, `runner relay check` PASS, State: Complete).

## References

- Forge issue #4 — `ssh: estado de conexión visible y honesto en la pestaña` (labels: ux, ssh; milestone v0.2). The PR closes it via `Closes #4`.
- `docs/ROADMAP.md` § Features row 03 (`ssh-connection-state`, milestone v0.2 / P1).
- Charter standing requirements: AGENTS.md §Project charter; API posture (typed SSH errors) at the cumulative slot.
- Pre-spec: `docs/pre-spec/2026-12-26-ssh-connection-state.md` (check PASS).
- Unit-01/02 decisions (relay legs + clef-2 standing instruction; feature-02 D3 reconnect convention): `docs/features/0{1,2}-ssh-*/decisions.md`.
- Memory: Engram topic `unit/03-ssh-connection-state/doc`.
