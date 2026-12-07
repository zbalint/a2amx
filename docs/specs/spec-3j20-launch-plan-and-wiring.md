# Spec 3j20: `a2amx new` plans its confinement flags apart, and `wired_command` wires one harness per function

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j20-2026-12-07`. Developer plan file: `target/scratch/3j20/plan.md`.
Developer: junior (moves and splits, no behaviour change; the confinement flags only gain a grouping type).

**Scope (may be edited):** `src/cli.rs` (new `ConfineFlags`, the `New` variant uses it), `src/commands/launch.rs`, `tests/confine_show.rs` (one pin, section 4).
**Does not touch:** `src/commands/team/dry_run.rs` (it keeps calling `wired_command` and `Wiring` unchanged), `src/confine*`, `src/team.rs`, any other test, `docs/` (except the review record and the ledger rows the architect adds), `CHANGELOG.md` (no user-visible change: the flags, their names, their help text and their order in `new --help` do not change), `Cargo.toml`.
Test seam: the `a2amx` binary (`tests/confine_show.rs`, `tests/grant.rs`, `tests/daemon_cli/`, `tests/team/dry_run.rs`, and the suites that start sessions per harness).

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/commands/launch.rs` scores 8.61 with four findings:

- `plan_new` (Complex Method cc = 10, Large Method 81 lines) destructures a 21-field `Command::New`, six of whose fields are the `--confine-*` flags that only ever travel together: they are checked together ("require --confine"), validated together and turned into one `ConfineRequest`.
- `wired_command` (Large Method 72 lines) is three unrelated harness wirings (claude, agy, omp) in one `match`.
- Overall Code Complexity follows from both.

A senior developer would give the six flags one type (they are one concept: "what the user asked of the confinement"), turn them into a request in one function, and write one function per harness. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `Command::New` is destructured in exactly one place (`plan_new`) and built by clap only; no test or other module names `Command::New` fields. | `src/`, `tests/` grep for `Command::New` | probed: only `src/commands.rs:70` (matches `Command::New { .. }`) and `launch.rs` |
| `wired_command` and `Wiring` are used by `launch.rs` and `commands/team/dry_run.rs`; their signatures do not change. | `dry_run.rs:3,135` | read |
| The six `--confine-*` flags are on `new` only; `team` takes the same concept from the team file (`src/team.rs`), not from these fields. | `src/cli.rs:75-95` | read |
| The check order in `plan_new` today: confine flags without `--confine` is an error; with `--confine` the grants are validated; then `--remote`, the activity watch, the heartbeat, the watch validation. Grants are deduplicated before the "any flag set" test (so a grant flag counts as set whenever it is given). | `launch.rs:100-126` | read |
| `--confine-* flags require --confine` on `new` is pinned for `--confine-default-hides` (`tests/confine_show.rs:340`), `--confine-keep-env` and `--confine-grant` (`tests/team/parse_and_guards.rs:161`, `new_confine_options_require_confine_before_daemon_connection`); `--confine-write`, `--confine-hide` and `--confine-unhide` have no test on `new`, and no test combines a confine flag with a later invalid option. | `tests/` | read (consultant, architect) |
| Clap derives the arg id and the default value name from the field name: today's `new --help` prints `--confine-write <CONFINE_WRITE>` (and `_HIDE`, `_UNHIDE`, `_GRANT`, `_KEEP_ENV`; default-hides sets `value_name = "BOOL"`). | installed binary `new --help` | probed (consultant, architect); the developer's help diff is the proof |
| The architect's probe of the target shape (scratchpad, nothing in the tree) scores 10.00 over `cs check --file-name launch.rs`. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

