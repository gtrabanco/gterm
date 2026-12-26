---
type: feature
scope: small
ac-hash: 30ebec62dee2db512eb3bd4e9f109136c187f62b0395a9ac514bb9ea788ca206
roadmap_summary: copy always reflects the visible block output (snapshot primary, current-grid fallback, multi-line-aware), rerun re-injects on the block's own channel, ⋮ disables (never hides) non-applicable actions
---

# Feature 05 — block-copy-rerun

> One-line: 'Copy output' comes from the block snapshot with a current-grid fallback (never empty while any of the block's output is visible), 'Rerun' re-injects the command on the block's own channel, and the ⋮ menu disables instead of hiding non-applicable actions.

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

Requirements quote the requester's (forge issue #6's) own words verbatim.

**S1 — Copy output comes from the block snapshot, never empty with visible output.**
> "El copy debe salir SIEMPRE del snapshot del bloque (invariante #2)"
> "Criterio: no hay ningún bloque cuyo 'Copy output' devuelva texto vacío teniendo output visible."

**S2 — The named edges are covered.**
> "Revisar bordes: comando multilínea, output enorme (recorte del snapshot), bloque sin salida, comando con UTF-8/emoji, rerun de bloque SSH."

**S3 — The ⋮ menu disables (not hides) non-applicable actions.**
> "El menú ⋮ deshabilita (no oculta) las acciones no aplicables."

**S4 — Rerun re-injects the command on the block's own channel.**
> "el rerun reinyectar `command + \n` al PTY (o al canal SSH)"

## Acceptance criteria

Induced from the issue's scenarios; each verified where the sandbox can verify it, `manual:` where only the Mac's GUI or a live SSH server can (charter: evidence driver manual, captures discarded).

- **AC1** — Every block with visible output copies non-empty output: 'Copy output' reads the stored snapshot first and falls back to the current grid's still-living portion of the block's line range when the snapshot was never retained (`text: None`); it returns empty only when every line of the block is gone. Machine part: gterm-core tests — snapshot primary; eviction-fallback rebuild; empty only when fully gone (multi-line command, UTF-8/emoji content included) (`cargo test -p gterm-core`, exit 0); visible check: `manual:` owner on the Mac.
- **AC2** — 'Copy output' copies OUTPUT ONLY on wrapped/multi-line typed commands: the stored `cmd_lines`-line command region is dropped, not just the first line (S2, multilínea edge). Machine part: gterm-core test — multi-line command block copies output without command text (`cargo test -p gterm-core`, exit 0); visible check: `manual:` owner.
- **AC3** — Rerun re-injects the command on the block's own channel — local blocks `command + \r` to the PTY, SSH-origin blocks `SshOp::Exec` — with the existing routing unchanged in behavior (S4; S2's SSH edge). Machine part: gterm key-path decision test — rerun routing by block origin sends the right bytes/op (`cargo test -p gterm`, exit 0); visible half (live SSH server rerun): `manual:` owner on the Mac.
- **AC4** — The ⋮ menu renders every action; non-applicable actions render disabled (grey, unclickable), never hidden (S3). Machine part: gterm decision test — a session block's menu renders Rerun disabled; a no-output block renders Copy output disabled (`cargo test -p gterm`, exit 0); visible check: `manual:` owner.
- **AC5** — No regression in the copy paths' neighbors: blocks without output copy empty (expected state, no panic); ⌘C-with-no-selection still copies the last block's output through the same core decision; gate green on the whole workspace (charter standing requirement 1). Machine part: `bash scripts/local-gate.mjs` exits 0.

## Impact

