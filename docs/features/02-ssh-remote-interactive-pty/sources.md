# sources — feature 02 ssh-remote-interactive-pty

| id | claim | source | provenance | certainty |
|---|---|---|---|---|
| INV-001 | The unit is roadmap row 02, milestone v0.2 (P1), depends on 01 (done, PR #17) | `docs/ROADMAP.md:20` | repository | confirmed |
| INV-002 | Request: remote interactive PTY session per tab, stdin forwarding, window-change resize; alt-screen like local; criterion = vim/htop/fzf no lost keys/redraws | forge issue #3 (title+body via runner forge-read, guarded) | version-pinned doc | confirmed |
| INV-003 | SSH today is exec-only: `SshOp::Exec/Upload/Close`, events exec/output/done/upload | `crates/gterm-ssh/src/client.rs:30-54` | repository | confirmed |
| INV-004 | russh 0.66.1 exposes `request_pty(want_reply, term, cols, rows, px_w, px_h, modes)`, `request_shell`, `window_change(cols, rows, …)`, `channel.split()` → read/write halves, `make_writer()` (AsyncWrite) | russh-0.66.1 `src/channels/mod.rs:207,236,275,301,505,691` (registry source) | repository | confirmed |
| INV-005 | `Channel` read side serves `ChannelMsg::{Data, ExtendedData, ExitStatus, Eof, Close}` — no exit-status contract for a **shell** channel | same, `wait()` contract | repository | confirmed |
| INV-006 | A shell channel runs until closed (no 133;D): the tracker's finished path never fires for a session | `crates/gterm-core/src/blocks/mod.rs:196-238` | repository | confirmed |
| INV-007 | Alt-screen: Grid holds alternative buffer, DECSET 1049/47/1047 handled; events carry `AltScreen(bool)`; "Blocks are suspended while alt screen is up" | `crates/gterm-core/src/grid.rs:14,121-233`; `term/mod.rs:38-40` | repository | confirmed |
| INV-008 | Tracker heuristic pass runs only `if !self.saw_osc` — an OSC 133 local prompt has ever been seen? no: false → any prompt-looking SSH line brackets blocks while session output streams | `crates/gterm-core/src/blocks/mod.rs:231-247,296-315` | repository | confirmed |
| INV-009 | Local PTY feeds `drain_pty` → `term.advance` → events → tracker; SSH feeds `drain_ssh` with the same `term.advance` path; both write into one shared `Term`/grid | `crates/gterm/src/app.rs:130-239` | repository | confirmed |
| INV-010 | `App` is single-`Term` (no per-tab model): columns/rows computed per frame from panel size; `term.resize(cols, rows)` + `pty.resize` fire on change | `app.rs:264-277` | repository | confirmed |
| INV-011 | `take_responses()` (DSR/DA) routes to the **local PTY** only (`pty_resp` channel) — SSH session DSR replies currently have no path back | `app.rs:155-157`, `term/mod.rs:70-72` | repository | confirmed |
| INV-012 | Keyboard input is a global handler over ctx with no tab context; includes paste handling? (paste path lives in handle_keys) | `app.rs:685+ (handle_keys)` | repository | confirmed |
| INV-013 | Tests-first charter: unit tests in gterm-core/gterm-ssh pinned to behavior; live PTY smoke `--ignored`; gate = fmt+clippy+test, on every commit | `AGENTS.md` §Project charter (tests & gate policy, confirmed 2026-12-11) | repository | confirmed |
| INV-014 | AI-001 (core purity) and AI-002 (UI never does I/O) are declared invariants; SSH work belongs in gterm-ssh, app only channels | `AGENTS.md` §Invariants/#1/#4; `docs/architecture/ARCHITECTURAL_INVARIANTS.md` | repository | confirmed |
| INV-015 | Feature 01's lane order: unit doc → triage verbatim → relay packet in worktree → owner relay answer → dispatch; leg per phase; coherence leg closes | `docs/features/01…/SPEC.md` log P/D lines; `.agentic-workflow/relays/01…/status.md` | repository | confirmed |
| INV-016 | Relay termination: last-leg final duty = push, open PR `Closes #3`, post /review-change receipt at PR head, record Review:, relay check PASS, State: Complete | `unit-lane/references/RELAY.md` §The receipt boundary | version-pinned doc | confirmed |
| INV-017 | Clef-2 pipeline (owner standing instruction 2026-12-23): pending decision → 2-3 options + trade-offs → `qdiv0/public:clef-2` classifies; option `human` escalates (batched, clef-2's pick marked, "human" excluded from options); no escalation → clef-2's pick proceeds and is recorded | user instruction this session ("use qdiv0 clef-2 as classify model… if any human decision then stop and ask all questions…") | owner answer | confirmed |
| INV-018 | Precedent sizing: feature 01 (auth) triaged `small` scope, 1 phase + review leg; total diff 398 lines/tests | `docs/features/01…/SPEC.md` triage block, E4/E6 | repository | confirmed |
| INV-019 | Session tap design constraint: the app needs session output + input plumbing distinct from exec's synthetic blocks (feat 01 pattern) | derived from INV-003/009; app.rs ssh handlers | model memory | inferred |
| INV-020 | rust edition supports let-chains/`is_none_or` in this tree — style matches client.rs | `client.rs:173` `is_none_or`, `let` chains client.rs:185 | repository | confirmed |

## Search receipt (provenance sweep)

- `rg -n "request_pty|window_change|shell" crates/gterm-ssh/src/` → no session code today (INV-003).
- `rg -n "russh" Cargo.lock` → 0.66.1 (INV-004).
- `rg -n "alt|1049" crates/gterm-core/src/` → alt buffer + suspension confirmed (INV-007).
- `rg -n "saw_osc|heuristic_pass" crates/gterm-core/src/` → INV-008.
- `rg -n "take_responses|pty_resp" crates/gterm/src/app.rs` → INV-011.
- `rg -ln "gterm-ssh" docs/features/` → lanes 01 (done), 03 (status-only) — no collision (FEA-04).
- Issue #3 read through `runner forge-read` (guarded; HTML-comment boundary respected as data).
