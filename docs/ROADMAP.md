# Roadmap

The single source of truth for feature **numbering, ordering, and dependencies**.
Every feature folder under `docs/features/<NN>-<slug>/` must have a row here, and
every row must have a folder (or be explicitly marked "scheduled").

> **Forge is the planning surface for now.** Work is tracked as GitHub issues +
> milestones (`v0.1`–`v0.4`, see README §Roadmap); the `## Features` table below
> gains a row as each issue is cut into a unit under `docs/features/`. Issue #N
> and feature NN are **different number spaces** — never mix them.

## Features

| NN | Slug | Status | Depends on | Summary |
|----|------|--------|------------|---------|

*(empty — no unit has been cut yet; the next one takes NN 01)*

## Objectives and phases (optional)

The arc is owned by the forge milestones; this block mirrors it for the lane.
**Enforcement — human review:** no machine check reads this section.

| Objective | Closure criterion | MVP |
|-----------|-------------------|-----|
| v0.2 — daily robustness | SSH auth/keyboard-interactive, remote interactive PTY, visible connection state, focus after overlays, copy/rerun edge cases, scrollback perf all pass the gate **and** one full day of real use | n/a |
| v0.3 — Warp look rebuilt in verified increments | top bar, sidebar tabs, block cards, pinned input, file viewer — each increment one day of real use (issue #8's rule) | n/a |
| v0.4 — own features | sftp v2 (progress/cancel/queue), workflows palette, AI block integration | n/a |

| Phase | Objective | Theme | Scope it owns |
|-------|-----------|-------|---------------|
| P0 | v0.1 — MVP usable | rollback + stability | issues #1, #12–#14 (verify on the Mac; click-freeze diagnosis chain) |
| P1 | v0.2 — UX robustez diaria | daily robustness | issues #2–#7 |
| P2 | v0.3 — Diseño Warp re-build | verified increments | issue #8 |
| P3 | v0.4 — Features propias | own features | issues #9–#11 |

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
