# Pre-spec — feature 05 block-copy-rerun

> family: feature · owner: unit-lane (elicitation layer) · date: 2026-12-26

```text
pre-spec@1
id: 2026-12-26-block-copy-rerun
request: "05"
shape: feature
elicitor: GLM (z.ai/glm-5.3-flash, qdiv0)
implementer: relay legs — leg models resolved from the catalog tier references (`runner relay tiers`), never the conductor's inheritance
same-family: (absent — two families available; §Model routing, unit-lane references/RELAY.md)
questions: none — "05" names roadmap row 05 = forge issue #6 verbatim; every scope bullet (snapshot-source copy, rerun re-injection, the five named edges, the ⋮ disabled-not-hidden rule, the criterion) is in the issue body; the remaining choices are plan-owned decisions resolved by the standing clef-2 pipeline (unit decisions.md D1–D4), not behavior gaps.
```

| field | value | provenance | receipt |
|---|---|---|---|
| user-scenario | the owner alone (Gabriel): every visible-output block's 'Copy output' yields that output (never empty), and 'Rerun' re-injects the command on the block's own channel (PTY or SSH exec) | request | issue #6 body: "El copy debe salir SIEMPRE del snapshot del bloque (invariante #2) y el rerun reinyectar `command + \\n` al PTY (o al canal SSH)"; criterion line |
| non-goals | no scrollback ring/capacity changes (feature 06 / issue #7 owns that surface); no OSC 133 integration changes; no new menu items; no SSH exec semantics change | request | issue #6 bounds: copy/rerun edges only; roadmap row 06 is the adjacent perf unit |
| observation | machine validators on the pure core decisions (tests-first in gterm-core + gterm key-path tests) + `manual:` owner checks on the Mac for the visible halves (live SSH rerun, menu disabled-look) | repository | charter: evidence driver manual, captures discarded; unit-04 SPEC precedent (AC style machine + manual halves) |
| lane-collision | free — features 01–04 done and merged (PRs #17/#20/#21/#22, issues #2–#5 closed); feature 06 (scrollback perf, issue #7) is the adjacent surface (grid eviction) and is queued after this unit; no other unit occupies `crates/gterm-core/src/blocks/` or the copy/rerun paths | repository | `docs/ROADMAP.md` §Features rows 05–06; `git worktree list` (no active unit worktrees) |
| reversibility | reversible — additive core logic + app close-path calls; `git revert` of the feat commits restores pre-unit behavior; no data migration | repository | tree read 2026-12-26 (worktree feat/05-block-copy-rerun @ 42e10d5) |

## Calibration

- Bank: the published `elicitation-checklist@1` (`unit-lane/references/ELICITATION.md`) — applied verbatim, one row per applicable cell above; `--bank` in the check cites that reference file, so no copy lives here.
- `questions: none` carries its why in the pre-spec@1 block: the request ("05" → row 05 → issue #6) names every scope bullet, the disabled-not-hidden rule and the criterion; the remaining choices are plan-owned and resolved by the recorded standing pipeline (unit-01 D3, unit-02 L1 receipts).
- The copy-must-never-be-empty criterion is a snapshot-integrity requirement (invariant #2 of the agent guide), not a question: close-time snapshots + a devenv fallback are the deterministic shape (sources INV-001..INV-004).
- Cross-family elicitation: elicitor GLM 5.3 Flash (qdiv0); the implementer family is the relay legs' resolved catalog references — execution at `cheap` tier, coherence review at `strong` (unit-lane references/RELAY.md §Model routing). `same-family` is absent: two families are available and the lane never dispatches a leg on the dispatcher's own model.
