# Normalized Repository State

> Evidence-backed snapshot of the repository. The repository remains the source
> of truth; this ledger is a frozen, reviewable representation of observed truth.
> Only `resolve-repository-state` updates frozen facts or accepted decisions.
> Shape and freshness rule: `repository-state@1`
> (`resolve-repository-state/references/STATE_CONTRACT.md`).

## Snapshot

| Field | Value |
|---|---|
| Snapshot ID | `2026-12-20-upgrade` |
| Source revision | `a19ac64c8068b5cdd964a4b959ddccd3363f929a` |
| Status | `frozen` |
| Covers through | `2026-12-20` |
| Created at | `2026-12-20` |

> Replaces snapshot `2026-12-11-init` in full — it is superseded, not merged:
> its F6 ("on `chore/workflow-scaffold`, tree clean") no longer described the
> tree, and the 2026-12-19 substrate upgrade moved several documented surfaces
> (roadmap path, gate receipt, serena list, config). No contradiction is
> carried: the superseded snapshot's facts were correct at their covers-through
> date, and this snapshot re-verifies every fact against the tree at HEAD.

## Repository facts

| ID | Statement | Evidence | Status |
|---|---|---|---|
| F1 | The repo is a Rust workspace with four members: gterm-core, gterm-pty, gterm-ssh, gterm | `Cargo.toml:2-7` (`[workspace] members`) | frozen |
| F2 | gterm-core's dependencies are vte, serde, toml, thiserror, unicode-width — no tokio, network, GPU or UI crate | `crates/gterm-core/Cargo.toml [dependencies]` | frozen |
| F3 | No I/O or UI token (`std::process`, `std::net`, `tokio`, `egui`, `eframe`) appears in gterm-core sources | `rg "std::process\|std::net\|tokio\|egui\|eframe" crates/gterm-core/src/` → no matches (re-run 2026-12-20) | frozen |
| F4 | CI runs three gate steps on every push/PR to main: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | `.github/workflows/ci.yml:22,25,27` | frozen |
| F5 | The workspace test suite passes: 35 passed, 0 failed, 1 ignored (live PTY smoke test) | `cargo test --workspace`, re-run 2026-12-20: 4+5+27+1 passed across suites, 1 ignored | frozen |
| F6 | The repo is on branch `main` at `a19ac64c`, **ahead of `origin/main` by 5 commits**, working tree **dirty** with 14 uncommitted paths (the 2026-12-19 substrate upgrade, left uncommitted per review-first rule) | `git status -sb` → `main...origin/main [ahead 5]`; `git status --porcelain` → 14 lines; `git rev-parse HEAD` | frozen |
| F7 | The remote is `git@github.com:gtrabanco/gterm.git`; `gh` is authenticated as gtrabanco | `git remote get-url origin`; `gh auth status` (`✓ Logged in to github.com account gtrabanco`) | frozen |
| F8 | The forge carries 4 milestones (v0.1 MVP usable, v0.2 UX robustez diaria, v0.3 Diseno Warp re-build, v0.4 Features propias), 16 open issues (#1–#16), **and 0 open PRs** | `gh api repos/gtrabanco/gterm/milestones`; `gh issue list --state open` → 16; `gh pr list --state open` → empty | frozen |
| F9 | The scaffold's merge to `main` completed in `a19ac64` (merge of `chore/workflow-scaffold`) | `git show --stat a19ac64` (merge commit, author Gabriel Trabanco Llano) | frozen |
| F10 | Six git hooks are installed in `.git/hooks`: pre-commit (identity gate), pre-push (secret scan), post-merge, post-checkout, post-rewrite (index sync), plus the `git-identity-gate` helper script | `ls $(git rev-parse --git-path hooks)` (re-listed 2026-12-20) | frozen |
| F11 | `.serena/project.yml` declares the language-server list inline (`language_servers: [rust, markdown, yaml, json]`, 2026-12-19 change); the Serena index re-ran 2026-12-20: markdown=26, yaml=4, rust=20, json=2 | `rg language_servers .serena/project.yml`; `serena project index` | frozen |
| F12 | The project config declares `gitIdentity.enforce: "commit"` with the owner's approved name/email, and `docRetention.mode: "archive"`; config materialization (2026-12-19) added 6 new schema options; `.pi/pi-agentic-workflow.json5` now exists with `passes.default: {model: "auto"}` | `.pi/agentic-workflow.json5` (gitIdentity, docRetention, new options); `.pi/pi-agentic-workflow.json5` | frozen |
| F13 | The zsh shell integration never rewrites the user's prompt (PS1/PS2/RPS1) — pinned by a test | `crates/gterm-pty/tests/prompt_untouched.rs` (passes in F5's run) | frozen |
| F14 | Both declared architectural boundaries remain recorded as `prose-only` with outcome `issue`, referencing forge issues #15 and #16 (both still OPEN) | `docs/workflow/BOUNDARY_ENFORCEMENT.md` record table; `gh issue view 15/16 --json state` → OPEN | frozen |
| F15 | The forge carries the `urgent` and `fix-next` labels with the canonical colors | `gh label list` → `fix-next D93F0B`, `urgent B60205` | frozen |
| F16 | The 2026-12-19 substrate upgrade left 14 uncommitted paths: `docs/ROADMAP.md` (new canonical roadmap with §Fixes), `docs/fix/README.md` (pointer stub), `docs/workflow/{WORKFLOW_CONVENTIONS,TEST_ECONOMY,LOADING}.md`, `docs/frontend/{DESIGN,I18N}.md`, `scripts/local-gate.mjs` (the `local-gate-result@1` gate script), AGENTS.md, .gitignore, .serena/project.yml, .pi config + backup; `docs/features/ROADMAP.md` deleted (staged) | `git status --porcelain` (14 rows); new docs verified present | frozen |
| F17 | The gate script exists and the guide names it — the guide's receipt line reads `scripts/local-gate.mjs`; its real run passed (fmt 246ms, clippy ~2.2s, test 200s cold, exit 0) | `scripts/local-gate.mjs`; `AGENTS.md` §Commands gate-receipt line; run log 2026-12-19 | frozen |
| F18 | Guide byte usage is inside the ceiling after the upgrade: 31,529 / 32,768 B | `runner guide-bytes --root . --json` (2026-12-20) | frozen |

