# Normalized Repository State

> Evidence-backed snapshot of the repository. The repository remains the source
> of truth; this ledger is a frozen, reviewable representation of observed truth.
> Only `resolve-repository-state` updates frozen facts or accepted decisions.
> Shape and freshness rule: `repository-state@1`
> (`resolve-repository-state/references/STATE_CONTRACT.md`).

## Snapshot

| Field | Value |
|---|---|
| Snapshot ID | `2026-12-11-init` |
| Source revision | `99881cb32401fde638a508f7c81241265a8cf340` |
| Status | `frozen` |
| Covers through | `2026-12-11` |
| Created at | `2026-12-11` |

## Repository facts

| ID | Statement | Evidence | Status |
|---|---|---|---|
| F1 | The repo is a Rust workspace with four members: gterm-core, gterm-pty, gterm-ssh, gterm | `Cargo.toml:2-7` (`[workspace] members`) | frozen |
| F2 | gterm-core's dependencies are vte, serde, toml, thiserror, unicode-width — no tokio, network, GPU or UI crate | `crates/gterm-core/Cargo.toml` `[dependencies]` | frozen |
| F3 | No I/O or UI token (`std::process`, `std::net`, `tokio`, `egui`, `eframe`) appears in gterm-core sources | `rg -n "std::process\|std::net\|tokio\|egui\|eframe" crates/gterm-core/src/` → no matches | frozen |
| F4 | CI runs three gate steps on every push/PR to main: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | `.github/workflows/ci.yml:22,25,27` | frozen |
| F5 | The workspace test suite passes: 35 passed, 0 failed, 1 ignored (live PTY smoke test) | `cargo test --workspace` (run 2026-12-11) | frozen |
| F6 | The repo is on branch `chore/workflow-scaffold` at `99881cb`, tree clean; `main` exists as the default branch | `git branch --show-current`, `git rev-parse HEAD`, `git status --porcelain` (0 lines) | frozen |
| F7 | The remote is `git@github.com:gtrabanco/gterm.git`; `gh` is authenticated as gtrabanco | `git remote get-url origin`; `gh auth status` | frozen |
| F8 | The forge carries 4 milestones (v0.1 MVP usable, v0.2 UX robustez diaria, v0.3 Diseno Warp re-build, v0.4 Features propias) and 16 open issues (#1–#16) | `gh api repos/gtrabanco/gterm/milestones`; `gh issue list --state open` | frozen |
| F9 | The agentic-workflow scaffold is committed at `99881cb` (50 files, +6592/−92): docs substrate, hooks store, unit templates, config, serena config | `git show --stat 99881cb` | frozen |
| F10 | Six git hooks are installed in `.git/hooks`: pre-commit (identity gate), pre-push (secret scan), post-merge, post-checkout, post-rewrite (index sync) | `ls $(git rev-parse --git-path hooks)` | frozen |
| F11 | `.serena/project.yml` lists language servers rust, markdown, yaml, json; the Serena health check passed and 45 files were indexed | `.serena/project.yml`; `serena project health-check` + `serena project index` (2026-12-11) | frozen |
| F12 | The project config declares `gitIdentity.enforce: "commit"` with the owner's approved name and email, and `docRetention.mode: "archive"` | `.pi/agentic-workflow.json5` (gitIdentity, docRetention sections) | frozen |
| F13 | The zsh shell integration never rewrites the user's prompt (PS1/PS2/RPS1) — pinned by a test | `crates/gterm-pty/tests/prompt_untouched.rs` (passes in F5) | frozen |
| F14 | Both declared architectural boundaries are recorded as `prose-only` with outcome `issue`, referencing forge issues #15 and #16 | `docs/workflow/BOUNDARY_ENFORCEMENT.md` record table; `gh issue list` shows #15/#16 open | frozen |
| F15 | The forge carries the `urgent` and `fix-next` labels with the canonical colors | `gh label list` (2026-12-11) | frozen |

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
| D10 | API posture: safer-API — validate and reject misuse at the boundary, typed errors with thiserror | 2026-12-11 | Owner choice | init-workspace ask 856daee1 (api-posture: safer); `AGENTS.md` §Project charter |
| D11 | Capability map: notifications, in-buffer search, audit log and i18n are planned but not built; i18n is exactly es/en when built | 2026-12-11 | Owner answer after clarification | init-workspace ask e6fbada7 (caps2: "Las 4, pero i18n solo español e inglés"); `docs/CAPABILITIES.md` rows |
| D12 | No repo-local skills install (the pi package serves them); no docs site | 2026-12-11 | Owner choices | init-workspace ask 801a4d50 (skills: no; docs-site: no); `AGENTS.md` §Skills, §Docs site |

## Planned work

| ID | Work | Status | Evidence |
|---|---|---|---|
| P1 | Open the PR for `chore/workflow-scaffold` → `main` (scaffold branch, not yet pushed) | pending owner go-ahead | F6 (branch local, clean); no PR open for the branch |
| P2 | v0.1 gate: owner verifies the rollback build on the Mac (issue #1) — the sandbox cannot run the GUI | open | issue #1 (milestone v0.1); D7 (one day of real use) |
| P3 | v0.2 daily robustness: issues #2–#7 (ssh auth, interactive PTY, connection state, focus, copy/rerun, scrollback perf) | open | issues #2–#7 (milestone v0.2); D6 |
| P4 | v0.3 Warp rebuild in verified increments (issue #8); v0.4 own features (#9–#11) | open | issues #8–#11; milestones v0.3/v0.4 |
| P5 | Boundary machine checks: issues #15 (core purity) and #16 (UI-no-I/O) — mechanism to be decided by the owner at implementation | open | issues #15/#16; D8; F14 |

Planned work is not implementation evidence.

## Documentation

| ID | Statement | Document evidence | Implementation evidence |
|---|---|---|---|
| Doc1 | README claims the MVP is working (blocks, git prompt, SSH exec, sftp drag & drop) with known gaps (no tabs/splits, no keybindings) | `README.md` §Status | F5 (tests pass) + F13 (prompt test); GUI behavior itself unverified in this sandbox |
| Doc2 | The capability inventory marks navigation, settings, background jobs and file storage as `yes` with cited paths; four subsystems as planned-not-built | `docs/CAPABILITIES.md` rows | F2/F3 (core purity), cited crate paths in the rows |
| Doc3 | The feature map lists 10 user-facing flows, 8 shipped and 2 planned | `docs/workflow/FEATURE_MAP.md` | F5; capture evidence is `manual:` (owner's Mac) per the charter's Evidence driver |

Documentation is not implementation evidence unless a Repository Fact cites
separate repository evidence.

## Open Questions

| ID | Question | Evidence | Owner |
|---|---|---|---|
| Q1 | Should `chore/workflow-scaffold` be pushed and PR'd to `main` now? | F6 (branch local); the project rule "never commit/push unless asked" | owner |
| Q2 | Which mechanism enforces issues #15/#16 when the owner implements them? | D8 (issues filed, mechanism undecided) | owner |

## Inference

| ID | Reasoning | Based on |
|---|---|---|
| I1 | The v0.1 milestone cannot be closed from this sandbox: GUI verification requires the owner's Mac | F5 (tests pass but no GUI run possible here); issue #1; D7 |
| I2 | Local toolchain (cargo 1.99.1) and CI (dtolnay/rust-toolchain@stable) are declared equal in the gate floor, so a green local gate predicts a green CI run | `AGENTS.md` §Commands gate integrity floor; F4 |

Inference must never be promoted to a Repository Fact automatically.

## Contradictions

| ID | Frozen fact | New evidence | Reported by | Resolution |
|---|---|---|---|---|

Only `resolve-repository-state` resolves a contradiction and publishes the next
frozen snapshot. None recorded: the previous ledger was the empty template
shipped by the scaffold (commit `99881cb`), so no frozen fact or accepted
decision existed to contradict.