1. `src/cli.rs`: `#[derive(Debug, clap::Args)] #[group(skip)] pub struct ConfineFlags { pub confine_write: Vec<String>, pub confine_hide: Vec<String>, pub confine_unhide: Vec<String>, pub confine_default_hides: Option<bool>, pub confine_grant: Vec<String>, pub confine_keep_env: Vec<String> }`. The field names stay the `confine_*` names: clap derives each arg id, and with it the default value name in help and error text (`--confine-write <CONFINE_WRITE>`), from the field name, so a rename would change the help. Every field keeps its `#[arg(...)]` attribute, long name, `value_name` and doc comment exactly as on `Command::New` today. `#[group(skip)]` keeps the parser's argument set as today (clap would otherwise add an implicit group named after the struct). `Command::New` replaces the six fields with `#[command(flatten)] confine_flags: ConfineFlags`, after `remote`, where the six fields are today. `a2amx new --help` is byte-identical before and after (the developer diffs it).
2. `src/commands/launch.rs`:
   - `plan_new` destructures the shorter `Command::New` and calls `confine_request(confine, confine_flags)?` at the place of the first confine block (today's `launch.rs:100-112`); the second block (today's `127-137`, the `ConfineRequest` build, which cannot fail) moves into `confine_request` too, so it now runs before the `--remote` parse instead of after the watch validation. Every other line is unchanged and no failing check changes its order.
   - `fn confine_request(confine: bool, flags: ConfineFlags) -> anyhow::Result<Option<ConfineRequest>>`: without `--confine`: any flag set (any list non-empty, or `confine_default_hides` is `Some`, including `Some(true)`) returns `--confine-* flags require --confine` and none set returns `None`; grants are deduplicated with `crate::team::deduplicated_values(&[], &flags.confine_grant)` for the request only (deduplication never empties a list, so it does not change the test); with `--confine`: `crate::grant::validate(&grants)?` then the `ConfineRequest` exactly as built today. The "any flag set" test is an inline expression inside `confine_request`; no method on a `cli.rs` type (one caller, and `cli.rs` does not reach `confine` or `grant`).
   - `wired_command` keeps its signature and becomes the `match`: `Claude => wire_claude(command, wiring).await`, `Agy => wire_agy(home, command, wiring).await`, `Omp if !wiring.install_extension => Ok(command)`, `Omp => wire_omp(home, command, wiring).await`, `Generic | Codex => Ok(command)`. The three functions are the three arms' bodies moved unchanged (including the `shortcut:` comment in the agy one); each returns `anyhow::Result<Vec<String>>`; none is `pub`.
3. No error message, check order, exit code, flag name, help text or wired argument vector changes. No new type besides `ConfineFlags`.

## 4. Pin

Written first and shown PASSING at HEAD (it pins existing behaviour; the developer shows it failing under a one-line mutant, restored by checksum), in `tests/confine_show.rs` beside `confine_default_hides_requires_confine`: `new_rejects_each_path_confine_flag_without_confine`: for each of `--confine-write=/tmp`, `--confine-hide=/tmp`, `--confine-unhide=/tmp` (the three flags no `new` test reaches), `new <flag> -- sh -c true` exits non-zero with `--confine-* flags require --confine` on stderr and without `cannot reach the a2amx daemon` (the check runs before the daemon connection). A second test, `new_checks_confine_flags_before_the_remote_mode`: `new --confine-write=/tmp --remote=bogus -- sh -c true` fails with `--confine-* flags require --confine` and not with the remote-mode error (read the remote error text from `RemoteMode::parse` in the code before writing the assertion). The new tests must not add a cs warning to `tests/confine_show.rs` (its three existing warns are older).

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j20-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Never mutate `foreground` or `current_exe` re-exec paths. Mutants, each to be killed by a test (name it in the REPORT): (1) the "any flag set" expression ignores one of `confine_write`, `confine_hide`, `confine_unhide`, `confine_grant`, `confine_keep_env`, `confine_default_hides` (six mutants; killed by the new pin, `parse_and_guards.rs:161` for grant and keep-env, and `confine_default_hides_requires_confine`); (2) `confine_request` skips `grant::validate` (name the killer); (3) the flag check moved after the `--remote` parse (killed only by the second new test; "after the grants validation" is equivalent, because the validation runs only with `--confine`, when the flag check passes); (4) `no_default_hides` computed from `== Some(true)`; (5) `wire_claude` ignores `channel` (the two argv builders swapped); (6) `wire_agy` skips the extension install; (7) `wire_omp` passes `authorize_peers: true`; (8) `Omp if !install_extension` arm removed. What the spec does not say: the arms of `wired_command` with no reaching test survive and are classified.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test confine_show --test grant --test team` and `target/debug/a2amx new --help > target/scratch/3j20/help.before` (the binary built at HEAD by that run, not the installed one; both help dumps run in the same environment, because help prints `[env: ...]` values; also save the error text of `new --confine-write` with a missing value). Then the pin first, then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together); `target/debug/a2amx new --help` (rebuilt, same environment) and the saved error text diffed against the saved files: empty.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/launch.rs src/cli.rs tests/confine_show.rs`: `launch.rs` 10.00 with no warn; `cli.rs` N/A or clean; `confine_show.rs` no new warn.
4. `git status --short` shows only the three paths of section 0; scratch deleted.

