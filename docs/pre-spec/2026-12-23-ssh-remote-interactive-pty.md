# Pre-spec — feature 02 ssh-remote-interactive-pty

> family: feature · owner: unit-lane (elicitation layer) · date: 2026-12-23

## Checklist

| id | field | asks | state | provenance | receipt |
|---|---|---|---|---|---|
| FEA-01 | user-scenario | Which actor sees the change, and how is it observed? | answered | repository | forge issue #3 (#L57, the issue body): "abrir tab SSH a un host y usar vim remoto sin perder teclas ni redibujos" — the owner, on an SSH tab |
| FEA-02 | non-goals | What is explicitly out of scope? | answered | request | issue #3 scope list bounds the unit: session+resize+alt-screen; local-tab ssh (ssh executable inside a local PTY) is explicitly "sigue investigándose" — outside; sftp/flows unchanged (feature 08) |
| FEA-03 | observation | Which command or capture shows it working? | answered | repository | issue #3 "Criterio: abrir tab SSH…"; the GUI criterion is manual (charter D7) — validators name `bash scripts/local-gate.mjs`; unit-tasks pin the pure-logic validators |
| FEA-04 (extra, source-checked) | lane-collision | Does another unit already occupy the surface? | answered | repository | `rg -ln "gterm-ssh" docs/features/` → only 01 (auth, done) and 03 (state, tab-status only, does not touch channel plumbing); `crates/` has one ssh client, one PTY session — single lane |
| ANY-01 | reversibility | Is this undone by reverting its own diff? | answered | repository | additive code in client/app + piping; `git revert` of the feat commits restores exec-only behavior; no data migration |

## Calibration

questions: none — the request names the actor (owner's SSH tab), the observation (vim/htop/fzf usable with no lost keys or redraws), and the issue body bounds the scope; the remaining choices are recorded as decisions by the clef-2 pipeline (D1–D5, unit decisions.md) and are plan-owned facts, not behavior gaps.

## Notes for design

- The issue's own question ("Salida por SSH en una tab LOCAL … sigue investigándose") is recorded as a Future row, verbatim, status open — it is an owner-noted investigation, not this unit's work.
- The relay seam question (`relay legs or inline`) was already answered by the owner **before** the lane ran: "use relay legs to serve this unit" (2026-12-23). D1 records it; the lane never re-asks.
- clef-2 (qdiv0/public:clef-2) resolves plan-owned open items D1–D5 per the owner's 2026-12-23 standing instruction: options → clef-2 → human escalation only when clef-2 selects "human", batched once.
