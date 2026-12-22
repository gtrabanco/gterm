---
type: feature
scope: small
ac-hash: pending-design
roadmap_summary: SSH auth that distinguishes no-password from wrong-password, supports keyboard-interactive one-time prompt, never loops silently
---

# Feature 01 — ssh-auth-non-interactive

> One-line: what this unit doc is. Non-interactive SSH auth done honestly: password + keyboard-interactive with bounded retries and visible errors, from the connect dialog.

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

Requirements quote the requester's (the forge issue's) own words verbatim. A later correction is appended under its own id (`S1a`, …) and never rewrites the id it corrects.

**S1 — Distinguish no-password from wrong-password in the tab status.**
> Al fallar auth, distinguir 'no hay contraseña configurada' de 'contraseña incorrecta' y decirlo en el status de la pestaña.

**S2 — Keyboard-interactive auth with a one-time prompt.**
> Si el host usa keyboard-interactive, implementarlo (russh lo soporta) con prompt de una sola vez.

**S3 — Bounded retries, error visible: never a silent infinite loop.**
> Nunca un loop infinito silencioso: máx. N reintentos y error visible.

**S4 — Password hosts connect at first try; failures show as text, not a mute tab.**
> Criterio: conectar a un host con contraseña desde el dialog funciona a la primera; un fallo se muestra como texto, no como tab muda.

## Impact

What the change touches beyond its own files:

- `gterm` (app) is the only consumer of `gterm-ssh`: it calls `SshClient::start(target, tx)`. Adding password/keyboard-interactive auth requires the dialog to carry a password into the connection attempt, so `start`'s input changes shape — and that call site is the app's SSH flow in `crates/gterm/src/app.rs`.
- The `gterm-ssh-status` window (`app.rs`) displays `ssh_status` lines; S1/S3 deliver new failure kinds as text there.
- Issue #2's own body describes the current failure ("russh devuelve 'Auth failed' en loop" on exec channels); this unit's auth improvements do not change the exec-only channel surface — the remote interactive PTY session stays feature 02 (issue #3).
- No doc narrates the auth method list today (ARCHITECTURE.md says only "connection, exec channel streaming, sftp upload"); the auth behavior is documented in code comments — no doc retirement is owed unless prose names the old single-method truth.

## Surfaces

- ssh-auth
- ssh-dialog

## Integration surfaces

| Surface or consumer | Wiring this unit delivers | Status |
|---------------------|--------------------------|--------|
| `gterm` app SSH connect dialog | enables a password field whose value reaches `SshClient::start` over the existing channel API | lands in P1 |
| `gterm-ssh` `authenticate()` | enabled: password + keyboard-interactive methods after agent/identity-file attempts, with the typed failure kinds of S1 | lands in P1 |

## Non-functional requirements

The charter's `Standing requirements` list is owned by `AGENTS.md` §Project charter and cited by reference; how this unit answers it per surface:

| Requirement | Applies to | Status |
|-------------|-----------|--------|
| security-by-default | the password value: never logged, never pushed to `ssh_status`, never replicated into block text | covered in P1 — password flows only into the auth call inside `gterm-ssh`, behind the UI-no-IO boundary |
| error states | every auth failure kind ends as visible status text (S1, S3) | covered in P1 — S1, S3 |
| observability | failed attempts are reported once, bounded (`ssh_status` window) | covered in P1 — S3 |
| a11y | password field in the dialog | n/a — desktop app, single user; dialogs follow the existing egui input pattern |
| i18n-and-copy | status strings are UI copy | n/a — es/en not built (charter §i18n: planned); strings stay English copy |

## Retirements

Strictly additive unit: no surface, helper or contract is removed. The generic tail error `"no authentication method worked for …"` stays and its text is refined by S1 — nothing qualifies as a retirement, so the answer is: nothing can be removed, the unit only widens `authenticate()`'s method set and adds failure kinds.

## Non-goals