## 7. Out of scope

`commands/daemon.rs` findings, the `grants.rs:77` argument count, `pick_session_name`, `parse_activity_watch` and the second `parse_interval` use in `plan_new` (one-line duplicates of a shape; not findings), any rename.

## 8. Review record (pre-lock)

Consultant findings: F1 (high) renaming the fields changes `new --help` and clap error text (arg id and value name derive from the field name): keep the `confine_*` names (accepted, probed against the installed binary); F2 the "five flags untested on `new`" claim was false, two are pinned by `parse_and_guards.rs:161` (accepted: pin narrowed to three flags, row corrected); F3 mutant 3 half equivalent and the `--remote` order unpinned (accepted: second test); F4 the help diff must name the binary and environment (accepted); F5 `#[group(skip)]` (accepted); F6 the second confine block moves too (accepted, wording); F7 the dedup order is irrelevant to the flag test (accepted); `is_set` as an inline expression, `confine_request` stays in `launch.rs` (accepted).

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | F1 (high): renaming the flag fields changes `new --help` value names and clap error text; the draft promised byte-identical help | `confine_*` field names kept; help diff in the acceptance | engineering |
| Draft review | consultant | F2: the claim "five flags have no test on `new`" was false (two are pinned in `parse_and_guards.rs`) | claim row corrected, pin narrowed to three flags | engineering |
| Draft review | consultant | F3: the `--remote` order of the confine check was unpinned; half of mutant 3 was equivalent | second pin added, mutant reworded | engineering |
| Draft review | consultant | F4 to F7: which binary the help diff uses, `#[group(skip)]`, the second confine block moves too, dedup order irrelevant | spec text corrected | engineering |
| Implementation | developer | The six-way `||` of the any-flag test left `confine_request` at cc 9 (9.68); the architect's probe had hidden it behind an `is_set` call | developer used a bool array; architect changed `.into_iter().any(|is_set| is_set)` to `.contains(&true)` (the closure was noise) | cs-driven, and clearer than the six-way OR |
| Implementation | developer | `#[derive(Debug, Subcommand)]` moved below the comment and `allow` of `Command` | architect restored the order | engineering |
| Implementation | developer | Reused new test helpers in two existing tests (`test_dirs`) | accepted: same file, removes four copies | engineering |
| Tester pass | tester | Mutants 2 (skip `grant::validate`) and A (no grant dedup) survived: no test passes an unknown or repeated grant through `new` | two pins added by the architect, each shown failing under its mutant (restored by checksum) | engineering |
| Tester pass | tester | Mutant 6 (the Agy extension install skipped) survived; the tester's first claim (no test launches an Agy session) was false, `kill_and_down.rs` does but never reads the install marker | the existing ledger row (Agy install flag in `wired_command`, mutant M9b) already names this test and the closing assertion; no new row | engineering |
| Tester pass | tester | The architect's guard pattern `a2amx (daemon|new)` matched no test process, so the zero process counts were not evidence | pattern fixed in `AGENTS.md`; no leftover found afterwards | engineering |
| Tester pass | tester | `confine_default_hides_controls_home_visibility` timed out waiting for a foreground daemon under suite load in four mutant runs | classified flaky (known readiness-deadline flake); no kill was credited to it | engineering |
| Architect review | architect | The new pins first repeated a call shape and added two Code Duplication warns to `tests/confine_show.rs` | `run_new_without_daemon` helper; the file is back to its three older warns | engineering |

Result: 15 mutants, 12 killed by the draft pins, the three survivors above (two closed by new pins, one an existing ledger row). cs: `launch.rs` 8.61 to 10.00. The process limit (`ulimit -u`) and `timeout` held in every run; the architect's `pgrep` pattern `a2amx (daemon|new)` never matched the test processes (argv is `a2amx --home <dir> daemon start`), so the zero counts proved nothing, and the tester found it itself (an architect error in the guard text, now corrected in `AGENTS.md` to `pgrep -c -x a2amx`; a post-run check found no leftover process). Mutant 6 survives although a test reaches it: `tests/daemon_cli/kill_and_down.rs` launches `new --harness agy` with a stub whose install writes a marker the test never reads.

