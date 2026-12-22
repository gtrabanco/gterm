# decisions — feature 01 ssh-auth-non-interactive

Append-only ledger of this unit's personal conversation (owner `unit-lane` §Open-question ledger). Newest last.

```text
open-questions@1
id | date | type | question | blocks | search-receipt | options | route
D1 | 2026-12-22 | decision | Owner instruction "use relay legs if needed" + triage's relay-seam: relay legs or inline execute-phase? | nothing executes until the seam resolves | runner unit-route --triage (relay: bootstrap-needed; relay-seam: ask); relay-runner SKILL.md packet rules; .gitignore check (.agentic-workflow/relays/ not ignored by committed rules) | relay legs — fresh-context legs, one phase per leg, built-in independent coherence review; inline — same model, fewer moving parts, review pack still owed | unit-lane (asked, awaiting owner)
D2 | 2026-12-22 | decision | Retry cap N and the no-password vs wrong-password texts — owner left N unset in issue #2 | nothing — cheap-to-change defaults, recorded as assumptions per charter §Config posture (documented defaults, clamped values) | issue #2 body ("máx. N reintentos"); rg retry/limit in crates/gterm-ssh (no precedent); charter config posture | cap = 3 total auth attempts (3 failures is the industry norm forcorp structural reuse); texts direct from issue wording ('no hay contraseña configurada' / 'contraseña incorrecta') — English copy: "no password configured" / "wrong password" ("authentication failed: no password configured" / "authentication failed: wrong password (user or password incorrect?)") | unit-only (cheap defaults recorded; owner can correct any time)
```
D3 | 2026-12-22 | decision | D1 resolved — owner chose the execution route | human-owner (ask_user answer 84555957: "selected relay") | relay packet status.md (`State: Active`) + this ledger | relay legs — leg 1 = implement phase P1 (tier: cheap), leg 2 = fresh-context coherence review + final duties (push, PR `Closes #2`, /review-change receipt, `runner relay check` PASS, State: Complete) | inline execute-phase — not chosen (owner wants fresh-context legs despite same-model continuity) | unit-only
