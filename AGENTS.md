# AGENTS.md

> **This is the project's single agent guide.** gterm's original guide (written
> at MVP bootstrap, 2026-12-09) is preserved below under Architecture,
> Invariants and Way of working; the agentic-workflow scaffold was merged into
> it on 2026-12-11 with the owner's consent (merge route — nothing of the
> original was deleted, only re-positioned).

Guidance for AI coding agents working in this repository.

**Always read the relevant documentation before changing code.**

---

## Documentation map

The single most important table: it tells an agent *which doc owns what*, so it
reads the right context before acting.

| Task | Required docs |
|---|---|
| Any code change | `docs/architecture/ARCHITECTURE.md`, `AGENTS.md` §Architecture |
| New feature / planning / sequencing | `docs/ROADMAP.md` (§ Features), `docs/features/_TEMPLATE/SPEC.md` |
| Feature design — capability & integration closure | `docs/CAPABILITIES.md` *(the capability inventory; extended whenever a feature introduces one)* |
| A fix | `docs/fix/_TEMPLATE/SPEC.md`, `docs/ROADMAP.md` (§ Fixes) |
| A small change without the full workflow — the minimal route | `docs/workflow/LOCAL_MODE.md` *(the fast path for a one-file fix or a docs repair)* |
| Project identity, deployment, license & policies | the **Project charter** section (below) — read before any design or plan |
| Acceptance criteria & review passes per surface | `docs/workflow/VERIFICATION_CRITERIA.md` *(the project's criteria catalogue; extended only with a recorded decision)* |
| User-facing flows, and what demonstrates each one | `docs/workflow/FEATURE_MAP.md` *(seeded at bootstrap, maintained by the lane's docs step)* |
| Declared boundaries and how each is enforced | `docs/workflow/BOUNDARY_ENFORCEMENT.md` *(written by `runner materialize apply`, never by hand)* |
| Cross-session memory | Engram, the workflow's memory substrate *(provisioned; the save/recall protocol is `unit-lane`'s `references/MEMORY.md`)* |
| Frozen repository knowledge | `docs/workflow/REPOSITORY_STATE.md` *(written by discovery/resolution; consumed by workflow roles)* |
| Architectural constraints | `docs/architecture/ARCHITECTURAL_INVARIANTS.md` *(AI-001 core purity, AI-002 UI-no-IO)* |
| UI / visual system | [`docs/frontend/DESIGN.md`](docs/frontend/DESIGN.md) *(the v0.3 Warp-look surface: principles, tokens, block/overlay patterns)* |
| i18n / translations / locales | [`docs/frontend/I18N.md`](docs/frontend/I18N.md) *(es/en planned — rules for the first localized surface; dictionaries in the UI crate)* |
| LSP navigation & diagnostics | Serena *(provisioned 2026-12-11: markdown, json, yaml, rust; the committed `.serena/project.yml` carries the list)* |
| Session journal / resuming work | `docs/LOGS.md` *(written by `/log-session`; the fragment carrier is installed under `.agentic-workflow/journal/`)* |
| Forge issue/PR conventions | `README.md` §Roadmap + forge milestones v0.1–v0.4; this guide's §Workflow conventions |
| Workflow conventions the skills read | [`docs/workflow/WORKFLOW_CONVENTIONS.md`](docs/workflow/WORKFLOW_CONVENTIONS.md) *(read before your first task; the guide is a map into it)* |
| Test economy, gate wall and runtime matrix | [`docs/workflow/TEST_ECONOMY.md`](docs/workflow/TEST_ECONOMY.md) *(the project's declared wall, fail-closed selective gate, runtime portability subset, audited concurrency, coverage baseline/clamp and type-check step)* |
| Loading ladder and host byte ceilings | [`docs/workflow/LOADING.md`](docs/workflow/LOADING.md) *(read before adding always-loaded guide bytes; the host truncates the whole AGENTS.md chain at 32,768 bytes)* |
| Where secrets are stored | the **Secrets** subsection of the **Project charter** (below) — a project fact, never a credential |

## Project charter

> **Written by `/init-workspace` — never guessed by an agent.** The charter is
> this project's own answer to *what this project is and how it wants to be
> worked on*, captured at bootstrap in two layers.

**Content rule (evidence-bound).** The charter records **decisions, policies
and commands — never derivable-from-code description**. A sentence the reader
could reconstruct by listing the directories does not belong here.

**Identity layer — filled at bootstrap, blocking.** Answered by the owner
2026-12-11 (init-workspace interview; confirmed from `LICENSE`, `Cargo.toml`,
`README.md`, the forge milestones and session memory):

- **Project kind:** `desktop` — a personal macOS terminal emulator (Rust, egui/wgpu, 100% native, no webviews)
- **Who uses it and why:** `the owner alone (Gabriel): a fast, native, block-based terminal for daily use — Warp-style blocks, fast git prompt, SSH exec + sftp drag & drop; dislikes Warp's slowness; no production audience`
- **Deployment & serving:** `not deployed — a local binary built on the user's
  Mac with cargo build --release; no server, no cloud, no telemetry`
- **License:** `MIT` (the `LICENSE` file)
- **Ceremony profile seed:** `lean-but-gated — tests policy and review passes paid; captures manual on the Mac; no publish gate (personal app, no release pipeline)`

```text
ceremony-profile@1
docs-step: paid
captures: discarded
review-passes: code, security, verify, debt, perf
publish-gate: discarded
test-policy: paid
```

**Domain layer — open-with-defaults.** Asked once at bootstrap; an unanswered
item is recorded as a **dated assumption**, never re-asked at every bootstrap,
never a silent default:

- **Tests & gate policy:** `confirmed 2026-12-11 — gate: cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace, on every commit; CI (.github/workflows/ci.yml) runs the same on every push/PR to main. Tests first for pure logic (block parser, heuristics, config, ssh target parsing, sftp path handling); tests are pinned to expected behavior and never modified to pass`
- **Dependency policy:** `assumed 2026-12-11 — exact pins via Cargo.lock; prefer the Rust standard library and crates already in the workspace; a new dependency only with a stated justification; permissive licenses only (MIT/Apache-2/BSD/ISC)`
- **Documentation policy:** `confirmed 2026-12-11 — authored markdown in this repo (no docs site); audit-docs at unit close; English for all code comments and docs; the conversation language never decides artifacts`
- **Required tooling:** `cargo ≥1.99, git, gh (authenticated), rg, bun; sandbox builds take minutes (cargo test --workspace green before every commit)`
- **Data / PII:** `none — no user data is stored, collected or transmitted; SSH credentials live in the user's own ssh-agent/known_hosts, never in the repo; no secrets in code`
- **Config posture:** `minimal — the project's own config (`~/.config/gterm/config.toml`) relies on documented defaults (total defaults, clamped values); the workflow config (.pi/agentic-workflow.json5) is explicit (config default materialized every key)`
- **i18n:** `es/en planned (owner decision 2026-12-11) — when built, UI strings centralized with es and en locales; docs, code comments and forge artifacts stay English-only`

**Objectives layer — filled at bootstrap, open-with-defaults.** What the
repository is *for* and how this team engineers. An unanswered slot is recorded
as a dated assumption, never a silent default; a value this project already
declares is kept as written:

- **Repo purpose:** `a fast, 100% native macOS terminal emulator with
  Warp-style blocks, SSH exec and sftp drag & drop, for the owner's daily use`
- **Users:** `the owner alone (Gabriel), single-user desktop tool; when
  priorities conflict, the owner's daily workflow wins`
- **Team shape:** `solo — one developer + the agent; PR review is self-review
  plus the deterministic gate`
- **Optimization target:** `stability — a regression in daily usability
  (freeze, silent SSH, lost output) costs more than a slower feature pace; the
  rollback decision (v0.1) set this precedence`
- **Automation appetite:** `conservative — no trigger-driven automation until
  the v0.2 robustness gate is green and stable; units land sequentially in
  worktrees`
- **Active objective:** `v0.2 daily robustness (forge milestone v0.2, issues
  #2–#7): SSH auth/keyboard-interactive, remote interactive PTY session,
  visible connection state, focus after overlays, copy/rerun edge cases,
  scrollback perf budget — each unit through the lane with the gate green and
  one full day of real use. Next objective after it: v0.3 — Warp look rebuilt
  in verified increments (milestone v0.3, issue #8, increments rule).`
- **Standing requirements:** `1) CI green on every push to main (fmt + clippy
  -D warnings + tests). 2) A UI change gets one full day of real use by the
  owner before the next lands; a breaking step is reverted per-step, never
  patched on top. 3) One revertible commit per step. 4) Diagnosis lands as a
  forge issue with evidence first; the fix is a separate approved step.`

  The charter owns this list; a unit doc and a skill cite it by **reference**
  and never copy its items.

**Engineering posture — filled at bootstrap, open-with-defaults.** Two slots
the owner answered directly, the rest dated assumptions:

- **Testing strategy:** `unit plus integration in gterm-core (tests first,
  pinned, never modified to pass); live PTY smoke test (--ignored) for I/O
  paths; behavior over implementation detail`
- **Architectural boundaries:** `gterm-core purity (no I/O, no tokio, no GPU) → prose-only` · `UI never does I/O (PTY/SSH behind gterm-pty/gterm-ssh) → prose-only`

  Both boundaries are honest `prose-only` answers at bootstrap (no mechanism
  fails a violation today); each is being materialized as a filed issue this
  run — see `docs/workflow/BOUNDARY_ENFORCEMENT.md` for the record.
- **Production verification:** `assumed 2026-12-11 — the local gate is the
  verification receipt until there is a release pipeline; no service signals
  (a desktop app, no running service)`
- **Evidence driver:** `manual — captures are produced by the owner on the
  Mac; the sandbox cannot run the GUI, so an `artifact: screenshot` criterion
  fails closed with `manual:` until the owner attaches the capture`
- **Decision records:** `confirmed 2026-12-11 — decisions live in the charter
  (this section) as dated assumptions plus the owner docs the charter
  registers (docs/architecture/ARCHITECTURE.md,
  ARCHITECTURAL_INVARIANTS.md); a cross-unit decision is promoted per
  ARCHITECTURE.md § Promoting a decision; no dedicated ADR directory`
- **API posture:** `safer-API — validate and reject misuse at the boundary;
  errors typed with thiserror at the crate boundary (config values clamped
  not rejected, known_hosts MITM rejection, typed SSH errors)`
- **Secrets (asked 2026-12-19, issue #937):** `none — no secrets are stored,
  collected or transmitted by gterm; SSH credentials live in the user's own
  ssh-agent/known_hosts and are read from the environment, never from the
  repo`. The `.gitignore` carries the standard `# START: Secrets` declaration
  block (.env shapes and key material stay out of the tree by construction; a
  declared path found Tracked is the fail-closed `secret-declared-path-tracked`
  finding). No canaries are declared (`secretsScan.canaries` stays `[]`).

**Verification-criteria catalogue.** What "done" means *at this project*,
beyond the workflow's generic baseline — lives in
[`docs/workflow/VERIFICATION_CRITERIA.md`](docs/workflow/VERIFICATION_CRITERIA.md)
with its provenance per criterion. Triage and execution consume the catalogue
and never invent acceptance criteria silently.

## Docs site *(optional)*

None — no developer docs website for a personal desktop app. The block stays
commented out; `runner docs-generate` renders markdown and **reports the
degradation**.

---

## Workflow conventions (the skills read this)

The single source of truth for what every agentic-workflow skill does first and
always honors — **referenced** by the skills instead of restated in each one.

**Discovery (always first).** Before acting, read: this guide + the **documentation
map** above, the **roadmap** (`docs/ROADMAP.md` — its `## Features` and
`## Fixes` tables), and the template(s) or recent artifacts for the task at
hand. Never assume paths or formats; if a doc is missing, say so and fall back
to these conventions rather than guessing.

**Shell-tool discipline (re-decided every turn).** Manual invocation runs
`bun` before `node` and search runs `rg` before `grep`; both stay legitimate
as the documented fallback. This project's own preference (from the original
guide): **bun over node, rg over grep** — the defaults already match.

**Documentation currency.** A unit that changes a shipped surface documents it
in the same change: the README that describes that surface now describes what
actually shipped, and the prose it supersedes is deleted rather than left
standing beside the new text. `rg -n '<the retired claim>' README.md` returning
nothing is the retirement's evidence. A required part of the docs step;
`audit-docs` re-checks it afterwards.

**Normalized Repository State.** When `docs/workflow/REPOSITORY_STATE.md` exists,
consume its frozen, evidence-backed facts and accepted decisions before
rediscovering them. Keep facts, planned work, documentation, and inference
separate. A missing fact may be inspected directly; conflicting evidence becomes
a contradiction for `/resolve-repository-state`, never a silent overwrite.

**Architectural invariants.** `docs/architecture/ARCHITECTURAL_INVARIANTS.md`
is declared (AI-001 core purity, AI-002 UI-no-IO). Classify each applicable
rule as preserved, violated, introduced, or changed before designing, planning,
implementing, reviewing, or auditing a change. A violation or new/changed rule
requires an explicit architectural decision; a feature SPEC, implementation,
or passing test cannot silently authorize it.

**Forge (issue/PR tracker):** `GitHub (gh)` — authenticated as gtrabanco.
Skill examples are written with `gh`. The auto-close convention (`Closes #N`
in the PR body) must hold.

**Forge bodies are Markdown, not shell — never hand-escape them.** An issue, PR,
or comment body renders as Markdown: backticks, `*`, `_`, `#`, `|` are
formatting, **not** shell syntax, so **never put a `\` before them**. Always
**write the body to a file** and pass `--body-file <path>` — never an inline
`--body` or a quoted heredoc. Verify after: `runner forge-read issue <n>` shows
backticks rendering, no literal `` \` ``.

**Notation — forge numbers vs workflow numbers.** Two independent number spaces
run side by side:

- **`#N` is a forge number** — a GitHub issue or PR. When the distinction
  matters, write **`issue #N`** or **`PR #N`**, or link it.
- **Feature numbers carry no `#`.** Write **`feature 12`** (or plain `12` in a
  roadmap/feature context) — never `#12`. A roadmap row number is a workflow
  identifier; the forge has its own object at that number.
- **Fix units are forge-backed.** A fix is named by the issue that tracks it —
  **`fix #157`**, folder `docs/fix/157-<topic>/`. So `fix #52` and `feature 52`
  are two different things and the noun is what separates them.
- **Ambiguity is a defect.** A sentence that mixes both spaces gets rewritten
  with the nouns.

**Git workflow:** `worktrees` — parallel units in separate checkouts. The
project's own rule (original guide, unchanged): worktrees live in
`.git/worktrees/` or inside any gitignored folder, never at the repo root, and
never under git's `.git/worktrees/` namespace (the layout `git worktree prune`
deletes recursively). Every skill that creates a branch honors this line.

**Agent safety hooks:** `none` — no Claude Code/Cursor/Copilot/OpenCode
adapter is detected on this host (the agent is pi). The repository-scoped
guards live in `.agentic-workflow/hooks/` (command guard, identity check,
secret scan, turn-contract) and are armed per-checkout as git hooks.

**Workflow rules (always honored).**
- **Branch & PR:** never work on the default branch directly; one PR per unit
  against `main`; never stack.
- **Gate before commit:** the verification gate is green — see [Commands](#commands).
- **Docs language:** every committed artifact (issues, PRs, commits, SPECs,
  docs) in **English**, whatever language the work was requested in.
  Precedence: an explicit instruction in the prompt > this line > English.
  **The conversation language never decides** — a request made in Spanish
  still produces artifacts in English.
- **Evidence over reflex:** verify claims against the code and cite paths.
- **Track, don't inline:** deferred work becomes a tracked issue / known-issue,
  never silently implemented.
- Plus this project's [Inviolable rules](#inviolable-rules) and
  [Architecture](#architecture) invariants.

**Question protocol.** Only ask when the answer materially changes the
artifact — make routine choices silently and record them. Each question states
what, scope, criticality, and options with pros/cons, recommendation flagged.
Batch independent questions into a single turn. Choices the user delegates and
cheap-to-change defaults are recorded in the unit folder's `decisions.md`.
Installing a missing tool always requires explicit consent.

**Open-question ledger (the unit folder's `decisions.md`).** The unit's
`decisions.md` is the single append-only ledger of that conversation. It
carries exactly two typed entries, newest last:

```text
open-questions@1
id | date | type | question | blocks | search-receipt | options | route
example Q1 | 2026-10-19 | open-question | <the decision being asked> | <why nothing proceeds without it> | <where the repository was searched> | <2–3 options, each with its trade-off> | <design | unit-lane | init-workspace:<class>>
example D1 | 2026-10-19 | decision | Q1 | human-owner | <where the human's answer is recorded> | <what was chosen> | <what was discarded and why> | <unit-only | cross-unit>
```

Rules the ledger enforces: only a user decision closes an open question; a
resumed session re-reads, never re-asks; append-only; the block is readable
only where the reader looks (the marker row opens the file's first block).

**Substrate declines.** An install may leave a substrate section absent only
with a recorded decline, never by silence (see `runner substrate check`). No
class was declined at bootstrap — every class was written.

```text
substrate-declines@1
class | date | owner
```

**Adaptive lane (unit-driven workflow).** Every NEW unit (feature or fix)
produces exactly one `SPEC.md` under `docs/features/<NN>-<slug>/` in the
`spec-by-reference` shape (11 sections: Specs with S# quoting the requester
verbatim, Impact, Non-goals, Future cost, Applicable tests, Known pre-existing
issues, Tasks, Findings, Log, Next, References). Fix units keep four extra
sections (Issue, Branch, Depends on, Regression scope) on top and live under
`docs/fix/<N>-<topic>/`. The unit's path is decided by a triage pass against a
closed catalog (research, design, plan, implement, tests, evidence, review,
docs, release). The lane conductor (`/unit-lane`) orchestrates; `execute-phase`
runs each step as an atomic gate/commit. A diff-size guard (`runner diff-guard`)
expels units that exceed their budget back to triage. Evidence rows document
what was run, exit status, and verified-by. The progress log uses dated entries.
Commit format: `type(scope): description` (conventional commits). Roadmap rows
follow `idea → defined → planned → in-progress → done`.

---

## Commands

```bash
cargo run --release -p gterm   # run locally (on the Mac; sandbox builds but cannot run the GUI)
cargo build --release          # production build
cargo test --workspace         # test suite

# Verification gate (must pass before every commit):

cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

**Gate receipt.** The lane runs the gate through `runner gate-receipt run` —
the producer is this project's gate script, which speaks the handshake (one
`steps[]` row per command): `bash scripts/local-gate.mjs`. It writes a
`local-gate-result@1` document when invoked with `--json <path>` and exits
with the gate's own exit code. The rule the receipt carries, and its six
fields, are owned by `skills/pre-execution-review/references/LEDGERS.md`
§The producer.

```text
gate receipt | scripts/local-gate.mjs (writes a `local-gate-result@1` document when invoked with --json <path>)
```

**Gate integrity floor.**

```text
gate integrity floor
runtime | local cargo 1.99.1 (rustc 1.99.1) | CI dtolnay/rust-toolchain@stable | equal
dependency cascade | local Cargo.lock pinned | CI Cargo.lock committed | equal
test count guard | cargo test prints the running/total counts; a step whose count drops is a defect even when exit 0
```

**Bypassing the gate.** `--no-verify` is sanctioned only as "run the gate
yourself, then commit". The pre-commit hook runs only the identity gate (no
formatter or indexer), so a bypass skips nothing beyond the gate:

```text
hook step | in the gate? | what a bypass silently skips
git identity gate (pre-commit) | no | nothing — the gate runs it; a bypass names the skipped identity check itself
```

## Performance commands *(optional — read by `review-perf`)*

```
- bench: none
- profile: `sample <pid> -file /tmp/gterm-sample.txt` on the Mac (the owner runs it; see the freeze-diagnosis playbook in issue #12)
- complexity-lint: `cargo clippy --workspace --all-targets -- -D warnings` (the gate's clippy pass)
- noise-band: ±5%
```

## Serena setup

Provisioned 2026-12-11: `.serena/project.yml` (committed; language servers:
markdown, json, yaml, rust), MCP registered at pi user level, trust pattern
appended to the global config, health check passed (rust-analyzer initialized,
all tools working), 45 files indexed. Rebuild the cache if symbols drift:

```sh
serena project index
```

LSP evidence is optional navigation aid — document verification stays a
deterministic script's job.

## Architecture

gterm is a personal macOS terminal emulator in Rust. Single-user project, no
production target audience. Optimize for: fast startup (<100ms), low memory
(<100MB), blocks like Warp, SSH + sftp drag & drop. Everything must be 100%
native (egui/wgpu rendering, no webviews, no HTML).

```
crates/
  gterm-core/   Pure logic: grid model, vte ANSI handler, block parser,
                config (TOML), ssh target parsing. No I/O, no UI, no tokio.
                Fully unit-tested; this section's invariants live in
                docs/architecture/ARCHITECTURAL_INVARIANTS.md (AI-001, AI-002)
                and the full layer table in docs/architecture/ARCHITECTURE.md.
  gterm-pty/    portable-pty wrapper + zsh shell integration (OSC 133)
                injected via a ZDOTDIR shim. Owns the PTY reader thread.
  gterm-ssh/    russh-based SSH: connection, exec channel streaming,
                sftp upload as a background tokio task. Reports progress
                over channels; never blocks the UI thread.
  gterm/        The app (eframe/egui). Rendering, input, block UI,
                clipboard, window management. Depends on the crates above.
```

Data flow: `PTY/SSH bytes -> gterm-core Term (vte Perform) -> Grid + BlockTracker
-> app renders grid, overlays block chrome, copies from block snapshots`.

## Invariants

The six project invariants (original guide, preserved verbatim in intent; each
is now materialized with its evidence in
`docs/architecture/ARCHITECTURAL_INVARIANTS.md` — AI-001 covers #1, AI-002
covers #4):

1. **gterm-core is pure.** No std::process, no network, no GPU, no tokio.
   Deterministic given its inputs. All terminal semantics and block logic
   are testable here without a PTY.
2. **Block text is snapshotted at close time.** Scrollback is a ring buffer;
   once lines fall off, only the block's stored text remains. Blocks closed
   before their lines scroll out keep exact text.
3. **OSC 133 is the primary block source, heuristics are the fallback.**
   The shell integration (ZDOTDIR shim) emits 133;A (prompt start, optional
   `;git=branch:dirty` metadata), 133;B (command start), 133;C (output
   start), 133;D;exit. If no integration is seen, `heuristics.rs` detects
   prompt-looking lines to bracket blocks. Never let a heuristic override
   an OSC 133 block.
4. **The UI thread never does I/O.** PTY reads and SSH/sftp work happen on
   background threads/tasks that push events through channels.
5. **Copy comes from block state, not from re-reading the screen.**
   Rerun = write `command + \n` to the PTY.
6. **macOS-first, cross-platform by accident.** SF Mono default font,
   ⌘-based shortcuts, login shell = zsh. Don't add abstractions for other
   OSes unless they are free.

## Inviolable rules

The laws no session may violate. One row per law, each with its enforcement
state — the review pack reads this section to tell an enforced law from a wish.

- **Backward compatibility — none:** a superseded surface is deleted in the
  change that supersedes it; no compatibility shims. `enforced by: the review
  pack reads this row as the project's compatibility policy`
- **Dependencies:** justify every new dependency, prefer std and crates already
  in the workspace, pin via Cargo.lock. `enforced by: cargo clippy -D warnings
  in the gate + review-code's dependency axis`
- **Honesty to the user:** never hide a real limitation — disclose it in the
  output (a sandbox that cannot run the GUI says so; a diagnosis that is a
  hypothesis says so). `soft-by-design: no check can decide what a disclosure omits`
- **Secrets:** never commit a secret; read it from the environment, the
  ssh-agent or the user's own config. `enforced by: .agentic-workflow/hooks/
  secret-scan.sh as the pre-push hook (15-case suite green)`
- **Worktree namespace:** a worktree never lives under git's `.git/worktrees/`
  namespace (the layout `git worktree prune` deletes recursively, with
  uncommitted work inside); keep them in `.worktrees/` (repo root, gitignored)
  or any other gitignored folder. `enforced by: the review pack reads this row;
  ADMIN_NAMESPACE is the finding that names the illegal layout`
- **Tests are never modified to pass.** A red test is a defect or a spec
  change, never a test edit. `enforced by: the review pack + path-protection
  (tests/** is a protected class in .agentic-workflow/path-policy.json)`
- **Docs language:** every committed artifact in English, whatever language the
  work was requested in. `enforced by: audit-docs flags a translated sibling`

## Testing philosophy

Tests first for pure logic (block parser, heuristics, config, ssh target
parsing, sftp path handling). Tests are pinned to expected behavior; **never
modify a test to make code pass**. Prefer unit tests in gterm-core over heavy
mocking; the live PTY smoke test (`cargo test -p gterm-pty -- --ignored`)
covers the I/O path; behavior, not implementation detail. The required test
layer for a change is stated in its SPEC.

## Naming conventions

| Type | Convention |
|---|---|
| Source files | snake_case (Rust default) |
| Types / traits | PascalCase |
| Crates | gterm-* (workspace prefix) |
| Directories | snake_case |

## Feature workflow

Features produce one `SPEC.md` (from `docs/features/_TEMPLATE/SPEC.md`),
registered in the `## Features` table of `docs/ROADMAP.md`. The lane flow:

1. **Unit doc** — create `docs/features/<NN>-<slug>/SPEC.md` from the template
2. **Triage** — the lane conductor (`/unit-lane` / `workflow-status`) returns a
   deterministic ordered list of steps (research, design, plan, implement,
   tests, evidence, review, docs, release — some skipped by triage)
3. **Catalog steps** — each step runs as an atomic gate/commit via
   `execute-phase` (diff-size guard bites when the budget is exceeded → re-triage)
4. **Evidence** — verify each acceptance criterion: what was run, exit status/
   digest, observed output, verified-by
5. **Review** — independent review pass; findings classified (fix-now /
   replan-in-unit / decision-required / proposal / ignore)
6. **Release** — version bumps, changelog (M/L features); skipped for XS/S
7. **PR** — open with `Closes #N` (absorbed issues) and flip roadmap row to
   `done`

Phases are labelled **`P1, P2, …`** everywhere (unit SPEC Tasks, evidence rows,
commits) — never `S1`/"Steps"; `execute-phase <NN> P<k>` must stay uniform.

**One step = one session.** Never execute two catalog steps in one conversation
on a non-frontier model — a fresh session per step preserves the
cheap-execution guarantee.

**Review findings** persist to the unit doc's `## Findings` section
(`spec-by-reference` shape; OPEN rows only — a folded row leaves the table and
becomes a `## Log` line).

## Fix workflow

Every NEW fix produces one `SPEC.md` under `docs/fix/<N>-<topic>/` (from
`docs/fix/_TEMPLATE/SPEC.md`), registered in `docs/fix/README.md` (§ Active).
The flow: unit doc → triage (typically implement, evidence) → catalog steps →
evidence → review → PR with `Closes #N`. After merge: remove the row from the
`## Active` table.

## Session log

`docs/LOGS.md` is an append-only journal of working sessions. The **fragment
carrier is installed** (`.agentic-workflow/journal/`): every writer produces
one fragment file per entry, and the merge-to-main step (`runner journal
aggregate`, forge-free) is the only writer of `docs/LOGS.md`. Run `/log-session`
before `/clear` or at any natural stopping point.

**Context hygiene rule:** end of a catalog step → `/log-session` then a NEW
conversation, never compact — the unit SPEC's Evidence and Progress log
sections plus the session log already are the persistent memory.

**The two memory surfaces are a recorded split, not a duplication.**
`docs/LOGS.md` is the journal that travels with git. Engram holds the local,
unit-keyed recall (provisioned: binary 3.7.2 = server 3.7.2). Neither mirrors
the other. Engram is required substrate but never a hard dependency: a missed
save is recorded in the unit doc and work continues.

## PR & branch workflow

- **One PR per unit of work, always against `main`.** Each PR must be
  independently mergeable: it passes the verification gate and delivers
  standalone value.
- **Never work on `main` directly** — units open `feat/<NN>-<slug>` /
  `fix/<n>-<topic>` branches (worktrees per the Git workflow line).
- **Never stack PRs.** A PR's base is always the default branch.

## Commit format

```txt
feat(<area>): <summary>
fix(<area>): <summary>
chore(<area>): <summary>
```

## Skills

This project uses the agentic workflow skills through the pi package
`@gtrabanco/pi-agentic-workflow` (installed at pi level; no repo-local
install — the owner declined `npx skills add` at bootstrap). They discover
this project's docs (the map above) at runtime and drive the feature/issue
workflow.

## Optional review extras

The workflow ships its own review pack, so an external review skill is an
extra, never a dependency. No extras installed at bootstrap (2026-12-11).

```text
review-extras@1
name | source | pin | installed | axis
```

## MCP servers

| Server | Purpose |
|---|---|
| serena | LSP navigation & diagnostics (rust/markdown/json/yaml); provisioned 2026-12-11, health check passed |
| engram | Cross-session memory substrate (pi package gentle-engram, MCP-free path) |
