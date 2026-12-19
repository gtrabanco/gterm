# Capability inventory

The maintained list of this project's **cross-cutting subsystems** and **roles**
— the substrate the lane's `design` catalog step's *Integration closure* walks
so no feature ships without deciding how it touches the subsystems listed here.

> **Seeded by `init-workspace` from discovery + interview** (2026-12-11);
> **extended by `execute-phase`** whenever a phase introduces a new subsystem,
> role, or permission (additive, in the same commit as the code);
> freshness-checked by `product-audit`; read by the `design` catalog step for
> every feature's Integration closure. Keep every row honest — a subsystem
> marked `no` is as load-bearing as one marked `yes`.

## Roles

The project is single-user (the owner's Mac, no accounts, no multi-tenant
surface): a roles matrix has nothing to grant. Every candidate role was
deleted by the delete-move (evidence: no login/entry point exists to gate).

| Role | Description | Granted where |
|---|---|---|
| *(none — single-user desktop app; no auth, no role registry exists)* | | |

## Cross-cutting subsystems

`Exists` is `yes | partial | no` with the cited path; `unresolved — <question>`
is an open question, never a guessed answer. Deleted candidates with their
type evidence: **ACL / permissions** (no policy file or guard could exist —
no auth surface, no multi-user boundary in a single-user desktop app),
**Billing / payments** (nothing billable; no provider, plan or webhook can
exist), **Authentication** (no entry point to protect — the app is the user's
own terminal; probes: no login/session/credential-store path in
`crates/gterm/src`, no auth crate in `Cargo.toml`).

| Subsystem | Exists | Surfaces / entry points | Evidence |
|---|---|---|---|
| Navigation (menus, dashboard) | yes | block context menu (copy/rerun popup), command input | `crates/gterm/src/app.rs` (menu popup + input handling) |
| Notifications (email, push, in-app) | no | none yet — **planned (owner decision 2026-12-11, v0.4)**: desktop notification when a long command or sftp upload finishes | surface inspected: no `notify`/notification crate in `Cargo.toml`, no notify path in `crates/gterm/src` |
| Search | no | none yet — **planned (owner decision 2026-12-11)**: in-buffer/scrollback text search (⌘F-style) | surface inspected: no search UI or find-in-buffer entry in `crates/gterm/src` |
| Audit log / activity trail | no | none yet — **planned (owner decision 2026-12-11)**: persistent command/block history for rerun/reopen and the v0.4 AI-block context | surface inspected: no history store under `~/.config/gterm`, no log store in `crates/gterm-core` |
| Settings / preferences | yes | `~/.config/gterm/config.toml` (font, size, theme, scrollback, shell, block headers) | `crates/gterm-core/src/config.rs` (`pub struct Config`, TOML loader with total defaults); README §Build & run |
| Background jobs / scheduling | yes | sftp upload as a background tokio task with progress events; PTY reader thread | `crates/gterm-ssh/src/client.rs` (sftp upload task), `crates/gterm-pty/src/lib.rs` (reader thread) |
| File / media storage | yes | sftp drag & drop upload to remote paths | `crates/gterm-ssh/src/client.rs` (sftp upload), `crates/gterm/src/app.rs` (drag & drop handling) |
| i18n / localization | no | none yet — **planned (owner decision 2026-12-11): exactly two locales, Spanish and English**; UI strings centralized when built | surface inspected: no locale files, no string table in `crates/gterm/src` |
| Feature flags | no | behavior is config-driven (`~/.config/gterm/config.toml`); no flag store exists and none is needed | surface inspected: no flag read at any decision point in `crates/gterm/src` |
| Public API / integrations | no | the crates are internal workspace members; nothing is published to crates.io | surface inspected: `crates/*/Cargo.toml` carry `license`/`repository` but no `publish = true` intent; README declares a personal app |
