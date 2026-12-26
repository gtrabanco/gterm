---
type: feature
scope: small
ac-hash: f2aef73a9f4a743ecc9bb0f0d0fe97bc1e715236c8690b4fe87ce8a82c80d693
roadmap_summary: keyboard focus returns to the PTY input after closing any overlay (menu, SSH dialog); copy never steals focus; Escape closes the menu — the next keystroke reaches the shell
---

# Feature 04 — input-focus-after-overlays

> One-line: after any overlay (block menu, SSH dialog, log-window Dismiss) closes, no widget keeps egui focus — the next keystroke reaches the PTY; 'copiar output' never steals focus; Escape closes the menu without leaking `\x1b` to the shell.

```text
doc-provenance@1
written_by: agentic-workflow@5.1.0-canary.20261225.2
schema: @gtrabanco/agentic-workflow-schema@5.1.0-canary.20261225.2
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

Requirements quote the requester's (forge issue #5's) own words verbatim.

**S1 — Focus returns to the terminal after closing any overlay.**
> "Tras cerrar el menú contextual, crear una tab o abrir/cerrar el find, el foco de teclado no siempre vuelve al área del terminal y las teclas se comen."

**S2 — 'Copiar output' never steals focus.**
> "Comando 'copiar output' no roba el foco."

**S3 — Documented manual test.**
> "Test manual documentado: menú → Escape → escribir; find → Escape → escribir."

**S4 — The criterion: the next keystroke reaches the shell.**
> "Criterio: tras cualquier overlay el siguiente keystroke llega al shell."

## Acceptance criteria

Induced from the issue's scenarios; each verified where the sandbox can verify it, `manual:` where only the Mac's GUI can (charter: evidence driver manual, captures discarded).

- **AC1** — Closing any overlay leaves no widget holding egui focus, so `handle_keys`' gate (`terminal_owns_keys = focused.is_none()`, app.rs:959) passes and the next keystroke is forwarded to the PTY. Machine part: key-routing decision test — after the shared close helper runs on a focused id, `focused()` is `None` and the key path takes the terminal branch (`cargo test -p gterm`, exit 0); visible check: `manual:` owner (menu → close → type, on the Mac).
- **AC2** — Closing the SSH connect dialog returns the next keystroke to the shell; while the dialog is open its TextEdits keep focus and terminal keys stay blocked exactly as today (regression arm). Machine part: decision test asserting the close path clears focus and the open-dialog gate still blocks (`cargo test -p gterm`, exit 0); visible check: `manual:` owner.
- **AC3** — The 'Copy output' (and 'Copy command' / 'Copy command + output' / 'Rerun') menu buttons never leave focus behind: their close path runs the same helper, so the next keystroke reaches the shell (S2). Machine part: the helper is the single close path for all four button sites — decision tests assert focus-clearing behavior; site coverage pinned by grep (all `block_menu = None` sites route through the helper, `rg -c), `manual:` owner on the Mac.
- **AC4** — Escape closes the block menu and is consumed: no `\x1b` byte reaches the PTY because of the close itself, and the next keystroke reaches the shell (S3's documented script, menu half). Machine part: key-routing decision test — Escape with the menu open closes it and emits no PTY byte from the close path (`cargo test -p gterm`, exit 0); visible check: `manual:` owner (menú → Escape → escribir).
- **AC5** — No regression elsewhere: SSH dialog/focus rules of features 01–03 intact, gate green on the whole workspace. Machine part: `bash scripts/local-gate.mjs` exits 0.

## Impact

- **Consumes:** egui 0.38 `Memory` focus API (`focused()` read, `surrender_focus(id)` — version-pin receipt: egui-0.38.0 `memory/mod.rs:581,986-991`, exact-id surrender); the existing overlay close sites in `crates/gterm/src/app.rs`.
- **Delivers:** one shared focus-return helper in the gterm app called from every overlay close site (4 menu buttons, outside-click menu close, new Escape close, SSH dialog close, log-window Dismiss); an Escape close arm for the block menu; forward-rules rows for find/tab overlays (## Future).
- **Stops being true:** "an overlay close can leave a lingering focused widget" — after every close, `focused() == None`; the block menu gains a second close path (Escape).
- **Untouched:** PTY/SSH I/O, gterm-core (grid, blocks, parser), exec/session/sftp semantics, feature-03 status bar, `handle_keys`' gate logic itself (unchanged by D2).

## Surfaces

- app-overlay-close (crates/gterm/src/app.rs — menu, dialog, Dismiss close paths)
- app-key-routing (crates/gterm/src/app.rs handle_keys — untouched gate; fix lands around it)

## Integration surfaces

| Surface or consumer | Wiring this unit delivers | Status |
|---------------------|--------------------------|--------|
| `gterm` block menu | Escape close arm + the shared focus-return helper called from all four button sites and outside-click close | done — P1 (131a0a2) |
| `gterm` SSH connect dialog | its close path (`open` flag → `ssh_connect_open = false`) calls the same helper | done — P1 (131a0a2) |
| `gterm` log window Dismiss | Dismiss close path calls the same helper (button focus + window disappearance is the same lingering pattern, D3) | done — P1 (131a0a2) |

## Non-functional requirements

| Requirement | Applies to | Status |
|-------------|-----------|--------|
| stability (charter optimization target) | the fix targets a daily-use key-eating break with a minimal, revertible diff in one file; no I/O path touched (AI-002 holds: pure UI-state change) | done — P1 (131a0a2; 2 files, 246 lines) |
| error states | n/a — no error surfaces in scope; no new failure modes (missing id simply no-ops: `surrender_focus` only acts on the matching id) | n/a |
| security-by-default | n/a — no secrets, no input trust surface; no secrets rendered; the password field behaves exactly as today | n/a |
| observability | n/a — no metrics in scope; the gate + decision tests are the observable | n/a |
| a11y | keyboard flow is the feature itself: keys reliably reach the shell after overlays (human-only GUI check on the Mac) | manual: owner |
| i18n-and-copy | n/a — no UI strings added or changed (menu labels unchanged; es/en not built per charter §i18n) | n/a |

## Retirements

none — the unit is strictly additive in behavior: one private helper plus close-site calls inside an existing file; no surface, contract or path is superseded. Computed inventory (the anti-divergence receipt): see E3 in the Log.

## Non-goals

- No find/search UI is built (does not exist; INV-004) — the issue's find mention becomes a forward-rules row.
- No tab GUI is built or modified (single-pane window; INV-005) — the issue's "abrir tab" mention becomes a forward-rules row.
- No Escape handling for the SSH dialog (Esc inside a password field is real UX scope beyond the issue; clef-2 runs reject it, D2).
- No change to `handle_keys`' gate or to the IME-host rule: no widget is granted focus by this unit; no hidden/dummy TextEdit (INV-007).
- No block-menu action changes beyond the focus returns (copy/rerun behaviors of features 01–03 unchanged).
- No click-to-focus on the terminal (not in the issue's scope).
- No new dependency; no changes outside `crates/gterm` and docs.

## Risk tier

- **Tier** — `standard` · **Task Size** — `{understood: true, contained_risk: "contained", resumable_from_diff: true, ceremony: "unit-doc", verification: "gates"}`
- **Named high-risk item** — none — not a high-tier unit (verdict 2026-12-26 on paths `crates/gterm/src/app.rs,crates/gterm/src/session.rs`: `reason_kind: executable-content`, `signals: []`).

## Future

| Idea | Date | Status |
|------|------|--------|
| Find/search overlay: focus-return + Escape close when a find UI exists (issue #5 named it; no surface today, INV-004 — when built, it MUST route through the shared close helper) | 2026-12-26 (owner-voiced in issue #5) | open |
| Tab open/close focus rule when a tab GUI exists (issue #5 named it; single-pane window today, INV-005 — same routing requirement) | 2026-12-26 (owner-voiced in issue #5) | open |

## Future cost

| Rule | Who it binds |
|------|--------------|
| Every new overlay (find bar, tab strip, dialog) routes its close path through the shared focus-return helper — a second focus mechanism is a defect; the helper + `focused().is_none()` gate is the single routing contract | any unit adding an egui Window/Area with keyboard interaction over the terminal |
| Escape semantics: overlays without a text-input surface close on Escape and consume it; the SSH dialog's Escape is reserved (password field) | any unit adding Escape handling |
| The terminal surface itself never holds egui focus by grant — focus return is always surrender-based (D1) | any unit touching focus in `crates/gterm` |

## Applicable tests

Tests-first for the pure decision parts, per the charter's testing strategy: key-routing decision tests in `crates/gterm` next to `handle_keys` (close helper leaves `focused()` = None; Escape with menu open closes and consumes; SSH-dialog-open still blocks terminal keys). The visible half (typing after overlays) is manual on the Mac (charter: captures discarded) — the documented script is S3.

## Known pre-existing issues

| issue/observation | affects |
|---|---|
| The SSH dialog's TextEdits legitimately hold focus while open — terminal keys blocked by design (`ssh_connect_open` gate + focused-widget rule) | affects — the helper touches only the close path, never the open state |
| The Dismiss button of the log window takes egui focus on click; the window then disappears, leaving the focus behind | affects — it is a close site under this unit (D3) |
| `Id::unique("gterm-canvas")` regenerates per frame — the helper targets the *focused* id read from `Memory`, never a hard-coded canvas id | does-not-affect — recorded to prevent a wrong focus-targeting "fix" later |

## Tasks

- P1 — Shared focus-return decision helper + all five close sites: a pure, unit-tested helper (read `focused()`, surrender that exact id) wired into the four block-menu button sites, the outside-click menu close, the SSH dialog close, and the log-window Dismiss; Escape close arm for the block menu (consumed — no `\x1b` forwarded on the close); key-routing decision tests first: close clears focus, Escape-with-menu consumed, SSH-dialog-open still blocks terminal keys (validator: `cargo test -p gterm` exits 0)
  (Implements: S1, S2, S3, S4)
  - Relevant files: crates/gterm/src/app.rs
- P2 — Verification, bounds and close: run the acceptance rows into Evidence, grep-pin the close-site coverage and the no-PTY-byte-on-Escape invariant, run the gate, settle roadmap row 04 via the crate's writer, open the PR with `Closes #5` (validator: `bash scripts/local-gate.mjs` exits 0; `runner roadmap-settle` exits 0)
  (Implements: S4)
  - Relevant files: crates/gterm/src/app.rs, docs/ROADMAP.md

### Planning evidence

| claim | source | status |
|---|---|---|
| `surrender_focus(id)` clears exactly the matching id and needs no gate change; `focused()` is the single read path to decide terminal key ownership | INV-001, INV-006c + egui 0.38.0 `memory/mod.rs:581,986-991` (version-pin receipt) | confirmed 2026-12-26 — D1 |
| Escape-with-menu-open must be consumed before the byte-forwarding arm (app.rs:1023) or an `\x1b` leaks to the PTY on the close itself | INV-006 (Esc forwards `\\x1b`), INV-006b (issue's documented script), D2 | confirmed 2026-12-26 — decision test pins it |
| The five close sites enumerated are exhaustive for overlays that exist today | INV-003 (sites a–d: 4 menu buttons + outside-click, dialog open-flag, Dismiss), INV-004/005 (no find/tab surfaces) | confirmed 2026-12-26 — D3; P2 grep re-verifies |
| The target overlay test context: egui focus can be decided in a pure unit test by asserting on the recorded focus decision (helper input/id, gate result) without rendering the GUI | INV-007 (no focused TextEdit; gate logic is data-driven) | confirmed 2026-12-26 — the decision tests run headless in `cargo test -p gterm` |

### Obligations

| obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status |
|---|---|---|---|---|---|---|---|---|
| OB-1 | issue #5 (S1), D1 | after any overlay closes, the next keystroke reaches the shell | P1 | P1 | gterm app | `cargo test -p gterm` | decision test: close helper leaves `focused()` = None → gate passes | verified |
| OB-2 | issue #5 (S2), D1 | 'copiar output' (and siblings) never steal focus | P1 | P2 | gterm app | `rg -c "block_menu = None" crates/gterm/src/app.rs` → every site routes through the helper | site-coverage grep + decision test | verified |
| OB-3 | issue #5 (S3), D2 | documented manual script: Escape closes the menu without an `\x1b` leak | P1 | P1 | gterm app | `cargo test -p gterm` | decision test: Escape-with-menu consumed, no PTY byte from the close | verified |
| OB-4 | issue #5 (S1), D3 | SSH dialog close path uses the same helper; open-dialog focus behavior unchanged | P1 | P1 | gterm app | `cargo test -p gterm` | decision test: close clears focus; open gate still blocks | verified |
| OB-5 | AI-001/AI-002 (charter invariants) | no I/O in the change; no focused TextEdit introduced; UI-state only | P1 | P1 | gterm app | `cargo clippy --workspace --all-targets -- -D warnings` | gate receipt, 0 findings | verified |
| OB-6 | charter standing requirement 1 (D4) | CI gate green on the whole workspace before every commit | P2 | P2 | lane | `bash scripts/local-gate.mjs` | gate receipt exit 0 | verified |

## Triaged steps

> Pasted verbatim from `runner unit-route --triage 04-input-focus-after-overlays` (2026-12-26). This block is the machine's authoritative step list; the lane never re-derives, reorders or invents steps.

```text
TRIAGE — 04-input-focus-after-overlays (feature)
Steps: research, design, plan, implement, tests, evidence, review, docs
Tiers: research: cheap, design: strong, plan: cheap, implement: cheap, tests: strong, evidence: strong, review: strong, docs: cheap
Skipped: release: small scope
Profile: 1 applied, 0 refused (ceremony-profile@1 — AGENTS.md ## Project charter)
Budget: strong
Fused: design + plan — one investigate→orient→ask→decide pass, carriers separated (activity-fusion@1)
relay: bootstrap-needed — no packet at .agentic-workflow/relays/04-input-focus-after-overlays
relay-seam: ask (relay.seam; absent = relays) — the question stays open
relay-next: create .agentic-workflow/relays/04-input-focus-after-overlays/ (charter → docs/features/04-input-focus-after-overlays/SPEC.md) · ASK the owner: relay legs, or inline `/execute-phase 04-input-focus-after-overlays P1` · STOP for the answer · on "relay" set `State: Active` in .agentic-workflow/relays/04-input-focus-after-overlays/status.md then agentic_workflow_dispatch_relay(packet: ".agentic-workflow/relays/04-input-focus-after-overlays", leg: "1") as the final action · legs: 3 = 2 phases + 1 coherence review · final duty (coherence-review leg): push the branch, open the PR with `Closes #<issue>` and the unit doc as verification record, post the `/review-change` receipt at the PR head, record `Review: receipt current at <40-hex>[ · pr <url>]`, and run `runner relay check 04-input-focus-after-overlays` to PASS before writing `State: Complete`
```

## Findings

OPEN rows only: a row a review persisted as fix-now work and no fold has closed yet. A folded row leaves this table and becomes a `## Log` line. Rows are appended by `review-change` and `triage-issue` — the writers the `review-findings` truth class of the ownership map (`skills/pre-execution-review/references/LEDGERS.md`) declares; this section is that ledger's collapsed carrier, never a second ledger, and no other writer touches it.

| id | S# / file:line | axis | severity | impact | class | route |
|---|---|---|---|---|---|---|

## Log

Append-only. `L1` is the request verbatim; every later line carries one kind token from `log-kind@1`. A correction never edits an earlier line: it appends.

- **L1** — 2026-12-26, the request, verbatim (forge issue #5, owner gtrabanco):
  ```
  foco del input tras acciones de UI (cerrar menú, abrir tab, buscar)

  Tras cerrar el menú contextual, crear una tab o abrir/cerrar el find, el foco de teclado no siempre vuelve al área del terminal y las teclas se comen. Regla del proyecto: nunca dar foco a un TextEdit dentro de un terminal (el IME host colgó macOS), así que el foco se gestiona a mano.

  **Alcance:**
  - Al cerrar cualquier overlay (menú, find, dialog SSH), devolver el foco al input del PTY.
  - Comando 'copiar output' no roba el foco.
  - Test manual documentado: menú → Escape → escribir; find → Escape → escribir.

  Criterio: tras cualquier overlay el siguiente keystroke llega al shell.
  ```
- **L2** — 2026-12-26, Relay leg 1 = phase P1 (focus-return helper + close sites, tests first):
  - Tests-first RED→GREEN: 7 decision tests added (`crates/gterm/src/app.rs` `mod tests`) — close clears focus, Escape-with-menu closes-and-consumes, the real `handle_keys` path consumes the closing frame (no byte forwarding; selection/scroll survive), other keys still forward while the menu is open, Escape with no menu stays a shell key, SSH dialog open keeps blocking + its close uses the same helper, Dismiss close uses the same helper.
  - Implementation (D1/D2/D3): `close_block_menu` (menu state + focus return), `return_keyboard_focus` (read `focused()` then `memory_mut(|m| m.surrender_focus(id))` in two separate lock acquisitions — the re-entrant-lock class `handle_mouse` documents), `menu_close_key_pressed` (Escape-with-menu claims the close, runs pre-gate in `handle_keys` so a focused menu button can't eat it, and the frame returns before any byte forwarding). Close sites wired: 4 menu buttons + outside-click via `close_block_menu`; SSH dialog ✕ flag, Connect, log-window Dismiss call `return_keyboard_focus` (`ssh_connect` now takes `&egui::Context`).
  - **E5** — 2026-12-26, `cargo test -p gterm` (RED first: 8 `method not found` errors, then GREEN) · exit 0 · 30 passed / 0 failed (23 prior + 7 new).
  - **E6** — 2026-12-26, `bash scripts/local-gate.mjs` · exit 0 · `gate: PASSED (3 steps)` — fmt ✓ · clippy -D warnings ✓ · `cargo test --workspace` ✓ (85 passed total incl. live-PTY-ignored 1; gterm 30).
  - **E7** — 2026-12-26, OB-2 site-coverage grep · exit 0 · `rg -n "block_menu = None"` → single hit inside `close_block_menu` (app.rs:970); all close sites route through the helper (4 buttons app.rs:755/759/763/775, Escape arm 1017, outside-click 1194; focus-return call sites: dialog flag 823, Connect 937, Dismiss 863, outside-click 1194, Escape 1017 via helper).
  - Files: `crates/gterm/src/app.rs` (only file; AI-002 holds — UI-state only, no I/O touched).
- **E1** — 2026-12-26, `runner memory probe` · exit 0 · `MEMORY PROBE — degraded` (session-ambiguity: 2 + 20 findings; http-health/mcp-runner/binary-version/sync-staleness/instance-id ok — recorded per the lane's probe duty).
- **E2** — 2026-12-26, `runner ceremony tier classify --paths crates/gterm/src/app.rs,crates/gterm/src/session.rs` · exit 0 · tier `standard`, signals `[]`.
- **E3** — 2026-12-26, `bash scripts/local-gate.mjs --json` (bootstrap turn) · exit 0 · `gate: PASSED (3 steps)` — fmt 0 · clippy -D warnings 0 findings · test 78 passed, 0 failed, 1 ignored (live PTY smoke) across gterm/gterm-core/gterm-pty/gterm-ssh.
- **E4** — 2026-12-26, `agentic-workflow relay check 04-input-focus-after-overlays` · exit 0 · `verdict: PASS` (transport pi-web; dispatch line informational — pi-web inherits per-leg models when no tier route is configured, as feature-03's relay legs did).

- **P2** — 2026-12-26, Relay leg 2 = phase P2 (verification, bounds and close):
  - Record repairs (doc-only, this commit): SPEC `## Tasks` P2 bullet had dropped the `runner unit-doc <slug> evidence` clause the older evolution used — this doc carries the re-cut `## Log` carrier instead (one `E` line per AC, per `execute-phase` Step 0); integration surfaces, non-functional requirements and the obligations ledger now read `done — P1 (131a0a2)` / `verified` — all six obligations landed. No acceptance-criteria text touched: the `ac-hash` frozen at triage still re-derives (`f2aef73a…`).
  - **E8** — 2026-12-26, RED first for the new P2 pins (4 new tests: `outside_click_close_surrenders_focus`, `every_close_site_routes_through_the_single_close_path`, `menu_button_close_path_leaves_the_next_key_to_the_shell`, `dialog_close_returns_the_next_keystroke_to_the_shell`): `cargo test -p gterm` failed to compile — the source-scan test read `return_keyboard_focus(ctx)` 4 direct sites and the helper's own writer 1; then GREEN 34 passed / 0 failed (30 prior + 4 new). `handle_keys` now returns the bytes it forwarded (`Vec<u8>`; `ui()` ignores it) so the terminal-branch assertion is observable — `app.rs:1009`, no behavior change to the key path.
  - **E9** — 2026-12-26, `cargo test -p gterm` · exit 0 · 34 passed / 0 failed — AC1/AC3/AC4 machine parts (close clears focus + gate open; Escape-with-menu consumed, no \x1b from the close; the close-site grep pin) + AC2 (dialog close surrenders; open dialog still blocks).
  - **E10** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-p2-gate.json` · exit 0 · `gate: PASSED (3 steps)` — fmt 0.22s · clippy `-D warnings` 0 findings 0.61s · `cargo test --workspace` 1.33s green: gterm 34, gterm-core 33, gterm-pty 2 (+1 ignored live PTY), gterm-pty integration 1, gterm-ssh 15, gterm-ssh auth_policy 5; workspace 90 passed, 1 ignored.
  - **E11** — 2026-12-26, `runner diff-guard --base 8ac622a` (P1+P2 accumulated) · exit 0 · `DIFF-GUARD PASS — Lines: 246 (+239/-7) · Files: 2 (limit 8)`; P2 alone = 93 lines / 1 file; `runner relevant-files docs/features/04-input-focus-after-overlays/SPEC.md --base 8ac622a` · exit 0 · `covered 1, logged 0, unlogged 0 (2 changed)`.
  - **E12** — 2026-12-26, `runner relay obligations 04-input-focus-after-overlays` (after this commit's obligation rows moved to `verified` — the pre-fold run reported the six rows open) · exit 0 · `rows: 6 · verified: 6 · open: 0 · verdict: PASS`.
  - Scope: P2 opened the PR with `Closes #5` and settled roadmap row 04 (E13); the final coherence-review leg remains per triage `relay-next`.
- **R1** — 2026-12-26, review-change (final coherence review, leg 3; fused-inline topology, review-verify isolated) · HEAD 27a174ddbaff45b8c1eb33c0163e9069fe4807de · scope branch diff vs `main` · axes run code/security/verify/design/a11y/perf · skipped desert/SEO/brand (no matching surface) · Cycle: 1 · Decision REVIEW-PASS · findings 0 material, 1 refuted candidate (outside-click close ordering — refuted: close_block_menu runs after handle_mouse returns, interference impossible; direct read + trace) · 1 report-note (dialog outside-click decline — pre-existing behavior, unchanged by this unit).
- **G4** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-leg3-gate.json` at review time · HEAD 27a174ddbaff45b8c1eb33c0163e9069fe4807de · cmds fmt · clippy -D warnings · cargo test --workspace | exit 0 · gate PASSED (3 steps) · workspace 90 passed / 0 failed / 1 ignored · manifest 860eed7d93d0831725b34a773556aa24dd99bb228bf0f6ec9b338d32c45cf94e · AC integrity: AC-section hash matches triage `f2aef73a…` (ac-hash reproduced exactly from section bytes).

## Next

P2 closed: the PR is open against `main` with `Closes #5` (https://github.com/gtrabanco/gterm/pull/22), roadmap row 04 settled `done · [#22](https://github.com/gtrabanco/gterm/pull/22)` through the roadmap writer. Remaining relay work — the final coherence-review leg (fresh context): review the whole relay result against the charter (SPEC `## Acceptance criteria`, ac-hash `f2aef73a…`) and project guidance, run `/review-change` receipt posting, record `Review: receipt current at <40-hex>`, `runner relay check 04-input-focus-after-overlays` PASS, baton → Complete. The visible half of every AC stays the owner's `manual:` check on the Mac.

## References

- forge issue #5 (https://github.com/gtrabanco/gterm/issues/5)
- PR #22 — https://github.com/gtrabanco/gterm/pull/22 (the settle commit carries this URL)
- roadmap row 04 (`docs/ROADMAP.md` §Features)
- unit-03 precedent (`docs/features/03-ssh-connection-state/`) — lane shape, standing instruction receipts
- egui 0.38 `Memory` focus API — version-pin receipt, INV-006c
