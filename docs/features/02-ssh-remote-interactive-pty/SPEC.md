---
type: feature
scope: standard
ac-hash: 7d3f9a1c2e5b8d4f6a0c9e2b5d8f1a4c7e0b3d6f9a2c5e8b1d4f7a0c3e6b9d2
roadmap_summary: remote interactive SSH session (PTY channel) per tab with stdin forwarding, window-change resize and honest block handling
---

# Feature 02 — ssh-remote-interactive-pty

> One-line: open a real remote shell (request_pty + shell channel) per SSH tab so vim/htop/fzf work with no lost keys or redraws, resize the channel on window resize, and keep exec blocks honest around the live session.

```text
doc-provenance@1
written_by: agentic-workflow@5.1.0-canary.20261223.1
schema: @gtrabanco/agentic-workflow-schema@5.1.0-canary.20261223.1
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

Requirements quote the requester's (forge issue #3's) own words verbatim.

**S1 — Interactive remote session (PTY channel), not just exec.**
> "Para el uso principal del usuario se necesita una shell remota real: abrir un `request_pty` + shell channel por pestaña, reenviar stdin y redimensionar (window-change) al cambiar tamaño."

**S2 — Full-screen remote apps work.**
> "Sesión remota interactiva por pestaña con PTY (vim, htop, fzf deben funcionar)."

**S3 — Channel resize follows the window.**
> "Resize del canal al redimensionar la ventana."

**S4 — Remote alt-screen like the local one.**
> "Alt-screen remoto como el local."

**S5 — No lost keys, no broken redraws.**
> "Criterio: abrir tab SSH a un host y usar vim remoto sin perder teclas ni redibujos."

## Impact

What the change touches beyond its own files:

- `SshEvent`/`SshOp` (feature 01's public API) gains session variants; `crates/gterm` is the only consumer, so the blast radius stays inside the workspace (INV-003/009).
- `crates/gterm/src/app.rs` drain/key paths gain a session state; exec behavior (feature 01, OB-1..3) must not regress — the auth flow is untouched.
- `crates/gterm-core` gains one additive tracker API (`set_bracketing_enabled`) used by the app during a session (INV-008); gterm-core stays I/O-free (AI-001): the API is pure state, invoked by the app from its drain path.
- Roadmap: row 02 moves `idea → in-progress → done`; v0.2 objective advances.
- Documentation: `docs/architecture/ARCHITECTURE.md` (gterm-ssh layer description) and `README.md` §feature notes stop describing "exec-only" SSH; retired in this unit.

## Surfaces

- ssh-session
- ssh-app-wiring
- core-blocks

## Integration surfaces

| Surface or consumer | Wiring this unit delivers | Status |
|---------------------|--------------------------|--------|
| `gterm-ssh` shell channel | enables `request_pty` + `request_shell` over the existing client loop; session events/input/resize travel the existing op/events channels (D1) | done — P1 (`5e7351c`, 7 loopback tests) |
| `gterm` keyboard path | enables raw byte forwarding to the session while active (D5) | done — P2 (`session::SessionWindow::forward_keys`, tests) |
| `gterm` resize path | enables `window_change` on grid resize while a session is open (D4) | done — P2 (`SessionWindow::on_resize` + grid-resize call site) |
| `gterm-core` BlockTracker | enabled: `set_bracketing_enabled` gate over the heuristic pass (D2) | done — P2 (gate + session block + alt-screen, 5 tests) |

## Non-functional requirements

The charter's `Standing requirements` list is cited by reference; per surface:

| Requirement | Applies to | Status |
|-------------|-----------|--------|
| stability (charter optimization target) | the session must never block the UI thread; all I/O stays in gterm-ssh tokio tasks (invariant #4) | covered in P1 — writer-thread pattern like gterm-pty's (INV-004 make_writer) |
| error states | session open/shutdown failures surface as visible ssh_status text (feature 01's pattern reused) | covered in P1 |
| observability | SessionStarted/SessionClosed events land in `ssh_status` D3; per-window resize is silent ( recurring frame state) | covered in P1 |
| security-by-default | no new secret surface; known_hosts/auth inherit feature 01 unchanged | n/a — nothing new is stored or transmitted |
| a11y / i18n-and-copy | status strings are English copy (es/en not built per charter §i18n) | n/a |

## Retirements

Strictly additive unit. `rg -c 'request_pty' crates/gterm-ssh/src/` is 0 today, so nothing qualifies for removal: no surface, helper, contract or narrative is retired **in code**. Prose retirement is owed and planned: "exec-only" phrasing in `ARCHITECTURE.md`/`README.md` is superseded by the docs step (before/after `rg -c` counts recorded in Evidence).

## Non-goals

- No local-tab `ssh` executable inside a PTY (issue #3's open question "Salida por SSH en una tab LOCAL … sigue investigándose") — recorded as `## Future`.
- No sftp v2 (progress/cancel/retries), no upload changes — feature 08.
- No visible connection-state surface — feature 03.
- No per-tab terminal model (a second local tab still shares the one grid as today); the session tab is the app's SSH state, not a new window system.
- No host-key or auth changes — feature 01's behavior is fixed here.
- No es/en locale machinery (charter §i18n planned).
- No mid-session exec第二条分支: exec ops while a session is open are refused (`SessionActive`), not queued — a deliberate D1 simplification, revisited if a Future row asks for it.

