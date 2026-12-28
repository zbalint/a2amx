# Spec 3j223: pin three behaviours of the team dry run

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: three new tests in `tests/team/dry_run.rs`. Does not touch `src/`, existing tests, the
`HomeDryRun` fixture, `tests/common`, `AGENTS.md` or `CHANGELOG.md`. The architect removes the three
matching rows of `docs/verification-debt.md` at acceptance.
Seam: the `a2amx team up --dry-run --file` command line.

## 1. Why

Three ledger rows from spec 3j33 name behaviour of the dry run that can be broken with every test
passing: the redaction of everything after `--`, the directory the confinement plan is built for, and
the errors for a confined member when `HOME` or `XDG_RUNTIME_DIR` is unset. Two of them are about
what the operator is shown of secrets and of confinement.

## 2. New tests

Each is a `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]` test (the child is awaited
synchronously while the daemon runs in the test process), uses `HomeDryRun::start().await`, writes
`team.toml` into `fixture.project.path()` and passes
`["team", "up", "--dry-run", "--file", "team.toml"]`. The two positive tests run `fixture.run` and
require a successful exit.

- `dry_run_redacts_a_flag_shaped_argument_after_the_separator`: the file is
  `[[session]]\nname = "worker"\ncommand = ["sh", "--", "--x=ab", "-v"]\n`. Stdout contains
  `  command: sh -- <6 bytes> <2 bytes>\n`, and neither stdout nor stderr contains `--x=ab`.
- `dry_run_plans_confinement_for_the_members_own_directory`: create `project/sub`; the file is
  `[confine]\nenabled = true\n[[session]]\nname = "worker"\ncommand = ["cat"]\ncwd = "sub"\n`.
  Stdout contains `  cwd: <canonicalized project/sub>\n` and `  confinement: manual\n`, and no line
  starting with `  writable: ` or `  protected: ` (the member's own directory is not listed, and
  the team file is outside it).
- `dry_run_of_a_confined_member_names_the_missing_environment_variable`: the same confined file
  without `cwd`. Run the binary three times through `a2amx_command(fixture.state.path(),
  fixture.project.path(), args)`, each time setting `HOME` and `XDG_RUNTIME_DIR` as
  `HomeDryRun::run` does and removing `RUST_LOG`, then: `env_remove("HOME")`;
  `env_remove("XDG_RUNTIME_DIR")`; both removed. Each run exits with code 1 with empty stdout;
  stderr is `a2amx: HOME not set\n`, `a2amx: XDG_RUNTIME_DIR not set\n`, and
  `a2amx: HOME not set\n`.

## 3. Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| everything after `--` renders as `<N bytes>`; before it, a flag with a value renders `<redacted, N bytes>` | `src/commands/team/dry_run.rs:37-65` | read and probed (`sh -- <6 bytes>`) |
| the dry run plans with the session's resolved directory | `src/commands/team/dry_run.rs` `dry_run_start` | read |
| the plan's own directory is filtered out of the `writable:` lines by comparing with the resolved directory | the filter at `src/confine/launch.rs:63-70`, `dry_run_lines_uses_resolved_cwd_when_filtering_writable_paths` | read; the `cwd = "sub"` run printed no `writable:` or `protected:` line (probed) |
| `HOME` is read before `XDG_RUNTIME_DIR`, with those texts and exit 1 | `src/commands/team.rs` `team_confine_plan` | read and probed (three runs) |

## 4. Out of scope

Production code; other ledger rows; changing the fixture.

## 5. Acceptance

1. The three tests pass on the current code (contract tests; there is no red phase).
2. `cargo test --test team`, `cargo test`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path; all
   isolated. Run `cargo test --test team`. Each fails the named test:
   - M1: `redact_argv` never sets `after_separator`: separator test.
   - M2: `dry_run_start` passes `team.dir` to `team_confine_plan`: own-directory test.
   - M3: `team_confine_plan` reads `XDG_RUNTIME_DIR` before `HOME`: environment test.
   - M4: a missing `HOME` becomes `unwrap_or_default()` instead of an error: environment test.
   - M5: the same for `XDG_RUNTIME_DIR`: environment test.

## Amendment 1: two tester survivors

The tester pass left two display mutants alive: a `path_lines` filter that stops filtering the
member's directory once there is a second writable entry, and a tail byte count made a character
count. Both are in section 2's tests; section 2 changes as follows, everything else is unchanged.

- Separator test: the command is `["sh", "--", "--x=ab", "-é"]`; the expected line is
  `  command: sh -- <6 bytes> <3 bytes>\n`.
- Own-directory test: create `user_home/extra`; append `[session.confine]\nwrite = ["~/extra"]\n`
  to the file. Replace the "no line" assertion with four line assertions, paths canonicalized:
  stdout contains `  writable: <user_home/extra>\n`; it contains neither `  writable: <project/sub>\n`
  nor `  writable: <project>\n` nor `  protected: <project/team.toml>\n`. Other lines are not
  counted: with `TMPDIR` inside a checkout, the fixture inherits that repository's Git paths.

Acceptance adds, with the same bounds and `cargo test --test team`:

- M6: the filter in `path_lines` (`src/confine/launch.rs`) becomes
  `plan.writable.len() > 1 || **path != resolved_cwd`: own-directory test.
- M7: the after-separator branch of `redact_argv` uses `argument.chars().count()`: separator test.

The third tester finding (no case distinguishes a set `XDG_RUNTIME_DIR` from an inherited one) is
about the test's own setup, needs no change and names no production behaviour.

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0 (three amendments, no BLOCKED).
All changes are `engineering` (tests only).