Facts are direct observations. They never contain interpretation.

## Accepted decisions

| ID | Decision | Decided | Rationale | Evidence |
|---|---|---|---|---|
| D1 | The scaffold is merged into the existing `AGENTS.md` (merge route), nothing of the original guide deleted | 2026-12-11 | Owner choice at init-workspace interview | init-workspace ask 801a4d50 (route: merge); `AGENTS.md` header note |
| D2 | Identity: desktop app, single user (owner), local binary (no deploy), MIT license, GitHub+gh forge, English artifacts | 2026-12-11 | Owner confirmation of the proposed identity layer | init-workspace ask 801a4d50 (identity: confirm); `AGENTS.md` §Project charter |
| D3 | Ceremony profile: docs-step, review-passes (code, security, verify, debt, perf) and test-policy paid; captures and publish-gate discarded | 2026-12-11 | Owner chose the recommended profile | init-workspace ask 801a4d50 (ceremony: recommended); `ceremony-profile@1` block in `AGENTS.md` |
| D4 | Verification gate: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` | 2026-12-11 | Matches existing CI; owner confirmed | init-workspace ask 801a4d50 (gate: confirm); `AGENTS.md` §Commands; `.github/workflows/ci.yml` |
| D5 | Git workflow: worktrees, kept in `.worktrees/` (gitignored), never under git's `.git/worktrees/` namespace | 2026-12-11 | Owner chose worktrees; project rule from `/home/agent/AGENTS.md` | init-workspace ask 801a4d50 (gitflow: worktrees); `AGENTS.md` §Workflow conventions |
| D6 | Active objective: v0.2 daily robustness (issues #2–#7); next objective: v0.3 Warp rebuild in verified increments (#8) | 2026-12-11 | Owner confirmed the milestone arc | init-workspace ask 801a4d50 (objectives: confirm); `AGENTS.md` §Project charter; milestones via F8 |
| D7 | Standing requirements: CI green on every push; a UI change gets one full day of real use; one revertible commit per step; diagnosis lands as an issue first, fix as a separate approved step | 2026-12-11 | Owner's working mode since the v0.1 rollback | init-workspace ask 801a4d50 (objectives: confirm); `AGENTS.md` §Project charter; issue #8 checklist |
| D8 | Both architectural boundaries (gterm-core purity, UI-no-I/O) stay `prose-only` for now and are materialized as forge issues #15 and #16 | 2026-12-11 | Owner chose "file issue" over scaffolding a rule immediately | init-workspace ask 801a4d50 (boundary-core/ui: issue); issues #15/#16; `docs/workflow/BOUNDARY_ENFORCEMENT.md` |
| D9 | Decision records live in the charter slots + `docs/architecture/ARCHITECTURE.md`; no dedicated ADR directory | 2026-12-11 | Owner choice | init-workspace ask 856daee1 (decision-records: charter); `AGENTS.md` §Project charter |
| D10 | API posture: safer-API — validate and reject misuse at the boundary, typed errors with thiserror | 2026-12-11 | Owner choice | init-workspace ask 856daee1 (api-posture: api-posture: charter); `AGENTS.md` §Project charter |
| D11 | Capability map: notifications, in-buffer search, audit log and i18n are planned but not built; i18n is exactly es/en when built | 2026-12-11 | Owner answer after clarification | init-workspace ask e6fbada7 (caps2: "Las 4, pero i18n solo español e inglés"); `docs/CAPABILITIES.md` rows |
| D12 | No repo-local skills install (the pi package serves them); no docs site | 2026-12-11 | Owner choices | init-workspace ask 801a4d50 (skills: no; docs-site: no); `AGENTS.md` §Skills, §Docs site |
| D13 | Roadmap consolidates at `docs/ROADMAP.md` (features + objectivas/phases + §Fixes table folded from the fix README); `docs/features/ROADMAP.md` removed; fix README is a pointer stub | 2026-12-19 | Owner answered yes to the issue-#319 consolidation offer in the upgrade consent round | upgrade consent round (Q1: yes); `docs/ROADMAP.md`; `docs/fix/README.md` stub; `AGENTS.md` map rows |
| D14 | Secrets declaration: no secrets stored/transmitted; SSH credentials live in ssh-agent/known_hosts; `.gitignore` carries the standard `# START: Secrets` block; no canaries | 2026-12-19 | Owner answered yes to the #937 offer | upgrade consent round (Q5: yes); `.gitignore` Secrets block; `AGENTS.md` charter §Secrets |
| D15 | Gate receipt producer: `scripts/local-gate.mjs` speaks the `local-gate-result@1` handshake and the guide's receipt line names it (replaces the 2026-12-11 `none → no receipt` state) | 2026-12-19 | Owner answered yes to the #954 offer | upgrade consent round (Q9: yes); `scripts/local-gate.mjs`; `AGENTS.md` §Commands |
| D16 | Review-pass routing: `passes.default: {model: "auto"}` in `.pi/pi-agentic-workflow.json5` — spawned review passes run at the orchestrating agent's model; no `subagents` caps key (self-detected envelope) | 2026-12-19 | Owner chose "auto" over pinning explicit models | upgrade consent round (Q8: auto); `.pi/pi-agentic-workflow.json5` |
| D17 | Permission layer (`@gotgenes/pi-permission-system`) declined for now — recorded residual; re-offer never auto-repeats | 2026-12-19 | Owner chose "not now" | upgrade consent round (Q10: not-now) |
| D18 | Substrate upgrade doc set: WORKFLOW_CONVENTIONS, TEST_ECONOMY, LOADING docs + doc-map rows; DESIGN.md + I18N.md kept as the only frontend placeholders (owner: "just categories adequate for this project"); adapter examples and the other 9 doc-domain placeholders declined | 2026-12-19 | Owner's per-question consent answers | upgrade consent round (Q2–Q4, Q11–Q12); `docs/workflow/`, `docs/frontend/`; `AGENTS.md` documentation map |
| D19 | Uncommitted-on-review rule for substrate changes: the 2026-12-19 upgrade wrote everything uncommitted, owner commits after review (the 2026-12-11 scaffold went through a branch + merge instead) | 2026-12-19 | Upgrade-mode guardrail: never commit/push unless asked | F6 (14 dirty paths); upgrade report |

