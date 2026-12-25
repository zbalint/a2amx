# Spec 3j194: one value for the team being applied

## 0. Status

LOCKED.

Scope: `src/commands/team.rs`, `src/commands/team/dry_run.rs`,
`tests/daemon_cli/activity_notices.rs`. Nothing else: no CLI text, team file format, wire type or
public API changes. Location: main checkout, branch `develop`. Seams: the `a2amx team` commands
(`tests/team`) and the daemon request (`tests/daemon_cli`). Context:
`a2amx-codescene-triage-2026-12-22`.

## 1. Why

`run_team_up` passes the a2amx root (`home`) and `TeamOrigin { dir, file }` side by side through
planning, dry run and launch, and two structs (`SessionLaunchContext`, `AutoGrantConsent`) each
hold the same pair. They describe one thing: the team being applied, and where. CodeScene reports
`dry_run_report` for five arguments (ledger E8). Separately, a validation test spells out all
fields of `NewSession` although `common::new_session` gives the defaults (E115).

Rejected: adding `home` to `SessionLaunchContext` and passing that everywhere (it also carries the
terminal size, which validation and dry run do not have).

## 2. `src/commands/team.rs` and `team/dry_run.rs`

Replace `TeamOrigin<'a>` with

```rust
/// The team being applied: the a2amx root it goes into and where its definition came from.
#[derive(Clone, Copy)]
struct TeamContext<'a> {
    home: &'a Path,
    dir: &'a Path,
    file: Option<&'a Path>,
}
```

- `run_team_up` builds it once. `home` is still owned there for `load_team_up_inputs`,
  `Client::connect`, `plan_team_actions` and `TeamUpTail`, which do not change.
- `validate_start_actions`, `validate_team_session`, `team_confine_plan`, `dry_run_report` and
  `dry_run_start` take `team: TeamContext<'_>` instead of `home` and `origin`.
- `SessionLaunchContext` becomes `{ team, cols, rows }`; `AutoGrantConsent` becomes
  `{ team, dry_run, yes }`.
- `resolve_auto_grants` and `session_cwd` take the `TeamContext` in place of `TeamOrigin`.
- `start_planned_session` calls `session_cwd` instead of repeating its body.

Order of work, messages, errors and what a rejected `team up` leaves behind are unchanged.

## 3. `tests/daemon_cli/activity_notices.rs`

In `daemon_new_session_activity_validation_rejects_invalid_requests`, build the request as
`NewSession { rows: 5, deliver: None, watch, activity: Some(activity), ..common::new_session(Some(name), &["sleep", "1"]) }`.
Every field keeps its present value (`cols: 40` and `harness: Generic` come from the helper).
Cases, expected messages and assertions are unchanged.

## 4. Out of scope

Other functions in these files, `TeamUpTail`, the `team down` and `team reset` paths, other
`NewSession` literals, changelog, ledger.

## 5. Acceptance

- `cargo test --test team --test daemon_cli` passes (baseline at d5b8d50: team 180, daemon_cli 94;
  unchanged counts).
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `rg -n 'TeamOrigin' src` prints nothing.
- `cs check src/commands/team/dry_run.rs` no longer reports `dry_run_report` for excess arguments.
- Mutation check, scratch copy only, bounded as `AGENTS.md` says: (a) `session_cwd` ignores the
  session's `cwd`; (b) `team_confine_plan` is passed `None` for the team file; (c) `dry_run_report`
  confines against the team directory as `home`. Name the test that fails on each; report a
  survivor, do not add tests for it without asking.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| `TeamOrigin` is used only in these two files | `rg TeamOrigin src` | probed |
| both context structs are built only in `run_team_up` | `rg 'SessionLaunchContext\|AutoGrantConsent' src` | probed |
| `start_planned_session` computes the cwd with the same expression as `session_cwd` | `team.rs` | read |
| `common::new_session` differs from the test literal only in `rows`, `deliver`, `watch`, `activity` | `tests/common/mod.rs:32` | read |
| `tests/daemon_cli` already imports `common` | `main.rs:4` | read |
