# Spec 3j158: the credential-agent test helper takes one agent description

## 0. Status

LOCKED. Context `a2amx-agent-description-3j158-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `78adbfd` (pushed; `origin/develop` equals it). Scan baseline: `target/scratch/cand-3j157` (285 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/common/mod.rs`, `tests/teams/main.rs`, `tests/teams/team_visibility.rs`, `tests/teams/team_validation.rs` (its two `session(` calls), `tests/broker/reset_basics.rs`, `tests/team/plan_and_status.rs`, `tests/daemon/status_reporting.rs`. Does not touch: any `src` file; `new_agent`'s signature and its 75 calls in 30 files; `create_confined_with_team` and `create_confined_with_token` (their own rows, a later spec); every other test body.

Public test seam, unchanged: the daemon's `NewSession` control request and the credential file the session writes; the clients the helper returns. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

CodeScene flags `common::new_team_agent` (8 arguments, with a `#[allow(clippy::too_many_arguments)]` already on it) and the `session` wrapper in `tests/teams/main.rs` (6 arguments, over that helper, which then discards the session id the helper returns and finds it again by polling `List` by name). The arguments are one thing: the description of the agent to start (its name, harness, delivery mode, team, the sessions it watches and the sessions allowed to control it). Positional, three direct callers and `new_agent` pass `&[], &[]` for two of them, and 23 `session` calls repeat that tail. A named description type states what a caller means: `TeamAgent::in_team("a", scope)` for the usual case and a struct update for the exceptions.

Alternatives rejected: leaving the 8-argument helper and carrying a candidate row (the suppression is the smell the standard says to fix, and the callers are readable only with the signature open); a builder with a method per field (six one-line setters for five callers); changing `new_agent` (5 arguments, 75 calls in 30 files, every one meaningful: a candidate row for the owner, row recorded below); `create_confined_with_*` (separate helpers with their own callers).

## 2. Target shape

In `tests/common/mod.rs`:

```rust
pub struct TeamAgent<'a> {
    pub name: Option<&'a str>,
    pub harness: Harness,
    pub deliver: Deliver,
    pub team: Option<TeamScope>,
    pub watch: &'a [&'a str],
    pub control_from: &'a [&'a str],
}
impl<'a> TeamAgent<'a> {
    /// A held generic agent with no team, watches or controllers.
    pub fn named(name: &'a str) -> Self { .. }
    /// `named` with a team: the shape most tests need.
    pub fn in_team(name: &'a str, team: TeamScope) -> Self { .. }
}
pub async fn new_team_agent(admin: &mut Client, dir: &Path, agent: TeamAgent<'_>) -> (String, String, SocketAddr)
```

`new_team_agent`'s body is unchanged except that it reads the description's fields; the `#[allow(clippy::too_many_arguments)]` and its comment go. `new_agent` (whose `name` is an `Option<&str>`, so it cannot use `named`) writes the full six-field literal with `team: None`, `watch: &[]`, `control_from: &[]` and calls it (its own signature does not change). `named` has three uses (the body of `in_team`, the ungrouped `plain` sessions, `reset_basics.rs:251`); its defaults: `Harness::Generic`, `Deliver::Hold`, `team: None`, empty `watch` and `control_from`. Two constructors, not a `Default`, because `name` has no meaningful default.

In `tests/teams/main.rs`: `async fn session(admin: &mut Client, dir: &Path, agent: TeamAgent<'_>) -> (String, Client)`; it uses the session id `new_team_agent` already returns and drops the `List` polling loop by name. That is one deliberate simplification of the helper: the daemon inserts the session into its registry (`src/daemon/launch.rs:231`) before it answers `Created` (`:292`), so the id returned is already listed when the loop would have found it, and it is the same id. The module also gains `use common::TeamAgent;` (the submodules reach it through `super::*`); each direct caller file imports it by path.

Callers: 21 `session(` calls in `team_visibility.rs` and 2 in `team_validation.rs` (23) become `session(&mut admin, dir.path(), TeamAgent::in_team("a", scope("a", true, &[])))`, `TeamAgent::named("plain")` for the ungrouped one, and `TeamAgent { watch: &["same-peer"], ..TeamAgent::in_team(..) }` / `control_from: &["a"]` for the five that pass them (four `watch`, one `control_from`). The four direct `new_team_agent` callers: `reset_basics.rs:251` (`control_from: &["self-controller"]`), `plan_and_status.rs:337` (`harness`, private `config` team), `status_reporting.rs:155` (`Deliver::Auto`) and `:286` (`Harness::Agy`, `Deliver::Auto`). Every old argument value lands exactly once.

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| `new_team_agent` has 8 arguments and a `too_many_arguments` allow; callers: `reset_basics.rs:251`, `plan_and_status.rs:337`, `status_reporting.rs:155`, `:286`, `teams/main.rs:36`, plus `new_agent` in the same file | `rg new_team_agent` | probed |
| `session` in `teams/main.rs` has 6 arguments; 23 calls: `team_visibility.rs` 21, `team_validation.rs` 2 (five pass `watch` or `control_from`) | `rg`, consultant's line list | probed |
| `new_team_agent` returns the `Created` session id; the daemon registers the session before it answers `Created` | `src/wire.rs:324`, `src/daemon/launch.rs:231` and `:292` | read |
| `new_agent` has 75 calls in 30 files | `rg 'new_agent\('` | probed |
| `tests/common/mod.rs` carries `#![allow(.., dead_code)]`, so a constructor unused in one test binary is not a warning | `tests/common/mod.rs:4` | read |
| Findings: `tests/common/mod.rs` `:425` (8 arguments) and `tests/teams/main.rs:28` (6); `:415` `new_agent` (5) and `:86`, `:123` stay | `target/scratch/cand-3j157/findings.tsv` | read |
| `new_team_agent` appears in locked historical specs only (no live doc) | `rg docs` | probed |

## 4. Acceptance

- `cargo test --test teams`, `--test broker`, `--test team`, `--test daemon` pass; `cargo test --test teams -- --list` 26 before and after (every other binary's `--list` count equal before and after). The developer reports the counts.
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; the `#[allow(clippy::too_many_arguments)]` is gone and no suppression is added. `rg -n 'new_team_agent\(' tests` shows only 3-argument calls.
- Architect: whole-tree scan against `cand-3j157`: the two argument rows (`common/mod.rs:425`, `teams/main.rs:28`) gone, no row added; no test of `team_visibility.rs` crosses 70 formatted non-blank lines (conservative estimate: the positive agent test about 61, `mutual_agent_allow_controls_exit_notifications` grows from 62 to about 65 because its `watch` struct updates are longer; rustfmt keeps calls vertical when their arguments pass 60 columns, so the calls do not all shrink). The developer reports the counts of those two tests and of `invisible_exit_notifications_are_not_queued`.
- Mutation (tester, scratch snapshot, test-side): in `new_team_agent`, drop `control_from`, drop `watch`, drop `team`, swap harness or deliver; in `session`, return an id other than the one `Created` returned; in `new_agent`, pass a non-empty team, `watch` or `control_from`; swap harness and deliver as two mutants; each must be killed by a named test, or classified. A test-side mutant is a test change; the product pins are the tests that depend on those fields (reset, status, visibility, team status).

## 5. Out of scope

`new_agent` (5 arguments; a candidate row for the owner: five meaningful arguments over 70 callers), `create_confined_with_team` and `create_confined_with_token` (rows `:86`, `:123`), every other `Excess Number of Function Arguments` row, and any production code.
