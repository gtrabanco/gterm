# Verification criteria catalogue

The project's own answer to **what "done" means beyond the workflow's generic
baseline**. Triage and execution consume this catalogue; they never invent a
criterion silently — a criterion absent from the catalogue is added with a
recorded decision, or recorded as a dated assumption, or the unit asks.

## Provenance (mandatory per criterion)

| Provenance | Meaning | Who may change it |
|---|---|---|
| `workflow-generic` | The workflow's own baseline (unit doc evidence, the declared gate, review-change's findings) — inherited, not re-declared | Only the workflow's own release |
| `project-declared` | A decision this project's owner made (framework gate commands, docs coverage thresholds, required captures) | The owner, via a recorded decision |
| `stamped assumption (dated)` | A default an agent proposed and the owner accepted-or-left in a hurry — re-confirmed by the first unit that needs it, then promoted or discarded | Any unit, by surfacing the assumption |

## Criteria

| Criterion | Applies to (surface type) | Provenance | Source / authority | Notes |
|---|---|---|---|---|
| Verification gate green before every commit: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` | code | project-declared | owner confirmation, 2026-12-11 (matches `.github/workflows/ci.yml`) | the declared gate; CI runs the same on every push/PR to main |
| UI change verified by one full day of real use on the Mac | UI | project-declared | owner rule (issue #8), 2026-12-11 | sandbox cannot run the GUI; owner captures/screenshots are the evidence |
| Pure-logic behavior pinned by a unit test before implementation (tests first, never modified to pass) | gterm-core logic | project-declared | `AGENTS.md` §Way of working | tests are pinned to expected behavior |
| Block semantics proven against the OSC 133 tracker tests | block parser changes | workflow-generic | `crates/gterm-core/src/blocks/tests.rs` | heuristics never override OSC 133 (AI-invariant #3) |
| No prompt regression: the zsh integration never touches PS1/PS2/RPS1 | shell integration | project-declared | `crates/gterm-pty/tests/prompt_untouched.rs` (pinned test) | v0.1 rollback lesson |
| Screenshot of the changed UI attached to the unit's evidence | UI | stamped assumption (2026-12-11) | bootstrap interview | evidence driver is manual (owner's Mac); re-confirm at the first UI unit |

## Review passes per surface type

| Surface type | Review passes that apply | Project-specific additions |
|---|---|---|
| code (Rust crates) | the generic pack (code, security, verify, debt, perf) | clippy `-D warnings` is already the gate; perf only when a hot path (PTY read, render loop) changes |
| UI (egui views, block chrome) | the generic pack + design + a11y | the one-day-real-use criterion above; a11y scoped to contrast/keyboard, no screen-reader surface declared |
| docs | the generic pack + brand-lite | English-only docs; audit-docs re-checks the map |
| shell integration (`crates/gterm-pty/shell/`) | the generic pack + verify | the `prompt_untouched.rs` pinned test must stay green |

## Non-technical owners

Not applicable — the owner is the developer and confirmed the criteria above
at bootstrap (2026-12-11). No help-mode rows remain open.
