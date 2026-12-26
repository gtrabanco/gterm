# Pre-spec — feature 04 input-focus-after-overlays

> family: feature · owner: unit-lane (elicitation layer) · date: 2026-12-26

```text
pre-spec@1
id: 2026-12-26-input-focus-after-overlays
request: "04"
shape: feature
elicitor: GLM (z.ai/glm-5.3-flash, qdiv0)
implementer: relay legs — leg models resolved from the catalog tier references (`runner relay tiers`), never the conductor's inheritance
same-family: (absent — two families available; §Model routing, unit-lane references/RELAY.md)
questions: none — "04" names roadmap row 04 = forge issue #5 verbatim; the actor, the observation and the scope are all in the issue body; every remaining choice is a plan-owned decision resolved by the standing clef-2 pipeline (unit decisions.md D1–D4), not a behavior gap.
```

| field | value | provenance | receipt |
|---|---|---|---|
| user-scenario | the owner alone (Gabriel): after closing any overlay (context menu, SSH dialog, find UI) the next keystroke reaches the shell; closing 'copiar output' never steals focus | request | issue #5 body, quoted verbatim as S1–S4 of the unit SPEC; its Criterio line pins the after-any-overlay keystroke rule |
| non-goals | no TextEdit inside the terminal ever gets focus (project rule, freeze-history INV-002); no new find/search UI is built — if it does not exist, it is recorded, not built; no click-to-focus (issue bounds scope); no IME host re-introduction; no block-menu action changes beyond the focus returns; no SSH session/exec semantics change | request | issue #5 scope bounds the unit: overlays' focus return + copy-not-stealing; the remaining bounds live in the unit doc's Non-goals |
| observation | machine validators on the pure key-routing decision (tests-first) + the visible half is the owner's manual check on the Mac (charter: captures discarded, evidence driver manual) — the manual script is documented per issue: menú → Escape → escribir; find → Escape → escribir | repository | `rg -n "manual: not run in sandbox" docs/features/02-ssh-remote-interactive-pty/SPEC.md`; issue #5 "Test manual documentado" |
| lane-collision | free — units 01/02/03 (the shared drain_ssh / status-bar file app.rs) are done and merged (PRs #17/#20/#21); roadmap rows 05–10 (copy/rerun, scrollback, Warp, sftp, workflows, AI) name surfaces this unit does not touch; `rg -ln "handle_keys" crates/` = crates/gterm/src/app.rs only | repository | `rg -ln "handle_keys" crates/ docs/features/` → app.rs + unit-02 docs; `docs/ROADMAP.md` rows 05–10 |
| reversibility | reversible — additive focus-return calls at overlay-close sites + a state transition test; `git revert` of the feat commits restores pre-unit behavior; no data migration | repository | `crates/gterm/src/app.rs` (overlay close sites at 755–780, 837, 1124–1131) |

## Calibration

- Bank: the published `elicitation-checklist@1` (`unit-lane/references/ELICITATION.md`) — applied verbatim, one row per applicable cell above; `--bank` in the check cites that reference file, so no copy lives here.
- `questions: none` carries its why in the pre-spec@1 block: the request ("04" → row 04 → issue #5) names actor, observation and scope; the remaining choices are plan-owned and resolved by the recorded standing pipeline (unit-01 D3, unit-02 L1 receipts).
- The after-any-overlay criterion is a key-routing requirement, not a question: `handle_keys` bails on any focused widget (`app.rs:959`), so the deterministic fix is explicit focus-return at every close site + a pure testable rule.
- Cross-family elicitation: elicitor GLM 5.3 Flash (qdiv0); the implementer family is the relay legs' resolved catalog references — execution at `cheap` tier, coherence review at `strong` (RELAY.md §Model routing). `same-family` is absent: two families are available and the lane never dispatches a leg on the dispatcher's own model.
