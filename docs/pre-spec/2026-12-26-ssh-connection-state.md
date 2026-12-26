# Pre-spec — feature 03 ssh-connection-state

> family: feature · owner: unit-lane (elicitation layer) · date: 2026-12-26

```text
pre-spec@1
id: 2026-12-26-ssh-connection-state
request: "03"
shape: feature
elicitor: GLM (z.ai/glm-5.3-flash, qdiv0)
implementer: relay legs — leg models resolved from the catalog tier references (`runner relay tiers`), never the conductor's inheritance
same-family: (absent — two families available; §Model routing, unit-lane references/RELAY.md)
questions: none — "03" names roadmap row 03 = forge issue #4 verbatim; the actor, the observation and the scope are all in the issue body; every remaining choice is a plan-owned decision resolved by the standing clef-2 pipeline (unit decisions.md D1–D4), not a behavior gap.
```

| field | value | provenance | receipt |
|---|---|---|---|
| user-scenario | the owner alone (Gabriel), reading the SSH tab's real state (connecting / connected / auth failed / disconnected) and the last event's reason without opening logs; failures legible in the UI in under one second | request | issue #4 body, quoted verbatim as S1–S4 of the unit SPEC; its Criterio line pins the under-one-second legibility |
| non-goals | no auto-reconnect (forbidden by the issue); no multi-tab session model; no new credential or secret surface; no sftp, workflows or AI scope; no docs site (charter kept none) | request | issue #4 scope item 2: "Reconexión manual explícita (botón/atajo), sin auto-reconnect silencioso"; the remaining bounds live in the unit doc's Non-goals |
| observation | machine validators on the pure state machine (tests-first) + gterm-ssh loopback tests (feature-01 harness); the visible-tab half is the owner's manual check on the Mac (charter: captures discarded, evidence driver manual) | repository | `rg -n "manual: not run in sandbox" docs/features/02-ssh-remote-interactive-pty/SPEC.md`; session harness at `crates/gterm-ssh/src/session_tests.rs:1` |
| lane-collision | free — units 01/02 (the shared `drain_ssh` file) are done and merged (PRs #17/#20); roadmap rows 08–10 name sftp, workflows and AI surfaces this unit does not touch | repository | `rg -ln "ssh_status drain_ssh" crates/ docs/features/` → app.rs + unit-01/02 docs only; `docs/ROADMAP.md` rows 08–10 |
| reversibility | reversible — an additive event-kind and state layer over the existing `drain_ssh` pump; `git revert` of the feat commits restores the log-window-only behavior; no data migration | repository | `crates/gterm/src/app.rs:235-346` (the pump), `crates/gterm-ssh/src/client.rs:34-52` (the event enum) |

## Calibration

- Bank: the published `elicitation-checklist@1` (`unit-lane/references/ELICITATION.md`) — applied verbatim, one row per applicable cell above; `--bank` in the check cites that reference file, so no copy lives here.
- `questions: none` carries its why in the pre-spec@1 block: the request ("03" → row 03 → issue #4) names actor, observation and scope; the remaining choices are plan-owned and resolved by the recorded standing pipeline (unit-01 D3, unit-02 L1 receipts).
- The under-one-second criterion is a state-pump requirement, not a question: `drain_ssh` runs every frame before render (INV-003, `app.rs` `logic()`), so an event is rendered in the frame it arrives.
- Cross-family elicitation: elicitor GLM 5.3 Flash (qdiv0); the implementer family is the relay legs' resolved catalog references — execution at `cheap` tier, coherence review at `strong` (RELAY.md §Model routing). `same-family` is absent: two families are available and the lane never dispatches a leg on the dispatcher's own model.