- No remote interactive PTY session (feature 02 / issue #3); exec channels are unchanged.
- No interactive host-key prompt: known_hosts learn-on-first-use + MITM rejection unchanged (`client.rs` trade-off comment).
- No sftp flow changes: sftp runs on the same authenticated session; auth is connection-scoped.
- No es/en locale machinery for the new strings (charter §i18n: es/en planned, not built).
- No new dependency: russh's keyboard-interactive support is in the tree already (issue #2: "russh lo soporta").
- No change to `target.rs` parsing (dest/user/port/config resolution untouched).

## Risk tier

The tier is computed, never chosen. Verbatim verdict fields from `runner ceremony tier classify` (run 2026-12-22, this worktree):

- **Tier** — `standard` · **Task Size** — understood · contained risk · resumable-from-diff (ceremony: unit-doc; verification: gates)
- **Named high-risk item** — none — not a high-tier unit (verdict `signals[]` is empty)

## Future

none — the owner deferred nothing into this unit folder. Features 02–03 are separate roadmap rows, not deferrals of this unit.

## Future cost

| Rule | Who it binds |
|---|---|
| Auth-failure status text stays kind-distinguishing (no-password vs wrong-password) — feature 03 (connection state) must not collapse the kinds back into one string | any later unit touching `ssh_status` or `authenticate()` |
| keyboard-interactive stays single-shot; retries stay bounded | any later unit touching `authenticate()` or the connect dialog |

## Applicable tests

Pure-logic tests first (charter §Testing philosophy): the unit's testable decision surface is the auth-failure classification (S1 texts) and the retry-cap behavior (S3) if extracted as a decision helper in `gterm-ssh`; the dialog wiring is exercised through the gate. The live SSH path keeps its contract via the existing `--ignored` PTY smoke test convention (`cargo test -p gterm-pty -- --ignored` on the Mac). Triage skipped a dedicated tests step (`tests: trivial scope`), so: tests are written alongside P1 where pure logic allows, verified through the gate.

## Known pre-existing issues

| issue/observation | affects |
|---|---|
| `ssh_status` display window shows the last 5 status lines only (`app.rs` ssh_ui `.iter().rev().take(5)`) | does-not-affect — S3's visible error lands within that window; the cap itself is pre-existing UI behavior this unit does not change |
| `authenticate()` returns one generic error today (client.rs:268) | does-not-affect — it is the state this unit replaces (S1); not a pre-existing defect elsewhere |

## Tasks

Phases are labelled `P1, P2, …`; execution proceeds through `execute-phase` hand-offs, one phase per turn.

- P1 — implement auth: password + keyboard-interactive with bounded retries and failure-kind texts, wired from the dialog (validator: `bash scripts/local-gate.mjs` exits 0)
  (Implements: S1, S2, S3, S4)
  - Relevant files: crates/gterm-ssh/src/client.rs, crates/gterm-ssh/src/lib.rs, crates/gterm/src/app.rs

### Planning evidence

| claim | source | status |
|---|---|---|
| russh supports keyboard-interactive (`authenticate_keyboard_interactive`-family API) | issue #2's claim "russh lo soporta" | planned — P1 first act verifies the pinned russh's API in Cargo.lock before implementing |
| app never does I/O on the UI thread (AI-002) | AGENTS.md §Invariants #4 | planned — P1 keeps auth inside `gterm-ssh`; the dialog passes only the value over the existing channel API |

### Obligations

The ledger shape (`obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status`, status vocabulary `planned → verified`), owned by `skills/pre-execution-review/references/LEDGERS.md` §2:

| obligation-id | authority-source | affected-use-case-or-invariant | phase | task | implementation-owner | validator | required-evidence | status |
|---|---|---|---|---|---|---|---|---|
| OB-1 | issue #2 (S1) | no-password vs wrong-password distinguishable in tab status | P1 | P1 | gterm-ssh + app | `bash scripts/local-gate.mjs` | gate receipt + failure-kind decision code | verified |
| OB-2 | issue #2 (S2) | keyboard-interactive single-shot prompt | P1 | P1 | gterm-ssh | `bash scripts/local-gate.mjs` | gate receipt | verified |
| OB-3 | issue #2 (S3) | retry cap with visible error; no silent loop | P1 | P1 | gterm-ssh | `bash scripts/local-gate.mjs` | gate receipt + cap constant test | verified |
| OB-4 | issue #2 (S4) | password host first-try connect from the dialog | P1 | P1 | gterm-ssh | manual (sandbox cannot run the GUI) | owner manual check recorded as `manual:` in Evidence | planned |

Evidence per row: OB-1 `crates/gterm-ssh/src/auth.rs` (`AuthFailure`, `failure_message`) + test `auth_policy.rs::no_password_and_wrong_password_are_different_kinds`; OB-2 `keyboard_interactive_phase` answers one info-request then refuses further prompts + test `keyboard_interactive_prompt_is_one_shot`; OB-3 `MAX_AUTH_ATTEMPTS = 3` and the `AuthPolicy::attempt()` gate + tests `retry_cap_is_three_attempts`, `attempts_are_bounded_before_any_network_work`. OB-4 stays `planned`: `manual:` the sandbox cannot run the GUI — the dialog's masked password field reaches `SshClient::start` over the channel API (`app.rs` `ssh_ui` / `ssh_connect`) and the owner verifies on the Mac.

## Triaged steps

> Pasted verbatim from `runner unit-route --triage 01-ssh-auth-non-interactive` (2026-12-22). This block is the machine's authoritative step list; the lane never re-derives, reorders or invents steps.

```text
TRIAGE — 01-ssh-auth-non-interactive (feature)
Steps: implement, evidence
Tiers: implement: cheap, evidence: strong
Skipped: research: trivial scope, design: trivial scope, plan: trivial scope, tests: trivial scope, review: trivial scope, docs: trivial scope, release: small scope
Profile: 1 applied, 2 refused (ceremony-profile@1 — AGENTS.md ## Project charter)
Budget: strong
```

The router's relay line (verbatim, the seam this unit is paused on):

```text
relay: bootstrap-needed — no packet at .agentic-workflow/relays/01-ssh-auth-non-interactive
relay-seam: ask (relay.seam; absent = relays) — the question stays open
relay-next: create .agentic-workflow/relays/01-ssh-auth-non-interactive/ (charter → docs/features/01-ssh-auth-non-interactive/SPEC.md) · ASK the owner: relay legs, or inline `/execute-phase 01-ssh-auth-non-interactive P1` · STOP for the answer · on "relay" set `State: Active` in .agentic-workflow/relays/01-ssh-auth-non-interactive/status.md then agentic_workflow_dispatch_relay(packet: ".agentic-workflow/relays/01-ssh-auth-non-interactive", leg: "1") as the final action · legs: 2 = 1 phases + 1 coherence review · final duty (coherence-review leg): push the branch, open the PR with `Closes #<issue>` and the unit doc as verification record, post the `/review-change` receipt at the PR head, record `Review: receipt current at <40-hex>[ · pr <url>]`, and run `runner relay check 01-ssh-auth-non-interactive` to PASS before writing `State: Complete`
```

## Evidence

| id | what was run | exit | observed | verified-by |
|---|---|---|---|---|
| E1 | `cargo test --workspace` (baseline, main @ e5063d1) | 0 | 27 gterm-core + 2 gterm-pty (+1 @ignored live smoke) + 5 gterm-ssh passed | lane bootstrap |
| E2 | `cargo test -p gterm-ssh` with `crates/gterm-ssh/tests/auth_policy.rs` written before the implementation | 1 | `error[E0432]: unresolved import gterm_ssh::auth` — the pinned tests were red before the code existed | leg 1 |
| E3 | `bash scripts/local-gate.mjs --json /tmp/gterm-gate-p1.json` (head 22588cd) | 0 | gate: PASSED (3 steps) — fmt, clippy `-D warnings`, test: 27 gterm-core + 2 gterm-pty (+1 @ignored) + 5 gterm-ssh unit + 5 `auth_policy` | leg 1 |
| E4 | `agentic_workflow_diff_guard(base 4b167fb, unit 01)` | 0 | 371 lines / 5 files, additions 361, deletions 10, budget 400/8, `breach: false` | leg 1 |
| E5 | manual: password host first try from the connect dialog (OB-4, S4) | not run | sandbox cannot run the GUI — the owner verifies on the Mac | owner pending |

## Log

- **L1** — 2026-12-22, the request, verbatim:
  ```
  unit-lane --from-issue #2 use relay legs if needed
  ```
- **E1** — 2026-12-22, `cargo test --workspace` (baseline, main @ e5063d1) · exit 0 · 27 gterm-core + 2 gterm-pty (+1 @ignored live smoke) + 5 gterm-ssh passed.
- **P1** — 2026-12-22 05:55, worktree `.worktrees/01-ssh-auth-non-interactive` (branch `feat/01-ssh-auth-non-interactive`), pre-spec, unit doc, decisions ledger drafted; triage + relay packet recorded · next: owner relay decision, then P1 hand-off.
- **D1** — 2026-12-22, owner decision (ask_user 84555957): relay legs chosen for execution — leg 1 = implement P1, leg 2 = coherence review + final duties; recorded in `decisions.md` (D3) and the packet's `status.md` (`State: Active`).
- **P1** — 2026-12-23, leg 1 implemented S1–S4: new `crates/gterm-ssh/src/auth.rs` (the decision domain — `MAX_AUTH_ATTEMPTS = 3`, `AuthFailure` kinds, stable copy); `client.rs` `authenticate()` now runs agent → identity files → password → one-shot keyboard-interactive, every failure ends as visible status text naming its kind; `SshCredentials` carries the dialog password through `SshClient::start`; `app.rs` gained the masked password field. Tests first: `crates/gterm-ssh/tests/auth_policy.rs` red (E2) then green (E3). Gate receipt current at 22588cd; diff guard 371/400 (E4) · next: leg 2

## Next

Relay seam resolved (owner, 2026-12-22): **relay legs**. Leg 1 delivered P1 (commits `22588cd`, `319b173`); the final review is pending and leg 2 carries it plus the closing duties. The lane resumes through the packet's `status.md` baton.

→ Next: leg 2 — fresh-context coherence review of the relay result, then push the branch, open the PR with `Closes #2` and the unit doc as verification record, post the `/review-change` receipt at the PR head, record `Review: receipt current at <40-hex>[ · pr <url>]`, run `runner relay check 01-ssh-auth-non-interactive` to PASS, and write `State: Complete`.

## References

- Forge issue #2 — `ssh: input no interactivo = prompt de contraseña infinito` (labels: bug, ssh; milestone v0.2). The PR closes it via `Closes #2`.
- `docs/ROADMAP.md` § Features row 01 (`ssh-auth-non-interactive`, status `in-progress`, milestone v0.2 / P1).
- Charter standing requirements: `AGENTS.md` §Project charter (issues #2–#7 v0.2 objective; one-day real use; one revertible commit per step).
- Pre-spec: `docs/pre-spec/2026-12-22-ssh-auth-non-interactive.md`.
- Memory: Engram topic `unit/01-ssh-auth-non-interactive/doc`.
