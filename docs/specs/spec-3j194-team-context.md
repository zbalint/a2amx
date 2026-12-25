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

## Amendment 1 (2026-12-25, tests only): pin the team file's protection

The tester found two survivors on code this spec moves, both there before the change: nothing fails
if `start_planned_session` or `team_confine_plan` drops the team file, although the sandbox uses it
to keep that file read-only (`protect_team_file`, `src/confine/builder.rs:299`). The tester's probe
with a real confined launch wrote to the team file under the first mutant.

Scope gains `tests/team/` (new tests, and a `mod` line if a new file is needed) and, only if a
helper must be shared, `tests/common/mod.rs`. `src/` and the other diff files stay as they are.

Two named tests, both with a confined team whose team file lies inside a writable directory:

1. `team up --dry-run` prints the line `  protected: <canonical team file path>`.
2. `team up --detach` launches a real confined session whose command tries to append to the team
   file: the attempt is refused and the file is byte-for-byte unchanged. The test also shows that
   the command ran (for example, it writes a result to another file in the same directory), so a
   session that never started cannot pass it. Without `bwrap` it skips the way the other confined
   tests do.

Acceptance: both pass on the old `src/commands` (contract tests) and on the new; in a scratch copy,
(b) makes test 1 fail, and `start_planned_session` passing `None` to `resolved_confine_request`
makes test 2 fail. `cargo test --test team`, clippy and fmt pass.

## Amendment 2 (2026-12-25, tests only): pin where launch wiring is installed

The architect's mutant `create_session(ctx.team.dir, ..)` in `start_planned_session` survives
`tests/team`. For an `omp` (or `agy`) session, `wired_command` installs the extension under the a2amx
root; with the team directory it would write them into the project. The line was unpinned before,
but `TeamContext` now holds both paths side by side.

One named test in `tests/team/`: `team up --detach` of a session whose command is a fake executable
named `omp` that records its arguments. The recorded extension path lies under the a2amx root, and
the project directory gains nothing but the fake's own output. Same scope as Amendment 1.
It passes on the old `src/commands` and on the new, and fails under the mutant above.

## Review record

Models: architect Claude Sonnet 5.6; developer Gemini Helium (Medium), one model slot; tester
`opencode-go/deepseek-v4.1-flash`. No independent spec review: the consultant's app-server was
unreachable and the review request was never delivered.
BLOCKED/amend cycles: 0 (two tests-only amendments before acceptance). The `TeamContext` change and
the struct update are `engineering` in the architect's judgement; no consultant confirmed the tags.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| developer, tester pass | developer, tester | nothing tested that `team up` keeps the team file protected; with it dropped at launch a confined session wrote to the file (there before the change) | Amendment 1, two tests |
| architect review | architect | nothing tested that launch wiring is installed under the root rather than the team directory | Amendment 2, one test |
| tester pass | tester | the new containment assertion accepted `<root>/../...` | fixed by the architect (both paths resolved first); the mutant now fails |
| tester pass | tester | a tester build used a stale `CARGO_TARGET_DIR` inside another spec's scratch | noted; no tracked file touched |
| tester pass | tester | the tester printed its session token while inspecting its environment | owner told; briefs now say to check names only |

Mutants: the spec's (a) and (c) were killed by existing tests, (b) and the launch-path survivor by
Amendment 1's tests, the team-directory and parent-directory mutants by Amendment 2's test. No
survivor is left open.
Architect checks: `cargo test` 2382 passed, 0 failed, 3 ignored before Amendment 2; afterwards
`cargo test --test team` 183 passed; clippy and fmt clean. The push gate runs the whole suite again.