## Planned work

| ID | Work | Status | Evidence |
|---|---|---|---|
| P1 | Push `main` (5 commits ahead of origin) — includes the merged scaffold; no PR is open or needed (direct push of the scaffold maintenance) — **but** requires the owner's go-ahead, and the 2026-12-19 upgrade files (F16) should land first or in the same push | awaiting owner go-ahead | F6 (ahead 5, dirty); F8 (0 open PRs); F16 |
| P2 | v0.1 gate: owner verifies the rollback build on the Mac (issue #1) — the sandbox cannot run the GUI | open | issue #1 (milestone v0.1); D7 (one day of real use) |
| P3 | v0.2 daily robustness: issues #2–#7 (ssh auth, interactive PTY, connection state, focus, copy/rerun, scrollback perf) | open | issues #2–#7 (milestone v0.2); D6 |
| P4 | v0.3 Warp rebuild in verified increments (issue #8); v0.4 own features (#9–#11) | open | issues #8–#11; milestones v0.3/v0.4 |
| P5 | Boundary machine checks: issues #15 (core purity) and #16 (UI-no-I/O) — mechanism to be decided by the owner at implementation | open | issues #15/#16; D8; F14 |
| P6 | Commit the 2026-12-19 substrate upgrade (14 dirty paths, F16) — recommended split: one commit for the substrate/docs writes, one for `scripts/local-gate.mjs`; or a single `feat(workflow)` commit if preferred | awaiting owner | F17; D13–D18 |

Planned work is not implementation evidence.

## Documentation

| ID | Statement | Document evidence | Implementation evidence |
|---|---|---|---|
| Doc1 | README claims the MVP is working (blocks, git prompt, SSH exec, sftp drag & drop) with known gaps (no tabs/splits, no keybindings) | `README.md` §Status | F5 (tests pass) + F13 (prompt test); GUI behavior itself unverified in this sandbox |
| Doc2 | The capability inventory marks navigation, settings, background jobs and file storage as `yes` with cited paths; four subsystems as planned-not-built | `docs/CAPABILITIES.md` rows | F2/F3 (core purity), cited crate paths in the rows |
| Doc3 | The feature map lists 10 user-facing flows, 8 shipped and 2 planned | `docs/workflow/FEATURE_MAP.md` | F5; capture evidence is `manual:` (owner's Mac) per the charter's Evidence driver |
| Doc4 | The roadmap lives at `docs/ROADMAP.md` with a `## Fixes` table (folded from the fix README); `docs/fix/README.md` is a pointer stub; TEST_ECONOMY declares `cargo … && cargo test --workspace` as the gate command | `docs/ROADMAP.md` §Fixes; `docs/fix/README.md`; `docs/workflow/TEST_ECONOMY.md` test-economy@1 block | F16/F17; D13 |

Documentation is not implementation evidence unless a Repository Fact cites
separate repository evidence.

## Open Questions

| ID | Question | Evidence | Owner |
|---|---|---|---|
| Q1 | Push the 5 scaffold commits to origin now, before/with the substrate upgrade commit? | P1 (ahead 5); project rule "never commit/push unless asked" | owner |
| Q2 | Which mechanism enforces issues #15/#16 when the owner implements them? | D8 (issues filed, mechanism undecided) | owner |

## Inference

| ID | Reasoning | Based on |
|---|---|---|
| I1 | The v0.1 milestone cannot be closed from this sandbox: GUI verification requires the owner's Mac | F5 (tests pass but no GUI run possible here); issue #1; D7 |
| I2 | Local toolchain (cargo 1.99.1) and CI (dtolnay/rust-toolchain@stable) are declared equal in the gate floor, so a green local gate predicts a green CI run | `AGENTS.md` §Commands gate integrity floor; F4 |
| I3 | The test count (35) is unchanged from the 2026-12-11 snapshot, consistent with the upgrade touching only docs/config substrates, never source or tests | F5 (same total both runs); F16 (dirty paths are docs/config/script-only) |

Inference must never be promoted to a Repository Fact automatically.

## Contradictions

| ID | Frozen fact | New evidence | Reported by | Resolution |
|---|---|---|---|---|

None recorded: every frozen fact was re-verified against the tree at HEAD
(`a19ac64c`) on 2026-12-20; the superseded `2026-12-11-init` snapshot's F6 drift
is resolved by this re-freeze, not carried as a contradiction.