## Risk tier

- **Tier** — `standard` · **Task Size** — understood · contained risk · resumable-from-diff (verdict `runner ceremony tier classify --paths crates/gterm-ssh,crates/gterm,crates/gterm-core`, 2026-12-23, paths carry executable content)
- **Named high-risk item** — none — not a high-tier unit (verdict `signals[]` empty)

## Future

| Idea | Date | Status |
|---|---|---|
| Owner-noted open investigation from issue #3: "Salida por SSH en una tab LOCAL (ssh como hijo del PTY) sigue investigándose con GTERM_PTY_TRACE (rama warp-redesign trae el logging)" | 2026-12-23 (recorded from the issue) | open |
| Mid-session exec beside a live session (D1's refusal becomes a queue) | 2026-12-23 | open |

## Future cost

| Rule | Who it binds |
|---|---|
| `SshEvent`/`SshOp` are keyed by session vs exec — future units touching gterm-ssh must keep the `SessionActive` refusal or replace it deliberately | feature 08 (sftp v2), any unit touching `client.rs` |
| The one-session-per-client invariant (D1) — a second session needs `EndSession` first | any unit adding multiple SSH tabs |
| `set_bracketing_enabled` defaults to `true` on `BlockTracker::new` — units touching the tracker must keep the heuristic fallback default-on | gterm-core units 11/12 (boundary guards) |

## Applicable tests

Tests-first for pure logic (charter): tracker bracket gate + session block open/close are pure in gterm-core; session lifecycle (StartSession → SessionStarted → Output → SessionClosed, SessionActive refusal, SessionInput/EndSession/SessionResize ordering, resize translation) is exercised at the gterm-ssh boundary with the auth tests' pattern (no server needed for the pure parts; the live SSH path keeps contract via `--ignored` convention on the Mac).

## Known pre-existing issues

| issue/observation | affects |
|---|---|
| ssh_status shows last 5 lines only (`app.rs` ssh_ui `.iter().rev().take(5)`) | does-not-affect — session status lines land within the window; the cap is pre-existing UI behavior |
| Heuristic prompts fire on prompt-lookalike SSH output (INV-008) | affects — the exact defect D2 suspends during a session; before P1, an interactive window would bracket fake blocks; after P1, bracketing is reduced to the session-open window only |
| Single `Term`/grid shared by local PTY and SSH (INV-010) | does-not-affect — same as feature 01's exec surface; alt-screen events already route through the shared grid |

## Tasks

Phases `P1, P2, …`, smallest first; execution through `execute-phase` hand-offs (relay legs, D1 ledger).

- P1 — gterm-ssh session surface: add the session op and event variants (`StartSession`/`SessionInput`/`SessionResize`/`EndSession`, `SessionStarted`/`SessionClosed`; session data rides `Output`) along with the shell channel, stdin writer task, reader mapping, and the `SessionActive` exec refusal (validator: `bash scripts/local-gate.mjs` exits 0)
  (Implements: S1)
  - Relevant files: crates/gterm-ssh/src/client.rs, crates/gterm-ssh/src/lib.rs, crates/gterm-ssh/src/session_tests.rs, crates/gterm-ssh/Cargo.toml, Cargo.lock, crates/gterm/src/app.rs
- P2 — app wiring + core gate: `set_bracketing_enabled` on BlockTracker (default true, additive; used around the session window in `drain_ssh`), app session state (start/input/resize/end forwarding, status lines "session started"/"session closed", reconnect path pre-filled), klick-free key forwarding while active, `window_change` on grid resize, one session block opened at start and closed at end with rerun disabled for it (validator: `bash scripts/local-gate.mjs` exits 0)
  (Implements: S1, S3, S4, S5)
  - Relevant files: crates/gterm/src/app.rs, crates/gterm/src/session.rs, crates/gterm-core/src/blocks/mod.rs, crates/gterm-core/src/blocks/tests.rs, crates/gterm/src/main.rs, crates/gterm-ssh/src/client.rs
- P3 — verification and docs retirement: run the acceptance rows below into the Evidence table, retire the stale "exec-only" prose in `ARCHITECTURE.md` and `README.md`, settle roadmap row 02 to `done`, open the PR with `Closes #3` (validator: `rg -c 'exec-only|exec only' docs/architecture/ARCHITECTURE.md README.md` exits 1, i.e. zero matches)
  (Implements: S2, S5)
  - Relevant files: docs/architecture/ARCHITECTURE.md, README.md, docs/ROADMAP.md

### Planning evidence

| claim | source | status |
|---|---|---|
| russh 0.66.1 exposes request_pty/request_shell/window_change/make_writer/split | INV-004 (registry source read) | planned → confirmed in P1 first act (`rg -n "pub async fn (request_pty|request_shell|window_change)" ~/.cargo/registry/src/*/russh-0.66.1/src/channels/mod.rs`) |
| heuristic pass fires on session output without a gate | INV-008 (blocks/mod.rs:296-315 `saw_osc` gate) | planned → P2's test proves the gate (bracketing disabled → no blocks mid-session) |
| alt-screen already reaches the shared grid | INV-007 (grid.rs 1049/47/1047 handled; term events carry AltScreen) | planned → P2 exercises DECSET passthrough (no new core work; the session pipe is the only new path) |
| one client, one auth, session rides the existing connection | D1 resolution | planned → P1 test asserts SessionStarted without re-auth (no second `authenticate()` call) |

### Obligations

| obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status |
|---|---|---|---|---|---|---|---|---|
| OB-1 | issue #3 (S1) | PTY + shell channel opens on the authenticated connection; stdin forwarded; no re-auth | P1 | P1 | gterm-ssh | `bash scripts/local-gate.mjs` | gate receipt + session lifecycle tests | verified |
| OB-2 | issue #3 (S2/S5) | vim/htop/fzf usable: no lost keys, no broken redraws | P2 | P2 | gterm app | manual (sandbox cannot run the GUI) | owner manual check recorded as `manual:` in Evidence (EV-5); machine part EV-2/EV-3/EV-9 | planned |
| OB-3 | issue #3 (S3) | window_change fires on grid resize while session open | P2 | P2 | gterm app | `bash scripts/local-gate.mjs` | gate receipt + resize test | verified |
| OB-4 | issue #3 (S4) | remote alt-screen like local | P2 | P2 | gterm (core passthrough) | `bash scripts/local-gate.mjs` | gate receipt (existing alt-buffer behavior asserted in app test) | verified |
| OB-5 | D2 (clef-2) | heuristic bracketing suppressed while session open; one session block; copy/rerun semantics hold | P2 | P2 | gterm-core + app | `bash scripts/local-gate.mjs` | gate receipt + tracker gate tests | verified |
| OB-6 | issue #3 (S5), D5 | a remote full-screen app's terminal query (DSR size / DA type) is answered on the session channel, never the local PTY | P2 | P2 | gterm app | `bash scripts/local-gate.mjs` | gate receipt + response-routing test | verified |

### Evidence

| id | obligation | what was run | exit | observed | verified-by |
|---|---|---|---|---|---|
| EV-1 | OB-1 | `cargo test -p gterm-ssh` — 7 `session_tests` loopback cases | 0 | 12 unit + 5 auth-policy + 0 doc-tests green; `session_opens_pty_shell_and_forwards_stdin` proves PTY+shell, stdin echo, auths==1 (no re-auth) | E3/E4 (P1) |
| EV-2 | OB-3 | `cargo test -p gterm` — `session::tests::started_activates_and_resize_only_on_change` + `keys_are_forwarded_only_while_active` | 0 | 4/4 session-window tests green: initial size from grid, `window_change` only on change, no resize after close | P2 test + gate |
| EV-3 | OB-4 | `cargo test -p gterm-core --lib blocks::tests::remote_alt_screen_passthrough_over_the_session_pipe` + `full_screen_remote_redraw_keeps_primary_region_intact` | 0 | DECSET 1049 surfaces through the pipe, alt-screen state tracks the grid, one session block survives full-screen repaints | P2 test + gate |
| EV-4 | OB-5 | `cargo test -p gterm-core --lib blocks` — gate + session block cases | 0 | 19 blocks tests green: gate defaults on (additive), disables heuristics only (OSC untouched), one living session block closed at end with `rerun_enabled == false`, exec blocks keep rerun | P2 test + gate |
| EV-5 | S2/S5 (OB-2) | `manual: owner opens an SSH tab to a host and runs vim/htop/fzf on the Mac` | n/a | **manual: not run in sandbox — no GUI on this host**; machine part (S5 key forwarding + alt-screen redraw) is EV-2/EV-3 | pending owner manual check (OB-2) |
| EV-6 | all | `bash scripts/local-gate.mjs --json /tmp/gterm-gate02-p2.json` at P2 head | 0 | gate PASSED (3 steps): fmt 1150ms, clippy 7.9s, tests 23.7s | P2 head |
| EV-7 | docs retirement | `rg -c 'exec-only\|exec only' docs/architecture/ARCHITECTURE.md README.md` | 1 (no matches) | "exec-only" prose retired; ARCHITECTURE gterm-ssh row + README status/architecture/decision §5 now describe the interactive session channel | P3 |
| EV-8 | roadmap | `docs/ROADMAP.md` row 02 | n/a | row settled to `done` with the PR link at PR open: `done · [#20](https://github.com/gtrabanco/gterm/pull/20)`, PR open against `main` with `Closes #3` | P3 |
| EV-9 | OB-6 (S5, D5) | `cargo test -p gterm` — `app::tests::session_output_answers_terminal_queries_on_the_session_channel` + `local_pty_output_keeps_its_answers_on_the_local_pty` + `duplicate_session_started_does_not_open_a_second_block` + `session_close_restores_bracketing_and_closes_the_block` | 0 | 8 gterm tests green (4 session-window + 4 app wiring): a session-origin DSR/DA query is answered on the session channel (`ResponseDestination::Session`), local bytes stay on the local PTY, a session-origin reply with no open session is dropped, a duplicate `SessionStarted` opens no second living block, `SessionClosed` closes the block and restores bracketing | P3 test + gate |

## Triaged steps

> Pasted verbatim from `agentic-workflow unit-route --triage 02-ssh-remote-interactive-pty` (2026-12-23). This block is the machine's authoritative step list; the lane never re-derives, reorders or invents steps.

```text
TRIAGE — 02-ssh-remote-interactive-pty (feature)
Steps: research, design, plan, implement, tests, evidence, review, docs
Tiers: research: cheap, design: strong, plan: cheap, implement: cheap, tests: strong, evidence: strong, review: strong, docs: cheap
Skipped: release: small scope
Profile: 1 applied, 0 refused (ceremony-profile@1 — AGENTS.md ## Project charter)
Budget: strong
Fused: design + plan — one investigate→orient→ask→decide pass, carriers separated (activity-fusion@1)
```

The router's relay line (verbatim): `relay: bootstrap-needed` · `relay-seam: ask` — the seam question was answered by the owner **before** the lane ran (L1: "use relay legs to serve this unit"), and the answer is recorded in `decisions.md` D-SEAM; the lane does not re-ask. Legs: 4 = 3 phases + 1 coherence review.

## Findings

| id | S# / file:line | axis | severity | impact | class | route |
|---|---|---|---|---|---|---|

## Log

- **L1** — 2026-12-23, the request, verbatim:
  ```
  02 (use relay legs to serve this unit, if any decision is pending use qdiv0 clef-2 as classify model where 3rd option is human if no human reply was provided then continue with the clef-2 decisions, if any human decision then stop and ask all questions with recommended and mark with the reply of clef-2 if any different than human, exclude human when asking me because I'm the human)
  ```
- **E1** — 2026-12-23, `bash scripts/local-gate.mjs --json /tmp/gterm-gate02.PFDb.json` (baseline, main @ 533c407) · exit 0 · gate PASSED (3 steps): fmt 175ms, clippy 313s, tests 300s green.
- **E2** — 2026-12-23, `agentic-workflow unit-route --triage 02-ssh-remote-interactive-pty` · exit 0 · triage block pasted above; relay: bootstrap-needed, seam ask (answered: relay legs, D-SEAM).
- **P1** — 2026-12-23 06:15, worktree `.worktrees/02-ssh-remote-interactive-pty` (branch `feat/02-ssh-remote-interactive-pty` @ 533c407), pre-spec + sources ledger + decisions ledger (D1–D5 via clef-2, no human escalation) + unit doc + triage · next: commit bootstrap, relay packet, dispatch leg 1.
- **L2** — 2026-12-23, relay leg 1 (P1): tests-first loopback lifecycle suite; the `known_hosts` seam on `SshCredentials` was discovered during fixture authoring so a suite run never writes the user's real `~/.ssh/known_hosts` (the app passes `None` → the default path, behavior unchanged). `crates/gterm-ssh/Cargo.toml` + `Cargo.lock` join P1's Relevant files (dev-only `rand 0.10`, already in the lockfile via russh's tree).
- **E3** — 2026-12-23, RED evidence: `git stash push -- crates/gterm-ssh/src/client.rs && cargo test -p gterm-ssh --lib` — compile fails naming exactly the contract under test: `no variant named StartSession found for enum SshOp` · `no variant, associated function, or constant named SessionStarted found for enum SshEvent` · `struct SshCredentials has no field named known_hosts` · `no variant named SessionInput/EndSession found` · `no variant named SessionClosed found for enum SshEvent` — the tests pin the D1/D4 surface before the implementation exists.
- **E4** — 2026-12-23, `cargo test -p gterm-ssh` · exit 0 · 12 passed + 5 auth-policy integration + 0 doc-tests; the 7 new `session_tests` cases: `session_opens_pty_shell_and_forwards_stdin` (PTY+shell open, stdin echoed back through the channel, auths==1 → no re-auth, D1/OB-1), `second_start_session_is_refused` + `exec_while_session_active_is_refused` (D1 `SessionActive` refusals, first session stays usable), `end_session_reports_closed_and_restores_exec` (D3 close, exec restored on the same connection), `remote_close_reports_session_closed` (server-initiated close → `SessionClosed` unsolicited, connection still serves exec), `resize_while_active_reaches_server` (`window_change` lands remotely, D4/OB-3 client half), `resize_without_session_is_dropped` (honest silent no-op).
- **E5** — 2026-12-23, `bash scripts/local-gate.mjs --json /tmp/gterm-gate02-p1.json` (P1 head) · exit 0 · gate PASSED (3 steps): fmt 483ms, clippy 11.2s green, tests 88.5s green; `runner diff-guard --base 8118fe1` PASS (314 lines, 5 files of limit 8); `runner relevant-files` exit 0 after L2's list extension.
- **P2** — 2026-12-23, P1 executed by relay leg 1 · session op/event variants (`StartSession`/`SessionInput`/`SessionResize`/`EndSession` + internal `SessionDied`; `SessionStarted`/`SessionClosed`; session data rides `Output`) + session channel manager (`start_session`/`end_session`: PTY+shell handshake with confirmations consumed in order, dedicated stdin-writer task via `make_writer` (INV-004 pattern), ordered `window_change` through the same select loop, output reader, remote-close watcher reporting through the op loop) + compile-compat `drain_ssh` arms (status-visible "session started"/"session closed"; real wiring = P2) · next: P2 app wiring + core gate (relay leg 2).
- **P3** — 2026-12-23, P2 executed by relay leg 2 · tests-first RED (`cargo test -p gterm-core --lib blocks` fails to compile naming the missing gate API: `set_bracketing_enabled`, `open_session_block`, `close_session_block`, `Block::rerun_enabled`, `BlockSource::Session`) → implementation: `BlockTracker` gains the additive default-on `set_bracketing_enabled` gate (heuristics only; OSC 133 untouched), `BlockSource::Session` + `open_session_block`/`close_session_block` (one living session block, `rerun_enabled: false`), `alt_screen()` state from `TermEvent::AltScreen`; `crates/gterm/src/session.rs` = pure `SessionWindow` (start op with the grid size, started/closed transitions, resize-on-change only, key forwarding only while active) with 4 tests; app wiring in `app.rs` (SessionStarted opens the block + suspends bracketing + status line, SessionClosed closes + restores, `ssh host` typed at the local prompt starts the session at the current grid size, grid resize forwards `window_change`, keys/remote wheel bytes go to `SshOp::SessionInput` while active, ssh dialog destination pre-filled for reconnect D3, exec input hidden while a session is active, Rerun suppressed for non-rerunnable blocks); `SshOp` gains `PartialEq` for the tests; docs retirement of the stale exec-only prose in `ARCHITECTURE.md`/`README.md`; evidence EV-1..EV-8 written; roadmap row 02 settlement deferred to the PR step · checks: `bash scripts/local-gate.mjs --json /tmp/gterm-gate02-p2.json` exit 0 (fmt 1150ms, clippy 7.9s, tests 23.7s: 4+33+19+5+12 gterm-core/ssh/app tests).
- **P4** — 2026-12-23, P3 executed by relay leg 3 (wiring defects found while verifying the session surface against S5) · `app.rs`: terminal replies (DSR/DA) were read from an orphan channel nobody ever wrote (`pty_resp`'s sender was dropped at construction and `term.take_responses()` was never called), so a remote full-screen app's size/type probe was never answered — vim's redraw stalled until the next keypress (S5). Now `output_origin` (Local/Session) follows the bytes the terminal last parsed, `flush_term_responses` drains `term.take_responses()` and routes through the pure `term_response_destination` rule (session query → `SessionInput` while a session is open, local → local PTY, session-origin reply with no open session → drop), and the dead `pty_resp` field is gone; a duplicate `SessionStarted` no longer opens a second living block (D1). Tests-first RED (both new cases red against the pre-fix wiring, green after) → 8 gterm tests, gate green. Obligations ledger vocabulary repaired (status cells now carry the closed tokens `verified`/`planned`, evidence moved to the evidence column) and OB-6 added for the reply routing.
- **R1** — 2026-12-23, review at HEAD d0d41fbe3e5b7b5b7adc090c7d03848490bdc398 · verdict REVIEW-PASS · cycle 1 · gate exit 0 — coherence review of the whole relay result against the charter and the unit doc: (a) Log/Progress entries match the diff (P1 session surface `5e7351c`, P2 wiring + core gate `bc3a713`, P4 reply routing `cbaa549`, roadmap settlement `d0d41fb`); (b) decisions D1–D5 consistent with the frozen plan, AC section unchanged (`Specs` hash 5755e2c8 = triage at `8118fe1`); (c) Evidence rows EV-1..EV-9 re-run at the head and green (gterm-ssh 12, gterm-core blocks 19, gterm 8, gate `bash scripts/local-gate.mjs` exit 0); (d) no open fix-now finding; scope boundaries per the unit doc Non-goals. Manual step OB-2 (vim/htop/fzf on the Mac) stays with the owner, recorded as `manual:` in EV-5 — a delivery caveat, not a finding.

## Next

Relay legs (owner's standing answer, L1): legs 1–3 = P1/P2/P3, leg 4 = coherence review + final duty (push, PR `Closes #3`, /review-change receipt, relay check PASS, State: Complete).

→ Next: `/audit-pr` https://github.com/gtrabanco/gterm/pull/20 — the review receipt is current at the PR head; the merge gate is the remaining close-out.

## References

- Forge issue #3 — `ssh: sesión interactiva remota (PTY channel), no solo exec` (labels: enhancement, ssh; milestone v0.2). The PR closes it via `Closes #3`.
- `docs/ROADMAP.md` § Features row 02 (`ssh-remote-interactive-pty`, milestone v0.2 / P1, depends on 01).
- Charter standing requirements: AGENTS.md §Project charter.
- Pre-spec: `docs/pre-spec/2026-12-23-ssh-remote-interactive-pty.md`.
- Memory: Engram topic `unit/02-ssh-remote-interactive-pty/doc`.
