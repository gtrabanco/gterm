# Roadmap

The single source of truth for feature **numbering, ordering, and dependencies**.
Every feature folder under `docs/features/<NN>-<slug>/` must have a row here,
and every row a unit folder once its status leaves `idea` (a row still `idea`
is deliberately folder-free — the thin row is the idea).

> **Forge is the planning surface for now.** Work is tracked as GitHub issues +
> milestones (`v0.1`–`v0.4`, see README §Roadmap); the `## Features` table below
> carries a row per open forge issue with feature scope the moment it is
> materialized (status `idea`), and the row's status advances as its unit is cut
> and executed under `docs/features/`. Issue #N and feature NN are **different
> number spaces** — never mix them.

## Features

| NN | Slug | Status | Depends on | Summary |
|----|------|--------|------------|---------|
| 01 | ssh-auth-non-interactive | done · [#17](https://github.com/gtrabanco/gterm/pull/17) |  | issue #2 — ssh: non-interactive input loops on the password prompt forever |
| 02 | ssh-remote-interactive-pty | done · [#20](https://github.com/gtrabanco/gterm/pull/20) | 01 | issue #3 — ssh: remote interactive session (PTY channel), not just exec |
| 03 | ssh-connection-state | done · [#21](https://github.com/gtrabanco/gterm/pull/21) |  | issue #4 — ssh: visible and honest connection state in the tab |
| 04 | input-focus-after-overlays | done · [#22](https://github.com/gtrabanco/gterm/pull/22) |  | issue #5 — input focus returns after UI actions (close menu, open tab, search) |
| 05 | block-copy-rerun | done · [#23](https://github.com/gtrabanco/gterm/pull/23) |  | issue #6 — blocks: copy and rerun reliable in every case |
| 06 | scrollback-perf | idea | | issue #7 — scrollback: performance and memory limits with massive output |
| 07 | warp-rebuild-increments | idea | | issue #8 — Warp look rebuilt in verified increments (warp-redesign branch as reference only, never merged directly) |
| 08 | sftp-v2 | idea | | issue #9 — sftp drag & drop v2: progress, cancel and retries |
| 09 | workflows-palette | idea | | issue #10 — workflows: save and re-run commands per block |
| 10 | ai-blocks-local | idea | | issue #11 — AI on blocks (phase 2): local provider, output to the block |
| 11 | core-purity-guard | idea | | issue #15 — feat(core): enforce gterm-core purity (no I/O, no tokio, no GPU) with a machine check |
| 12 | ui-no-io-guard | idea | | issue #16 — feat(app): enforce the UI-thread-never-does-I/O boundary with a machine check |

*(Rows 01–12 are the `idea` snapshot of every open forge issue with feature scope — the full plan to the terminal the owner wants, one row per issue. Milestone v0.1's stability and verification issues (#1, #12–#14) are materialized in phase P0 below; fix rows enter the `## Fixes` table only when their unit is cut. A row becomes a unit folder under `docs/features/` at `/unit-lane` cut time; features 01–04 are cut and merged, feature 05 (issue #6) is the next unit to cut.)*

## Objectives and phases (optional)

The arc is owned by the forge milestones; this block mirrors it for the lane.
**Enforcement — human review:** no machine check reads this section.

| Objective | Closure criterion | MVP |
|-----------|-------------------|-----|
| v0.2 — daily robustness | SSH auth/keyboard-interactive, remote interactive PTY, visible connection state, focus after overlays, copy/rerun edge cases, scrollback perf all pass the gate **and** one full day of real use | n/a |
| v0.3 — Warp look rebuilt in verified increments | top bar, sidebar tabs, block cards, pinned input, file viewer — each increment one day of real use (issue #8's rule) | n/a |
| v0.4 — own features | sftp v2 (progress/cancel/queue), workflows palette, AI block integration | n/a |

| Phase | Objective | Theme | Scope it owns | Status |
|-------|-----------|-------|---------------|--------|
| P0 | v0.1 — MVP usable | rollback + stability | issues #1, #12–#14 (verify on the Mac; click-freeze diagnosis chain) | open — manual gate on the Mac (#1); sandbox cannot run the GUI |
| P1 | v0.2 — UX robustez diaria | daily robustness | issues #2–#7 (features 01–06) | **next** — kicks off with feature 01 (issue #2), after the P0 gate |
| P2 | v0.3 — Diseño Warp re-build | verified increments | issue #8 (feature 07) | queued after v0.2 |
| P3 | v0.4 — Features propias | own features | issues #9–#11 (features 08–10) | queued |
| P4 | boundaries — architectural invariants | machine checks | issues #15–#16 (features 11–12) | queued (mechanism decided at implementation) |

### Work queue (the live plan — mirrored from `docs/workflow/REPOSITORY_STATE.md` § Plan)

Labels are `W#` — a separate number space from the phases `P0–P4` above (mixing
them is a defect, same rule as forge `#N` vs feature `NN`). Update the Status
here as work moves; the frozen evidence stays in `REPOSITORY_STATE.md`.

| W# | Plan step | Status | Evidence / dependency |
|----|-----------|--------|-----------------------|
| W1 | Push `main` to origin (scaffold commits) | **done** 2026-12-22 | `origin/main` = `bad8ad3`; up to date; secret scan PASS |
| W2 | v0.1 gate: owner verifies the rollback build on the Mac (issue #1); stability chain #12–#14 | open — manual on the Mac | REPOSITORY_STATE P2/I1; charter D7 (one day of real use) |
| W3 | v0.2 daily robustness — features 01–06 (issues #2–#7), sequential units | **in progress** — 01–04 done (PRs #17/#20/#21/#22, issues #2–#5 closed), 05–06 remain | charter active objective; each unit through `/unit-lane` → `execute-phase` |
| W4 | v0.3 Warp rebuild in verified increments (feature 07 / issue #8; the `warp-redesign` branch is the reference, no direct merge); then v0.4 own features (08–10 / issues #9–#11) | queued after W3 | issue #8 increment order (top bar → tabs → block cards → pinned input → file viewer); one day of real use per increment |
| W5 | Boundary machine checks — features 11–12 (issues #15/#16) | queued | REPOSITORY_STATE P5; `docs/workflow/BOUNDARY_ENFORCEMENT.md` |

## Status legend

The pipeline's single ground-truth state machine — every sensor and executor
reads this column. The adaptive lane uses the same five states, but the
transitions go through the lane conductor (`unit-lane`) instead of standalone
skills:

```
idea ──/unit-lane (triage → design step)──▶ defined
        (SPEC.md with product half + closure)
                                                     │
                        /unit-lane (plan step)      │
             (SPEC.md engineering half complete)    ▼
                                                   planned
                                                     │
                     execute-phase (catalog steps)   │
              (branch open; row → in-progress)       ▼
                                                 in-progress
                                                     │
                        PR-open step                 │
              (row → done; merge state in forge)     ▼
                                                    done
```

- `idea` — a roadmap row exists (the wishlist); no completed product design.
  **No new file** — a thin row *is* the idea. Next action: `/unit-lane <NN>`
  (tridirection, creates unit doc, runs triage → design step). Set by whoever
  adds the row.
- `defined` — `SPEC.md` exists with the **product half complete** (capability
  closure satisfied, acceptance criteria induced from user scenarios). Next
  action: `/unit-lane <NN>` (tridirection, runs plan step → `planned`).
- `planned` — full SPEC (**engineering half filled**, tasks P1…Pn, evidence
  table, progress log section). Next action: `/unit-lane <NN>` (tridirection,
  returns ordered catalog steps) → `execute-phase`. Set by the plan step.
- `in-progress` — branch open, catalog steps executing. Set by `execute-phase`.
- `done` — built and its PR open (the last step opened the PR); **merge state
  lives in the forge**, not the status — a `done` row may still be awaiting a
  human merge. Set by the PR-open step.

Each transition is owned by exactly one lane step (a write) — no status is ever
inferred, and no second step writes the same edge.

## Fixes

Active fixes live in the **Active** table below. Merged fixes are removed from
the table — history lives in git log + closed issues.

### Status legend

- `pending` — SPEC drafted, branch not yet open
- `in-progress` — branch open, work ongoing
- `done` — built, PR open, awaiting merge (merge state lives in the forge — same
  meaning as the features' `done`); the row is removed only **after** the PR
  merges

### Active

| Folder | Topic | Status | Depends on | Issue |
| ------ | ----- | ------ | ---------- | ----- |
| | | | | |

### Fix conventions

- Folder: `docs/fix/<issue-number>-<topic>/`
- Branch: `fix/<issue-number>-<topic>`
- Every fix has a tracked issue in the project's forge; the PR closes it via
  `Closes #<n>` (or the forge's equivalent auto-close convention).
- The row is removed from this table only **after** the PR merges — do not
  maintain history here.
- See `docs/fix/_TEMPLATE/SPEC.md` for the spec format.

## Conventions

- Numbers are assigned in order and never reused.
- A feature that depends on another cannot start until its dependency is **merged**
  (not merely `done` — a `done` dep with an open PR isn't on `main` yet).
- A unit is **executable only when `planned`** (or above). The lane's
  `execute-phase` dependency gate STOPs and redirects a sub-`planned` unit:
  `idea` → `/unit-lane <NN>` (tridirection, design step), `defined` →
  `/unit-lane <NN>` (tridirection, plan step).
- Keep this table consistent with the feature folders (the `audit-docs` skill
  checks for drift).
