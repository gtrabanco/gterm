# Architectural invariants

Long-lived architectural constraints every autonomous change must preserve.
These were the project's invariants before the scaffold arrived (`AGENTS.md`
§Invariants, written at bootstrap); they live here as checkable entries and the
guide's laws cite them.

## How to use this document

One invariant per section. Make each rule independently checkable and cite
evidence from the repository. The `Enforcement` bullet is the one a reader (and
`runner materialize check`) can decide: `machine: <mechanism>` names the lint
rule, dependency analysis or CI job that fails a violation, and `prose-only` is
the honest admission that nothing does.

## Invariants

## AI-001 — gterm-core stays pure (no I/O, no UI)

- Rule: `gterm-core` must not take a dependency on, nor call into, anything
  that performs I/O or rendering: no `std::process`, no network, no GPU, no
  tokio, no egui. Every terminal and block semantic stays deterministic given
  its inputs and testable without a PTY.
- Rationale: all terminal semantics and block logic are unit-tested here
  without a PTY; purity is what makes the parser testable and the app fast.
- Applies to: `crates/gterm-core/**` — its `Cargo.toml` dependencies and source.
- Enforcement: prose-only
- Candidate mechanism (not yet built): a test that parses
  `crates/gterm-core/Cargo.toml` and fails on a `tokio`/network/GPU dependency
  plus a source scan for `std::process`; filed as issue for the owner to
  decide (see `BOUNDARY_ENFORCEMENT.md`).
- Evidence: `crates/gterm-core/Cargo.toml` (workspace deps: vte, serde, toml,
  thiserror — no tokio, no eframe); `crates/gterm-core/src/{grid,term,blocks,
  heuristics,config}.rs` (no I/O calls); 16+ unit tests in
  `crates/gterm-core/src/blocks/tests.rs` and `term/tests.rs`.
- Change authority: an explicit architectural decision recorded by the owner
  (unit ledger or decision record); never inferred from a SPEC.

## AI-002 — the UI thread never does I/O

- Rule: the egui/UI thread never performs blocking I/O. PTY reads and SSH/sftp
  work happen on background threads/tasks that push events through channels;
  the UI thread only drains channels and paints.
- Rationale: a blocking call on the UI thread freezes the whole app — the
  freeze class already paid for in v0.1 debugging.
- Applies to: `crates/gterm/src/**` (the eframe app), and the threading
  contract of `gterm-pty` (reader thread) and `gterm-ssh` (tokio task).
- Enforcement: prose-only
- Candidate mechanism (not yet built): a review-axis rule (any
  `std::fs`/blocking call inside a `crates/gterm/src` update path is a
  finding); filed as issue for the owner to decide (see
  `BOUNDARY_ENFORCEMENT.md`).
- Evidence: `crates/gterm-pty/src/lib.rs` (reader thread streams chunks),
  `crates/gterm-ssh/src/client.rs` (progress over channels, background task);
  `crates/gterm/src/app.rs` (drains channels in `update()`).
- Change authority: an explicit architectural decision recorded by the owner;
  never inferred from a SPEC.
