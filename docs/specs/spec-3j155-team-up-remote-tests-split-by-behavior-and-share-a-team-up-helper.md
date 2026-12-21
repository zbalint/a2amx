# Spec 3j155: the team-up remote tests split by behavior and share two named helpers

## 0. Status

LOCKED. Context `a2amx-team-up-remote-3j155-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `d27f3e3` (pushed). Scan baseline: `target/scratch/cand-3j154` (294 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/teams/team_up_remote.rs` only. Does not touch: `tests/teams/main.rs` (the `session` helper's six arguments, `main.rs:28`, belong to the `tests/common` argument-count group), `team_validation.rs`, `team_visibility.rs`, `tests/common`, any `src` file.

Public test seams, unchanged: the `a2amx team up` command run as a child process (`Dirs::run`) and through a PTY (`PtyHarness`), the daemon's control requests over a gateway token. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

Four CodeScene rows in `tests/teams/team_up_remote.rs` (`cand-3j154/findings.tsv`):
- `:69` Large Method, 106 lines: `team_up_validates_remote_before_start_and_carries_it_to_the_session` holds two behaviors on two daemons: (1) an unconfined remote session is refused by `team up` before any session starts (`:70-99`); (2) with a confined team the command prints the lease line and a code, the gateway redeems the code, and a remote message is accepted for the `both` session and refused for the `send` session (`:101-174`).
- `:178` Large Method, 79 lines: `team_up_remote_lease_output_uses_derived_team_and_not_dry_run` holds three independent runs against one daemon: a team without remote sessions prints no remote notice (`:187-204`), a dry run prints no lease code (`:206-226`), and a remote session without a team name prints exactly one 12-hex-digit code (`:228-257`).
- `:262` and `:300` Code Duplication (one pair, two rows): `team_up_remote_waits_before_attaching` and `team_up_remote_without_team_name_still_waits_before_attaching` are the same 25-line procedure; the only difference is the `team = "team-a"` line in the team file (`:271` against none).

Target shape (one file):
- Split `:69` into `team_up_refuses_remote_sessions_without_confinement_before_starting_any` (phase 1, plain `common::start_daemon`, no bwrap needed, as now) and `team_up_prints_a_lease_code_that_enables_remote_messages_for_confined_sessions` (phase 2). Phase 2 starts with `common::start_confined_daemon()` (`tests/common/mod.rs:82`: tempdir, bwrap symlink, daemon, host name `host-a`, `None` without bwrap, which is the existing early return) in place of `start_daemon` plus the manual `resolve_bwrap` and `symlink` (`:101-107`).
- New helper `async fn human_inbound(gateway: &mut Client, to: &str) -> Response` next to `gateway` (`:61`): sends `Request::HumanInbound` with the body `"message"` and unwraps the reply. Two callers in phase 2 (`:153-173`).
- Split `:178` into `team_up_without_remote_sessions_prints_no_remote_notice` (plain `common::start_daemon()`, no bwrap gate: it has no confined or remote session, which also gives it a different shape from the dry-run test), `team_up_dry_run_prints_no_lease_code` and `team_up_remote_session_with_a_derived_team_prints_one_twelve_digit_lease_code` (both with `common::start_confined_daemon()` and its `None` gate, as the original skipped without bwrap; the file has no `team` line, but a team file always gets a team derived from its directory, `src/team/file.rs:49-52`, so the session is not team-less) and a shared helper `fn team_up_output(dirs: &Dirs, team_toml: &str, flag: &str) -> (std::process::ExitStatus, String)`: writes `team_file(dirs.project.path())`, runs `team up <flag> --file config/team.toml` with `Dirs::run`, and returns the exit status and stdout followed by stderr (the `format!("{}{}", ..)` repeated three times at `:199-203`, `:221-225`, `:241-245`). The third test does not assert the exit status today; it keeps ignoring it (`let (_, output) = ..`; asserting success would add a pin and is out of scope). The helper is not used by the refusal and lease tests (phase 1 and 2): one pins stderr and the other stdout, and the combined output would weaken both pins; that is a deliberate boundary, not a half-migration.
- Replace the pair `:262`/`:300` with one helper `async fn assert_remote_team_up_waits_for_enter_before_attaching(team_line: &str) -> anyhow::Result<()>` (the 25-line procedure, with `team_line` interpolated into the team file by `format!`) and two tests that call it: `team_up_remote_waits_before_attaching` (`"team = \"team-a\""`) and `team_up_remote_without_team_name_still_waits_before_attaching` (`""`); the second name is kept although the file gets a derived team (see above), so the pair covers an explicit and a derived team name through the same code path. The `format!` team file has no other braces; the empty line left by `""` is harmless. Test names stay. `team_up_remote_detach_does_not_wait_for_enter` (`:336`) is unchanged.

Is this what a senior would write without the finding? Two behaviors on two daemons in one test, and three independent runs in one test, are split along behaviors with names that say what they pin; the pair `:262`/`:300` is one procedure for two inputs (one line of a TOML differs), which a senior would write once. This is not the rows 26/28 situation (a shared assertion helper over two different setups, kept as an owner candidate): here the entire body is the same. The pre-lock consultant is asked to judge this honestly; if the helper for the pair reads as cs-driven, the pair stays a recorded candidate (row 29) and only the two Large Method rows are done.

Tag: `engineering` (to be confirmed by the consultant's design read).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| The four rows and their line counts are as stated | `findings.tsv` | probed |
| `start_confined_daemon` = tempdir + `bwrap-path/bwrap` symlink + `Daemon::start` with host `host-a`, `None` without bwrap | `tests/common/mod.rs:63-84` | read |
| `start_daemon` = `start_daemon_in(dir, Some("host-a"), default)`; creates `bwrap-path`; retries the lock | `tests/common/mod.rs:360-` | read |
| The pty tests already use `start_confined_daemon` | `team_up_remote.rs:263,:301,:338` | read |
| `Dirs::run` runs in `project` with the state home | `tests/common/dirs.rs:44` | read |
| The product writes the lease lines in `src/commands/team.rs:461-490`; the refusal text comes from `src/team/validate.rs:178` | source | read |
| The test names appear in `docs/verification-debt.md:126` (the kept `team_up_remote_waits_before_attaching` and the `team_up_pty` row, whose spawn moves into the helper) and, stale, in `docs/backlog.md:129`; neither is in the developer's scope: the architect updates the debt row's site text in the accepting commit | `rg team_up_remote tests docs` | probed by the consultant |
| A team file with no `team` line gets a team derived from its directory (`src/team/file.rs:49-52`), flag sessions never set `remote` (`src/team.rs:303`), so the `issue_lease_code` else branch (`src/commands/team.rs:485-490`) is unreachable; it goes to `docs/backlog.md` (F96) in the lock commit | source | read by the consultant, to be confirmed by the tester |
| The daemon reads the bwrap path lazily at each launch (`src/daemon/launch.rs:118-121`), start only stores the directory (`lifecycle.rs:91-95`), so symlink-before-start in `start_confined_daemon` and returning before the daemon starts without bwrap change nothing observable | source | read by the consultant |
| `Path`, `Duration`, `Instant`, `Response`, `Request`, `Client` come from `tests/teams/main.rs` via `use super::*` | `main.rs:6-13` | read; `std::process::ExitStatus` needs a full path |
| `a2amx::confine::resolve_bwrap` is no longer used in this file after the change | `rg` | to probe |

## 3. Out of scope

`tests/teams/main.rs`, the other two files, `common`, the product; the 10 s and 1500 ms waits, the 10m literal, the texts asserted; no new test for the lease expiry or the `send` direction beyond what exists.

## 4. Acceptance

- `cargo test --test teams -- --list`: the old two names (`team_up_validates_remote_before_start_and_carries_it_to_the_session`, `team_up_remote_lease_output_uses_derived_team_and_not_dry_run`) gone, the new five present, total +3 (the developer states the before and after counts); each old step lands exactly once (the developer maps them).
- `cargo test --test teams` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions; every import the removed code used re-checked (`symlink`, `resolve_bwrap` paths).
- Whole-tree scan against `target/scratch/cand-3j154`: the four rows gone, no row added; a Large Assertion Blocks row on a new helper is possible and reported.
- Mutation pass (tester, scratch snapshot, no path re-executing the binary; none of these sites touches `current_exe` or `foreground`; the tester re-reads each line number against the tree): `src/commands/team.rs:465` the agents list dropped (killed only by the lease test), `:470` the code removed (both lease tests), `:469` the `10m` duration text changed (killed only by the derived-team test, whose prefix contains it); `:496` the Enter prompt removed and `:743` `wait_for_enter` skipped (killed by the PTY tests); `:561` the dry-run guard removed (the dry-run test); `src/team/validate.rs:178` the condition made true (killed only by the `sessions.is_empty()` assertion of the refusal test, because the daemon refuses with the same text at `session_request.rs:84`; the tester confirms `plain` starts before `remote`); `session_request.rs:84` alone is masked by the client check (another file's test kills it, the tester names it); `src/daemon/remote.rs:274` `Send` enabled for `ToAgent` (the lease test's developer assertion). The `issue_lease_code` else branch at `src/commands/team.rs:485-490` is unreachable: equivalent, not a mutant to run.
- Developer evidence: the rustfmt non-blank line count of each new function before the scan (the lease test's hand count is about 63 and can reach 70; if it does, report it, do not add a helper to hide it); `--list` before and after (re-probe the teams binary's count), formatted non-blank line counts of each test and helper.
