# Spec 3j20: `a2amx new` plans its confinement flags apart, and `wired_command` wires one harness per function

## 0. Status

DRAFT (pre-lock consultant review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j20-2026-12-07`. Developer plan file: `target/scratch/3j20/plan.md`.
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
| `--confine-* flags require --confine` is pinned for `new` only through `--confine-default-hides`; the other five flags have no test on `new` (the `team` guard has one, `tests/team/parse_and_guards.rs:169`). | `tests/confine_show.rs:340`, `tests/team/parse_and_guards.rs` | probed (grep for each flag in `tests/`) |
| The architect's probe of the target shape (scratchpad, nothing in the tree) scores 10.00 over `cs check --file-name launch.rs`. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

1. `src/cli.rs`: `#[derive(Debug, clap::Args)] pub struct ConfineFlags { pub write: Vec<String>, pub hide: Vec<String>, pub unhide: Vec<String>, pub default_hides: Option<bool>, pub grant: Vec<String>, pub keep_env: Vec<String> }`. Every field keeps its `#[arg(...)]` attribute, long name, `value_name` and doc comment exactly as on `Command::New` today. `Command::New` replaces the six fields with `#[command(flatten)] confine_flags: ConfineFlags`, after `remote`, where the six fields are today. `a2amx new --help` is byte-identical before and after (the developer diffs it).
2. `src/commands/launch.rs`:
   - `plan_new` destructures the shorter `Command::New` and calls `confine_request(confine, confine_flags)?` where the confine block was; every other line is unchanged and the validation order is unchanged.
   - `fn confine_request(confine: bool, flags: ConfineFlags) -> anyhow::Result<Option<ConfineRequest>>`: grants deduplicated with `crate::team::deduplicated_values(&[], &flags.grant)` first; without `--confine`: any flag set (any list non-empty, `default_hides` is `Some`, or the deduplicated grants non-empty) returns `--confine-* flags require --confine` and none set returns `None`; with `--confine`: `crate::grant::validate(&grants)?` then the `ConfineRequest` exactly as built today. The "any flag set" test is a method `ConfineFlags::is_set(&self) -> bool` in `src/cli.rs`, or an inline expression: the developer chooses the one that reads better and says which. (Today `confine_default_hides.is_some()` counts as set, including `Some(true)`.)
   - `wired_command` keeps its signature and becomes the `match`: `Claude => wire_claude(command, wiring).await`, `Agy => wire_agy(home, command, wiring).await`, `Omp if !wiring.install_extension => Ok(command)`, `Omp => wire_omp(home, command, wiring).await`, `Generic | Codex => Ok(command)`. The three functions are the three arms' bodies moved unchanged (including the `shortcut:` comment in the agy one); each returns `anyhow::Result<Vec<String>>`; none is `pub`.
3. No error message, check order, exit code, flag name, help text or wired argument vector changes. No new type besides `ConfineFlags`.

## 4. Pin

Written first and shown PASSING at HEAD (it pins existing behaviour; the developer shows it failing under a one-line mutant, restored by checksum), in `tests/confine_show.rs` beside `confine_default_hides_requires_confine`: `new_rejects_each_confine_flag_without_confine`: for each of `--confine-write=/tmp`, `--confine-hide=/tmp`, `--confine-unhide=/tmp`, `--confine-grant=docker`, `--confine-keep-env=GITHUB_TOKEN` (the five flags no `new` test reaches), `new <flag> -- sh -c true` exits non-zero with `--confine-* flags require --confine` on stderr and without `cannot reach the a2amx daemon` (the check runs before the daemon connection). The new test must not add a cs warning to `tests/confine_show.rs` (its three existing warns are older).

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j20-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Never mutate `foreground` or `current_exe` re-exec paths. Mutants, each to be killed by a test (name it in the REPORT): (1) `is_set` ignores `keep_env`, `grant`, `write`, `hide`, `unhide`, `default_hides` (six mutants; the new pin and `confine_default_hides_requires_confine` kill them); (2) `confine_request` skips `grant::validate`; (3) the flag check moved after the grants validation or after `--remote` parse (order); (4) `no_default_hides` computed from `== Some(true)`; (5) `wire_claude` ignores `channel` (the two argv builders swapped); (6) `wire_agy` skips the extension install; (7) `wire_omp` passes `authorize_peers: true`; (8) `Omp if !install_extension` arm removed. What the spec does not say: the arms of `wired_command` with no reaching test survive and are classified.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test confine_show --test grant --test team` and `a2amx new --help > target/scratch/3j20/help.before`. Then the pin first, then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together); `a2amx new --help` diffed against the saved file: empty.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/launch.rs src/cli.rs tests/confine_show.rs`: `launch.rs` 10.00 with no warn; `cli.rs` N/A or clean; `confine_show.rs` no new warn.
4. `git status --short` shows only the three paths of section 0; scratch deleted.

## 7. Out of scope

`commands/daemon.rs` findings, the `grants.rs:77` argument count, `pick_session_name`, `parse_activity_watch` and the second `parse_interval` use in `plan_new` (one-line duplicates of a shape; not findings), any rename.