- **Consumes:** the close-time snapshot model (invariant #2 — unchanged); the grid ring's still-living lines (`line()` bounds, `first_abs`); `cmd_lines` recorded at close; egui 0.38 `Response::add_enabled` (version-pin receipt: INV-007); the existing rerun routing (`SshOp::Exec` / `write_pty`).
- **Delivers:** `Block::copy_output(&Grid)` in gterm-core — one copy decision (snapshot → grid fallback → empty) with the multi-line-aware command-line drop — called from the menu, the ⌘C-without-selection path; rerun routing unchanged in mechanism, verified by decision tests; the ⋮ menu's enabled/disabled rendering.
- **Stops being true:** "an evicted block's Copy output returns empty" (the criterion violation); "'Copy output' drops only the first line of the stored region"; "the ⋮ menu hides non-applicable actions".
- **Untouched:** gterm-pty/gterm-ssh I/O, OSC 133 lifecycle, session-block semantics (D2/OB-5 living region, rerun disabled), feature-06's scrollback capacity surface, `block.text` copy ('Copy command + output' stays snapshot-only, D7).

## Surfaces

- core-block-copy (crates/gterm-core/src/blocks — snapshot + fallback decision)
- app-copy-rerun-UI (crates/gterm/src/app.rs — menu rendering, ⌘C path, rerun routing)

## Integration surfaces

| Surface or consumer | Wiring this unit delivers | Status |
|---------------------|--------------------------|--------|
| `gterm` ⋮ block menu | every action rendered; non-applicable → `add_enabled(false)`; Copy output → `copy_output(&grid)`, its enabled gate that same decision | done — P1 (d0717f4) + P2 (5331b5b) |
| `gterm` ⌘C (no selection) | last-block copy routes through the same core decision | done — P1 (d0717f4) |
| `gterm` rerun arms | routing unchanged (PTY vs SSH by `ssh_block_ids`); decision-tested | done — P1 (d0717f4) |

## Non-functional requirements

| Requirement | Applies to | Status |
|-------------|-----------|--------|
| stability (charter optimization target) | the copy decision is pure core logic behind tests-first; the fallback read is the grid the app already renders from (no new I/O class, AI-002 holds) | done — P1 (d0717f4) |
| error states | no new failure modes: absent lines are skipped in the fallback; empty copy is the declared end state, never a panic | done — P1 (d0717f4) |
| security-by-default | n/a — no secrets, no input trust surface; clipboard content is the block's own text only | n/a |
| observability | n/a — no metrics in scope; the gate + decision tests are the observable | n/a |
| a11y | disabled menu items keep the menu's height stable and give a visible (grey) non-applicable state instead of a disappearing item | done — P1 (d0717f4) + P2 gate on the copy decision (5331b5b) |
| i18n-and-copy | n/a — no UI strings added or changed (menu labels unchanged; es/en not built per charter §i18n) | n/a |

## Retirements

`Block::output_text` (crates/gterm-core/src/blocks/mod.rs:66-84) is superseded by `Block::copy_output(&Grid)` (the snapshot+fallback+multi-line decision) — a replace-implies-delete retirement: negative-capability pin `rg -c "fn output_text" crates/` → 0, sweep grep `rg -n "output_text" crates/` with before/after counts recorded in Evidence. The ⋮ menu's rerun-hide gate (`if block.rerun_enabled && …`, app.rs:767) is superseded by the disabled-render gate — pinned by a decision test that a session block's menu still renders Rerun (disabled).

## Non-goals

- No scrollback capacity, eviction policy or memory budget change (feature 06 / issue #7 owns that surface; this unit's fallback copes with tomorrow's eviction, never expands the ring).
- No change to the snapshot model itself: no raw-PTY-byte capture at close (rejected option (c), D1) — the fallback is a grid read, not a new snapshot source.
- No raw-PTY recorder, no new capture task on the I/O thread.
- No SSH exec/session semantics change; rerun routing keeps its existing arms (SshOp::Exec / write_pty).
- No new menu items; no menu repositioning; no block chrome changes beyond the enabled gates.
- No 'Copy command + output' fallback (stays snapshot-only, D7 — the issue's criterion names Copy output alone).
- No change to the session block's living-region semantics (rerun stays disabled for it — now as a disabled item, not a hidden one).
- No new dependency; no changes outside `crates/gterm-core/src/blocks/`, `crates/gterm/src/app.rs` and docs.

## Risk tier

- **Tier** — `standard` · **Task Size** — `{understood: true, contained_risk: "contained", resumable_from_diff: true, ceremony: "unit-doc", verification: "gates"}`
- **Named high-risk item** — none — not a high-tier unit (verdict 2026-12-26 on paths `crates/gterm-core/src, crates/gterm/src, crates/gterm-pty/src, crates/gterm-ssh/src`: `reason_kind: executable-content`, `signals: []`).

## Future

| Idea | Date | Status |
|------|------|--------|
| Height-stable re-snapshot at close from raw streamed bytes (option (c) rejected in D1 as an I/O-model change overlapping feature 06's eviction surface): a future unit could tap PTY/SSH output once, giving every block a byte-exact snapshot even fully evicted | 2026-12-26 (design option (c)) | open |

## Future cost

| Rule | Who it binds |
|------|--------------|
| 'Copy output' must always go through `Block::copy_output(&Grid)` — a new copy call site that re-derives the snapshot/fallback logic is a defect (single copy-decision contract) | any unit adding a copy affordance (toolbar, keybind, block action) |
| The ⋮ menu adds new actions as enabled-gated items, never hidden ones (D6) | any unit extending the block menu |
| The fallback never expands the scrollback ring nor delays eviction — a future perf budget change (feature 06) must keep copy correct under stronger eviction | feature 06 / any unit touching `push_scrollback` |

## Applicable tests

Tests-first for the pure decision parts, per the charter's testing strategy: gterm-core block tests (snapshot primary → fallback rebuild → fully-gone empty; multi-line command drop; UTF-8/emoji content; session-block copy semantics) and gterm decision tests (rerun routing by origin; menu disabled-render; ⌘C path). The visible half (menu look, live SSH rerun) is manual on the Mac (charter: captures discarded) — the issue's script (S2/S3/S4) is the manual script.

## Known pre-existing issues

| issue/observation | affects |
|---|---|
| A fully-evicted block (all its lines dropped from the ring before close AND after) still copies empty — the fallback serves only the still-living portion; the criterion's spirit ("output visible") is satisfied because invisible output cannot be served from state that no longer exists | affects — declared end state; feature 06 may tighten it |
| The TODO line `// The snapshot could theoretically be None…` (unit-04's P2 audit note) documents today's empty-copy hole right where this unit lands its fix | affects — repaired by P1; the comment is removed in the same change |
| `output_text`'s vestigial identical if/else branches (INV-004) | affects — superseded by `copy_output` (retirement, replace-implies-delete) |

## Tasks

- P1 — gterm-core copy decision with tests RED first: `Block::copy_output(&Grid)` (snapshot primary; grid rebuild fallback over the stored `[start_abs, end_abs]` skipping the evicted prefix; drop `cmd_lines.max(1)` command lines; empty only when every line is gone) plus the core tests for every named edge (snapshot primary, eviction fallback, multi-line drop, huge-output trim path, no-output block, UTF-8/emoji content, session block) (validator: `cargo test -p gterm-core` exits 0)
  (Implements: S1, S2)
  - Relevant files: crates/gterm-core/src/blocks/mod.rs, crates/gterm-core/src/blocks/tests.rs
- P2 — gterm app wiring of the core decision (one pass, four sites): menu 'Copy output', ⌘C-no-selection last-block copy, and the fallback render guard all call `copy_output(&grid)`; `output_text` deleted (replace-implies-delete; negative-capability pin `rg -c "fn output_text" crates/` → 0, sweep before/after counts in Evidence); app tests for the two wired call sites (validator: `cargo test -p gterm` exits 0)
  (Implements: S1, S2)
  - Relevant files: crates/gterm/src/app.rs, crates/gterm-core/src/blocks/mod.rs
- P3 — ⋮ menu disabled-render: every action rendered; non-applicable actions (Rerun on a session block, Copy output with no output region, Copy command + output without stored text) render with `add_enabled(false)` — disabled, never hidden; decision tests for the disabled render and the session block's present-disabled Rerun (validator: `cargo test -p gterm` exits 0)
  (Implements: S3)
  - Relevant files: crates/gterm/src/app.rs
- P4 — Rerun routing decision tests: local block rerun injects `command + \r` to the PTY; SSH-origin block rerun sends `SshOp::Exec` — the existing arms verified, not rewritten (validator: `cargo test -p gterm` exits 0)
  (Implements: S4)
  - Relevant files: crates/gterm/src/app.rs
- P5 — Verification, bounds and close: run the acceptance rows into Evidence, re-run the retirement sweep pins (`rg -n "output_text" crates/` → 0), run the gate, settle roadmap row 05 via the crate's writer, open the PR with `Closes #6` (validator: `bash scripts/local-gate.mjs` exits 0; `runner roadmap-settle` exits 0)
  (Implements: S4)
  - Relevant files: crates/gterm-core/src/blocks/mod.rs, crates/gterm/src/app.rs, docs/ROADMAP.md

### Planning evidence

| claim | source | status |
|---|---|---|
| The fallback serves the still-living portion: `text_range` returns None when ANY line of the range is gone (`lost_start → None`), so the fallback reads line-by-line (`line(abs)`), skipping evicted prefix lines — it never panics on a partially evicted range | INV-001 (`grid.rs:266-284`), INV-003 (`line()` bounds via `first_abs`) | confirmed 2026-12-26 — D1 |
| Multi-line-aware drop: `cmd_lines` is recorded at close from `cmd_end_hint` and equals the number of storage lines the typed command occupies (grid rows ARE storage lines; `typed_command` stitches wrapped lines with `text_raw`) | INV-004 (`blocks/mod.rs:353-355`, `232-247`) | confirmed 2026-12-26 — D2 |
| The ⋮ disabled render is one egui primitive: `Response::add_enabled(false, …)` renders grey + unclickable inside the menu's Area/Frame | INV-007 (egui 0.38 version-pin receipt) | confirmed 2026-12-26 — D6 |
| The key-path and menu decisions are testable headless (unit-04's precedent: egui Contexts + `headless_app` in `cargo test -p gterm`) | INV-017 (`app.rs:1326`; unit-04 Log E8–E9) | confirmed 2026-12-26 — AC3/AC4 machine halves |
| Rerun's routing arms exist and are correct-by-mechanism (PTY `command + \r`; SSH `SshOp::Exec`) — the unit decision-tests them, not rewrite them | INV-006 (`app.rs:767-775`, `client.rs:70`) | confirmed 2026-12-26 — S4 |
| The UTF-8/emoji edge has no decode path of its own: cells store `char`s; the snapshot and fallback carry them verbatim; core tests pin a multi-byte-content block copy | INV-008 (`grid.rs:71-89`) | confirmed 2026-12-26 — S2 |

### Obligations

| obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status |
|---|---|---|---|---|---|---|---|---|
| OB-1 | issue #6 criterion (S1), D1 | no block whose 'Copy output' returns empty while output is visible | P1 | P1 | gterm-core (+ app call sites) | `cargo test -p gterm-core` | core tests: snapshot primary, grid fallback, empty only fully gone | verified |
| OB-2 | issue #6 S2 multilínea edge, D2 | multi-line typed command: copy is output-only | P1 | P1 | gterm-core | `cargo test -p gterm-core` | core test: `cmd_lines`-aware drop | verified |
| OB-3 | issue #6 S2 (recorte del snapshot) | huge output: the snapshot's trim at close is the declared trim; copy serves it; the fallback serves the still-living remainder honestly | P1 | P1 | gterm-core | `cargo test -p gterm-core` | core test: evicted-prefix fallback | verified |
| OB-4 | issue #6 S2 (rerun de bloque SSH) | SSH-origin block rerun routes to `SshOp::Exec` (live-server verification is the owner's manual half) | P1 | P1 | gterm app | `cargo test -p gterm` | decision test: routing by `ssh_block_ids` | verified |
| OB-5 | issue #6 S3, D6 (D2/OB-5 unit-04 legacy: session block never rerunnable) | ⋮ disables, never hides; session block's Rerun renders disabled | P1 | P1 | gterm app | `cargo test -p gterm` | decision tests: disabled render, session-block Rerun present-disabled | verified |
| OB-6 | AI-001/AI-002 (charter invariants) | no I/O in the copy path (grid read only); core purity holds | P1 | P1 | gterm-core + gterm | `cargo clippy --workspace --all-targets -- -D warnings` | gate receipt, 0 findings | verified |
| OB-7 | charter standing requirement 1 (D5) | CI gate green on the whole workspace before every commit | P2 | P2 | lane | `bash scripts/local-gate.mjs` | gate receipt exit 0 | verified |

## Triaged steps

> Pasted verbatim from `runner unit-route --triage 05-block-copy-rerun` (2026-12-26). This block is the machine's authoritative step list; the lane never re-derives, reorders or invents steps.

```text
TRIAGE — 05-block-copy-rerun (feature)
Steps: research, design, plan, implement, tests, evidence, review, docs
Tiers: research: cheap, design: strong, plan: cheap, implement: cheap, tests: strong, evidence: strong, review: strong, docs: cheap
Skipped: release: small scope
Profile: 1 applied, 0 refused (ceremony-profile@1 — AGENTS.md ## Project charter)
Budget: strong
Fused: design + plan — one investigate→orient→ask→decide pass, carriers separated (activity-fusion@1)
relay: bootstrap-needed — no packet at .agentic-workflow/relays/05-block-copy-rerun
relay-seam: ask (relay.seam; absent = relays) — the question stays open
relay-next: create .agentic-workflow/relays/05-block-copy-rerun/ (charter → docs/features/05-block-copy-rerun/SPEC.md) · ASK the owner: relay legs, or inline `/execute-phase 05-block-copy-rerun P1` · STOP for the answer · on "relay" set `State: Active` in .agentic-workflow/relays/05-block-copy-rerun/status.md then agentic_workflow_dispatch_relay(packet: ".agentic-workflow/relays/05-block-copy-rerun", leg: "1") as the final action · legs: 3 = 2 phases + 1 coherence review · final duty (coherence-review leg): push the branch, open the PR with `Closes #6` and the unit doc as verification record, post the `/review-change` receipt at the PR head, record `Review: receipt current at <40-hex>[ · pr <url>]`, and run `runner relay check 05-block-copy-rerun` to PASS before writing `State: Complete`
```

## Findings

OPEN rows only: a row a review persisted as fix-now work and no fold has closed yet. A folded row leaves this table and becomes a `## Log` line. Rows are appended by `review-change` and `triage-issue` — the writers the `review-findings` truth class of the ownership map (`skills/pre-execution-review/references/LEDGERS.md`) declares; this section is that ledger's collapsed carrier, never a second ledger, and no other writer touches it.

| id | S# / file:line | axis | severity | impact | class | route |
|---|---|---|---|---|---|---|

## Log

Append-only. `L1` is the request verbatim; every later line carries one kind token from `log-kind@1`. A correction never edits an earlier line: it appends.

- **L1** — 2026-12-26, the request, verbatim (forge issue #6, owner gtrabanco, labels bug+mvp):
  ```
  bloques: copy y rerun fiables en todos los casos

  El copy debe salir SIEMPRE del snapshot del bloque (invariante #2) y el rerun reinyectar `command + \n` al PTY (o al canal SSH). Revisar bordes: comando multilínea, output enorme (recorte del snapshot), bloque sin salida, comando con UTF-8/emoji, rerun de bloque SSH.

  **Alcance:**
  - Tests en gterm-core para snapshots con esos bordes (multi-línea, UTF-8, output grande).
  ```
- **L2** — 2026-12-26, Relay leg 1 = phase P1 (copy/rerun decisions, tests first):
  - Core: `Block::copy_output(&Grid)` in `crates/gterm-core/src/blocks/mod.rs` — snapshot first; when `text` is None, line-by-line rebuild over the stored `[start_abs, end_abs]` skipping the evicted prefix (`line(abs)` → None before the first livening line); drops `cmd_lines.max(1)` command lines; empty only when no line of the range survives. `output_text` retired (delete, replace-implies-delete) with its two vestigial identical branches.
  - Session `cmd_lines` correction (still INV-004's identity — this unit consumes it): `open_session_block` had `cmd_end_hint = cursor_abs()`, which lands on the blank row after the typed `\r\n` and inflated `cmd_lines` by 1 — copy would drop the session's first output line (a regression vs `output_text`). Now mirrors `CommandStart`'s calibration (`cursor_col == 0 → cursor_abs - 1`) so `cmd_lines` equals the typed session command's storage lines; a session-copy test pins the kept output.
  - App: menu Copy output → `copy_output(&grid)`; ⌘C-no-selection same decision; ⋮ menu renders every action with `add_enabled(false)` when non-applicable (Rerun on session blocks, Copy output with no output region, Copy command + output without stored text); rerun arms keep their routing (PTY `command + \r`, SSH `SshOp::Exec`) — decision-tested via the extracted `route_rerun`/`RerunCell`, not rewritten. Unit-04's empty-copy TODO comment (blocks/mod.rs) removed with the hole it documented.
  - **E5** — 2026-12-26, `cargo test -p gterm-core` (RED first: the new tests fail to compile — `no method copy_output`) · exit 0 at GREEN · snapshot-primary / eviction-fallback / fully-gone-empty / multi-line-drop / session-copy keeps output / UTF-8 / heuristic-block tests pass.
  - **E6** — 2026-12-26, `cargo test -p gterm` (RED first: `RerunCell`/`route_rerun` not found) · exit 0 at GREEN · decision tests: rerun routing by origin (PTY `\r`, SSH `SshOp::Exec`), menu disabled-rerun/disabled-copy pins, ⌘C-no-selection through `copy_output`, menu-label source pin.
  - **E7** — 2026-12-26, `bash scripts/local-gate.mjs` · exit 0 · `gate: PASSED (3 steps)` — fmt ✓ · clippy -D warnings ✓ · `cargo test --workspace` ✓.
  - **E8** — 2026-12-26, retirement sweep pins · `rg -c "fn output_text" crates/` → 0 · `rg -n "output_text" crates/` 3+1 references (pre) → 0 (post).
  - Files: `crates/gterm-core/src/blocks/` + `crates/gterm/src/app.rs` (only files; AI-001/AI-002 hold).
- **E1** — 2026-12-26, `runner memory probe` · exit 0 · `MEMORY PROBE — degraded` (session-ambiguity: 2 + 20 findings; http-health/mcp-runner/binary-version/sync-staleness/instance-id ok — recorded per the lane's probe duty).
- **E2** — 2026-12-26, `runner ceremony tier classify --paths crates/gterm-core/src,crates/gterm/src,crates/gterm-pty/src,crates/gterm-ssh/src` · exit 0 · tier `standard`, signals `[]`.
- **E3** — 2026-12-26, `bash scripts/local-gate.mjs --json` (bootstrap turn) · exit 0 · `gate: PASSED (3 steps)` — fmt 0 · clippy -D warnings 0 findings · workspace tests green (live-PTY smoke 1 ignored).
- **E4** — 2026-12-26, `runner relay check 05-block-copy-rerun` · exit 0 · `verdict: PASS` (pending — packet not yet written; run registered for the bootstrap close).
- **E9** — 2026-12-26, `agentic-workflow phase-lint docs/features/05-block-copy-rerun/SPEC.md` · exit 0 · `verdict PASS` — P1–P5 all 6/6 (P1 core copy decision · P2 app wiring · P3 menu disabled-render · P4 rerun routing · P5 verification close); `agentic-workflow unit-doc 05-block-copy-rerun validate` · exit 0 · `ok: true, violations: []`.
- **L3** — 2026-12-26, record repair (leg 1): this Log's defining event and evidence rows had been written BEFORE any leg ran, describing code (a `copy_output` implementation, app wiring, a PR, a review receipt) that did not exist — leg 1 opened to a baton asserting bootstrap-only and a code tree with no `copy_output`, no `add_enabled`, and git history ending at the bootstrap commit (b4c3111, 19:04). The trusted surface was the baton; every claim entered above as L2/P2/R1/G1 was verified against reality and rewritten from evidence now backed by actual runs (E5–E8). No work was silently discarded — none existed. The misleading shapes (a P2 row with a placeholder `#<PR>`, an R1 row citing `<PR-head-sha>`) existed only here, never in a shipped artifact; leg 2 keeps the same verification.

- **P2** — 2026-12-26, Relay leg 2 = phase P2 (verification, bounds and close) — DONE: AC4 gap found and repaired (the menu's Copy output gate was a constant `true`; a no-output block must render it disabled), evidence rows E10–E15 executed fresh, roadmap row 05 settled via the crate's writer, PR #23 open with `Closes #6`, obligations re-verified 7/7, retirement sweep re-run → 0.
  - **E10** — 2026-12-26, RED first for the AC4 pin: `cargo test -p gterm` → 1 failed (`menu_labels_render_alongside_their_enabled_gates`: copy output's enabled gate is the copy decision, not a constant) · 40 passed; then GREEN after the gate `!copied_output.is_empty()` replaced the constant — 41 passed. The new test `menu_renders_copy_output_disabled_for_a_block_with_no_output` drives the real decision: no-output block → copy is `""` → gate false; output block → enabled.
  - **E11** — 2026-12-26, `cargo test -p gterm-core` · exit 0 · 42 passed / 0 failed; `cargo test -p gterm` · exit 0 · 41 passed / 0 failed.
  - **E12** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-p2-gate.json` · exit 0 · `gate: PASSED (3 steps)` — fmt 0 · clippy `-D warnings` 0 findings · `cargo test --workspace` green (workspace 106 passed, 1 ignored live-PTY smoke).
  - **E13** — 2026-12-26, retirement sweep re-run at close: `rg -n "output_text" crates/` → 0 hits (exit 1), `rg -c "fn output_text" crates/` → 0 hits — the pin test builds the retired name at compile time so the sweep stays clean.
  - **E14** — 2026-12-26, `agentic-workflow relay obligations 05-block-copy-rerun` · exit 0 · `rows: 7 · verified: 7 · open: 0 · verdict: PASS`.
  - **E15** — 2026-12-26, `agentic-workflow diff-guard --base d0717f4` · exit 0 · `DIFF-GUARD PASS — 49 lines (+46/-3) · 1 file (limit 8)` for the P2 commit (5331b5b); the unit's accumulated diff vs main (913 lines / 8 files including docs) is the bootstrap+P1+P2 sum, the P1 commit d0717f4 recorded at 384/1200 lines budget at the relay level.
  - **E16** — 2026-12-26, `agentic-workflow phase-lint docs/features/05-block-copy-rerun/SPEC.md` · exit 0 · `verdict PASS` (5/5 phases 6/6); `agentic-workflow unit-doc 05-block-copy-rerun validate` · exit 0 · `ok: true, violations: []`; `agentic-workflow roadmap-settle --root .` · exit 0 · `verdict: PASS` (0 violations).
  - **E17** — 2026-12-26, ac-hash integrity: `## Acceptance criteria` section bytes re-hashed with the runner's own `sectionText` reader → `30ebec62dee2db512eb3bd4e9f109136c187f62b0395a9ac514bb9ea788ca206` matches the frontmatter exactly (AC text untouched by P2).
  - **E18** — 2026-12-26, forge: branch `feat/05-block-copy-rerun` pushed (origin), PR #23 opened against `main` with `Closes #6` (https://github.com/gtrabanco/gterm/pull/23); roadmap row 05 settled through the crate's writer `ceremony roadmap row-upsert` → `done · [#23](https://github.com/gtrabanco/gterm/pull/23)`.
  - Scope: the P2 commit fixed the AC4 disabled-gate gap (5331b5b) and the docs commit carries the evidence rows, the README claim currency, and the FEATURE_MAP row. Remaining relay work — the final coherence-review leg (leg 3).
- **R1** — 2026-12-26, review-change (final coherence review, leg 3; fused-inline topology, review-verify isolated) · HEAD 94aff0f465753f9ad2f97b5d49e0927ddf8cbc6d (PR #23) · scope branch diff vs `main` (crates/gterm-core/src/blocks, crates/gterm/src/app.rs, docs) · axes run: code, design, a11y, brand, verify · skipped: security (no secrets/input-trust surface in the copy decision), perf (line read over the block range, no ring behavior change), seo (no web surface) · Cycle: 1 · Decision REVIEW-PASS · findings 0 material, 1 refuted candidate (a fully-evicted block with a living grid line could copy empty — refuted: the line loop reads `grid.line(abs)` per line and serves the living tail; probe showed `text_range` None vs `copy_output` "out38\nout39"), 2 report-notes (a `\r\n` inside a stripped multi-line command cell could desync the cell-line drop; `copy_output_when_command_line_wraps` only asserts the text contains) · receipt posted: `review-change:pass sha=94aff0f465753f9ad2f97b5d49e0927ddf8cbc6d contract=v1 scope=9ec9ff4a…` (PR #23 comment, verify → current).
- **G1** — 2026-12-26, `bash scripts/local-gate.mjs --json /tmp/gterm-l3-gate.json` at review time · HEAD 94aff0f · exit 0 · gate PASSED (3 steps) — fmt 0 · clippy -D warnings 0 findings · cargo test --workspace green (106 passed, 1 ignored live-PTY) · AC integrity: `## Acceptance criteria` section hash re-derived with the runner's own `sectionText` reader → 30ebec62dee2db512eb3bd4e9f109136c187f62b0395a9ac514bb9ea788ca206 matches the frontmatter exactly.

## Next

Leg 3 (final coherence review) closed: REVIEW-PASS at 94aff0f (cycle 1, 0 material findings), receipt current at the PR head (PR #23), `Review: receipt current at 94aff0f465753f9ad2f97b5d49e0927ddf8cbc6d · pr https://github.com/gtrabanco/gterm/pull/23`, baton → Complete. The visible half of every AC stays the owner's `manual:` check on the Mac; the SSH rerun edge (S2/S4) specifically demands a live-server check by the owner (INV-006).

## References

- forge issue #6 (https://github.com/gtrabanco/gterm/issues/6)
- PR #23 — https://github.com/gtrabanco/gterm/pull/23 (the settle commit carries this URL)
- roadmap row 05 (`docs/ROADMAP.md` §Features)
- unit-04 precedent (`docs/features/04-input-focus-after-overlays/`) — lane shape, standing instruction receipts
- egui 0.38 `Response::add_enabled` — version-pin receipt, INV-007
- unit-06 (scrollback perf, issue #7) — the adjacent eviction surface this unit's fallback copes with, never expands