| stage | found by | problem | resolution |
| --- | --- | --- | --- |
| drafting | architect (probe) | the ledger row said `--x=ab` renders `<5 bytes>`; it is 6 | the spec uses the probed literal |
| draft review | consultant | a separator state that resets after one argument, and a raw value duplicated on another line or stderr, would pass | second tail argument; both streams checked for the raw value |
| draft review | consultant | a wrong displayed `cwd:` would pass the negative path checks; stdout on the error runs was not checked | exact `cwd:` line; empty stdout |
| tester pass | tester (deepseek) | a filter that stops hiding the member's directory when a second path is writable survived | Amendment 1: a second writable path |
| tester pass | tester (deepseek) | counting characters instead of bytes after `--` survived | Amendment 1: a non-ASCII argument |
| architect review | architect (mutant A1) | Amendment 1 replaced `-v` with `-é`, so a separator state that resets after one argument survived again | Amendment 2 |
| amendment review | consultant | a non-flag `é` as last argument would let a state that resets after two arguments survive | `--y=é` |
| amendment review | consultant | "exactly one writable or protected line" fails when `TMPDIR` is inside a checkout | four named lines instead of a count |

The tester's third survivor, removing the fixture's `XDG_RUNTIME_DIR` setting from the test, is test
setup and pins no production behaviour.

## Amendment 2: the flag-shaped tail argument after Amendment 1

Amendment 1 replaced `-v` with `-é`. `-é` renders as a byte count with or without the separator state,
so a state that resets after one argument survived again (architect mutant A1). Section 2's separator
test changes to: command `["sh", "--", "--x=ab", "-v", "--y=é"]` (`--y=é` is 6 bytes and 5 characters, and prints
`--y=<redacted, 2 bytes>` once the state has reset), expected line
`  command: sh -- <6 bytes> <2 bytes> <6 bytes>\n`.

Acceptance adds M8: the after-separator branch of `redact_argv` also sets `after_separator = false`:
separator test. M7 still applies.
The architect applied Amendment 2's two literals directly (tiny-change exception; the consultant
specified them) and ran M1, M7, M8 and a reset-after-two-arguments variant: all killed. The architect
also reran M6: killed.

The own-directory test's six repeated assertions were written by the architect as two loops
(`engineering`); M2 and M6 were rerun against them and killed.

## Amendment 3: split the dry-run tests by subject

With the new tests `tests/team/dry_run.rs` holds two subjects: the command's general behaviour
(report text, redaction, side effects, argument refusals), and confinement planning and validation,
which owns the private fixture `HomeDryRun` (a private user home and runtime directory; eight of the
nine confinement tests use it). The second moves to its own module. CodeScene prompted the look (five
new findings); an earlier design read (spec 3ih) called a split made only for the finding
`cs-driven`. The consultant's design read tags this one `engineering`: the grouping is by subject,
not by helper.

Scope adds `tests/team/dry_run_confinement.rs` (new), `tests/team/main.rs` (one `mod` line) and, for
the architect, the path in the `Team test environment lines` row of `docs/verification-debt.md`.

- `dry_run_confinement.rs` starts with `use super::*;`, `use a2amx::daemon::Daemon;` and a module
  doc line saying what it covers. It receives, byte for byte and in their current order:
  `HomeDryRun` with its `impl`; `dry_run_expands_home_relative_confine_paths`;
  `dry_run_manual_confinement_omits_the_grants_line`;
  `dry_run_reports_auto_grants_and_skipped_tool_directories`; `dry_run_rejects_unknown_keep_env`;
  `dry_run_rejects_existing_relative_omp_prompt_file`;
  `dry_run_prefixes_confine_prompt_option_errors_with_session_name`;
  `dry_run_lists_team_file_as_protected`;
  `dry_run_plans_confinement_for_the_members_own_directory`;
  `dry_run_of_a_confined_member_names_the_missing_environment_variable`.
- `dry_run.rs` keeps every other test unchanged. The one exception is this spec's own separator
  test, which no longer has the fixture: it takes `common::start_daemon()`, writes `team.toml` into
  that root and runs `run_binary`, as `dry_run_redacts_flag_values_and_non_flags` does. Its command,
  success check, expected line and two leak checks are unchanged. The `a2amx::daemon::Daemon` import
  goes.
- No other test body, name or assertion changes.

Acceptance adds: `cargo test --test team` reports the same test count as before the move (186) with
none failed; the sorted list of test names, ignoring the module prefix, is unchanged; M1, M2, M6, M7
and M8 are each killed by the same test; `scripts/codescene-count.sh compare` of `origin/develop`
against the staged tree shows no added finding.

| stage | found by | problem | resolution |
| --- | --- | --- | --- |
| gate | architect (CodeScene compare), Majel | the new tests added five findings in `tests/team/dry_run.rs`; the architect had recorded and accepted them and started the gate, and Majel held it before the push under the no-new-findings standard | Amendment 3: split by subject (`engineering`, consultant design read). CodeScene 98 to 98 against `origin/develop` |
| gate | architect | stopping the gate during the test run left two test daemons running | stopped with `daemon stop` |

The tester pass on the split found nothing: the 19 earlier tests are byte-identical, 186 tests with
unchanged names, mutants M1, M2, M4, M6, M7 and M8 killed. The architect reran M2 and M8: killed.
`lifecycle::up::team_up_installs_omp_extension_under_a2amx_root` failed once in a developer mutant
run and once in a tester mutant run and passed on the clean tree: a suspected load flake, not
investigated here.
