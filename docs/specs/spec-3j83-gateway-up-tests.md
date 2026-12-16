# Spec 3j83: gateway launch tests become a directory target with argv, sandbox, gateway_template and launch_refusals modules, two long tests split by behavior, repeated setup gets names

## 0. Status

LOCKED. Context `a2amx-gateway-up-tests-3j83-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `3627385`. Test-only.

Scope (may be edited): `tests/gateway_up.rs` is moved with `git mv` to `tests/gateway_up/main.rs` (it becomes the parent); new `tests/gateway_up/argv.rs`, `sandbox.rs`, `gateway_template.rs`, `launch_refusals.rs`.
Does not touch: `src/`, `tests/common/`, `tests/gateway_token.rs`, `docs/backlog.md` (item I24 names `tests/gateway_up.rs` by old line numbers; that text is history and stays), other specs.

## 1. Why

`tests/gateway_up.rs` (908 lines, 23 tests of its own; `--list` also shows `common::fake_discord::tests::push_message_survives_gateway_reconnect` from the shared module) has 10 CodeScene findings at base `target/scratch/base-3j82` (568 total): Low Cohesion (line 1); Complex Method cc 15 and Large Method 73 lines at `sandbox_argv_matches_worked_vector_without_external_resolv_target` (40); Large Method 75 lines at `sandbox_blocks_same_user_unix_sockets_and_host_runtime_bus` (280); Code Duplication at `empty_gateway_token_does_not_create_template` (471) and `failed_gateway_token_write_does_not_create_template` (491); Large Method 91 lines at `sandbox_link_mount_sees_new_address_after_daemon_restart` (640); Large Method 84 lines at `gateway_run_prints_the_slack_warning_once_and_discord_does_not` (734); Code Duplication at `sandbox_for_slack_binds_both_slack_token_files_and_not_discord_token` (827) and `sandbox_for_discord_is_unchanged` (851).

The file holds four responsibilities: the pure `sandbox_argv` vector, real-bubblewrap probes of the sandbox, the gateway template and token command, and the refusals of `gateway up` and `gateway run`. The setup repeats: a seven-field `LaunchPlan` literal (9 times; six of them (L16, L41, L116, L401, L828, L852) share the same values except for one or two fields), the write-then-chmod-0600 pair (9 times), the spawn-and-feed-stdin of `gateway token` (3 times), the kill-wait-panic triple (5 times), the Slack gateway root (built in full once, L739-769, and in part, config and bot token only, at L871-880).

The directory form follows `tests/status/main.rs`: a top-level `tests/gateway_up.rs` is a crate root, so `mod argv;` in it would resolve to `tests/argv.rs`, which Cargo would also run as its own test target. `cargo test --test gateway_up` still names the target.

Alternatives rejected: folding the argv assertions into a table of (path, mode) rows (the exact worked examples are the assertions); a `LaunchPlan` builder type (struct update on one `sample_plan()` fixture does it); splitting `sandbox_link_mount_sees_new_address_after_daemon_restart` into two tests (it is one scenario: first address, restart, second address); moving the four real-bubblewrap probes' scripts into files (they are short and read with their test); splitting `gateway_up_refuses_missing_inputs_and_symlinked_link` and `gateway_up_refuses_preflight_and_link_failures_without_creating_lock` (not flagged; four and two scenarios of one rule each, and a split would only add names).

## 2. Target shape

`main.rs` keeps the file's first lines (`#![allow(clippy::expect_used, clippy::unwrap_used)]`), `#[path = "../common/mod.rs"] mod common;` (as `tests/confine/main.rs` does), `mod argv; mod gateway_template; mod launch_refusals; mod sandbox;`, the imports its fixtures use, and the fixtures more than one module uses: `prepare_gateway_files`, `prepare_state`, `run_gateway_up`, `assert_error_contains` (as they are) and one new fixture:
- `fn write_private(path: &Path, contents: &str)` = `fs::write(path, contents).unwrap(); fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();`. It replaces the 9 write-then-chmod pairs: the two loops of `prepare_gateway_files` and `prepare_state` (one site each), L522-523, the four of the Slack root in L742-769, and the two of L873-880.
Each child starts with `use super::*;`. Imports: one that a `main.rs` fixture uses stays in `main.rs`; one that only one child uses lives in that child; one that two children use and no `main.rs` fixture does is imported in each of them (that is `LaunchPlan`, `sandbox_argv`, `PathBuf` for `argv` and `sandbox`, and `Stdio` for `gateway_template` and `sandbox`). Probed in the base: `symlink` is used only by `launch_refusals`; `FileTypeExt`, `UnixListener` and the tokio `AsyncBufReadExt` and `BufReader` only by `sandbox`. Test attributes (`#[test]`, `#[tokio::test]`) stay as in the base.

`argv.rs` (9 tests, pure, no bubblewrap): fixtures `fn sample_plan() -> LaunchPlan` (bwrap `/usr/bin/bwrap`, layout `Layout::new("/home/me/state")`, exe `/opt/a2amx`, `rust_log` None, `resolv_target` None, `die_with_parent` true, provider Discord) and `fn binds(argv: &[String]) -> Vec<&[String]>` (the `windows(4)` filter on `--ro-bind` and `--bind` of L51-54; three callers, the first three split tests, the fourth uses only `argv`). The three other literals stay as they are: L191 in `shell_layout`, L327 and L365 in `sandbox.rs`. `sample_plan()` replaces six literals by struct update: L16 (`rust_log: Some("debug".into()), resolv_target: Some("/mnt/wsl/resolv.conf".into())`), L41 (as is), L116 (`die_with_parent: false`), L401 (`layout` with `/tmp/- state 'quoted'`), L828 (`provider: Slack`), L852 (as is). Tests:
- kept as they are apart from the fixture: `sandbox_argv_matches_worked_vector_with_external_resolv_target`, `sandbox_argv_background_omits_die_with_parent`, `sandbox_keeps_inner_arguments_after_separator`, `sandbox_for_slack_binds_both_slack_token_files_and_not_discord_token`, `sandbox_for_discord_is_unchanged`;
- the 73-line `sandbox_argv_matches_worked_vector_without_external_resolv_target` is split into four by behavior, each building `sample_plan()` and `sandbox_argv(&plan, &[])`, bodies and asserts as in the base:
  - `sandbox_argv_binds_only_the_link_gateway_config_token_and_gateway_state_of_the_layout` (L55-80: `layout_bind_paths` length 4 and the four `ends_with` pairs);
  - `sandbox_argv_binds_the_link_config_and_token_read_only_and_the_gateway_state_writable` (L81-95);
  - `sandbox_argv_binds_no_broad_part_of_the_state_root` (L96-106);
  - `sandbox_argv_remounts_read_only_and_starts_in_the_gateway_state_directory` (L107-111).

`sandbox.rs` (4 tests, real bubblewrap through `bwrap_for_test`, skip rule unchanged): the four existing tests `sandbox_hides_state_host_and_limits_writes_to_gateway`, `sandbox_blocks_same_user_unix_sockets_and_host_runtime_bus`, `sandbox_clears_environment_except_path_pwd_and_rust_log`, `sandbox_link_mount_sees_new_address_after_daemon_restart`, with `bwrap_for_test`, `shell_layout` and `run_sandbox` moved here (every caller is in this module). Two changes inside:
- the interpreter scripts of the socket test (L307-313 and L315-324) become two module constants `PERL_CONNECT_PROBE` and `PYTHON_CONNECT_PROBE`; the test picks one as it does now;
- the link-mount test's five kill-wait-panic sites (L675-677, L681-686, L707-709, L713-718, L724-726) call `async fn kill_and_panic(child: &mut tokio::process::Child, message: String) -> !`, which runs `let _ = child.kill().await; let _ = child.wait().await; panic!("{message}")`; the messages are the base messages. Probed: an `async fn -> !` called as `kill_and_panic(..).await` in a match arm compiles on the pinned toolchain with `-D warnings`.

`gateway_template.rs` (5 tests): `gateway_token_and_up_create_gateway_template_once`, `empty_gateway_token_does_not_create_template`, `failed_gateway_token_write_does_not_create_template`, `gateway_up_on_token_only_root_writes_template_then_reports_missing_guild`, `ensure_gateway_file_preserves_dangling_symlink`, with the fixture `fn run_gateway_token(home: &Path, stdin: &[u8]) -> Output` (spawn `gateway token` with piped stdin, write the bytes, wait; the spawn of L429-437, L475-483, L496-504 and the write and wait after it) used 3 times; L522-523 use `write_private`.

`launch_refusals.rs` (10 tests): the seven kept tests `gateway_up_refuses_missing_inputs_and_symlinked_link`, `gateway_up_refuses_each_missing_link_file`, `gateway_up_requires_pairing_without_fallback`, `gateway_up_requires_bubblewrap_without_fallback_with_running_daemon` (`#[tokio::test]`), `gateway_up_refuses_a_bubblewrap_that_fails_preflight`, `up_for_slack_fails_before_bwrap_naming_a_missing_app_token_file`, `gateway_up_refuses_preflight_and_link_failures_without_creating_lock`, and the 84-line `gateway_run_prints_the_slack_warning_once_and_discord_does_not` split into three, asserts as in the base:
- `gateway_run_for_slack_prints_the_unenforced_member_limit_warning_once` (L771-786, the count is 1);
- `gateway_run_for_slack_with_pair_only_prints_no_warning` (L789-804; it now runs on its own fresh `slack_home()`, where the base reused the root the first `gateway run` had used; the warning branch depends only on the provider and `pair_only`);
- `gateway_run_for_discord_prints_no_warning` (L806-823; its root is `prepare_state`).
Module items: `const SLACK_WARNING: &str` (the string of L736), `const SLACK_CONFIG: &str` (`"provider = \"slack\"\nworkspace_id = \"T12345678\"\n"`, used by the Slack root and by L874-875), `fn slack_home() -> tempfile::TempDir` (the Slack root of L739-769: `ensure`, config, bot token, app token, pairing; used by the two Slack tests) and `fn gateway_run(home: &Path, extra: &[&str]) -> Output` (`--home <home> gateway run <extra>`, the binary of `CARGO_BIN_EXE_a2amx`, inheriting the environment as the base does; 3 callers). `gateway_run` does not reuse `run_gateway_up`: that one sets `PATH`, `HOME` and `A2AMX_TOKEN`, the base `gateway run` calls set none.

Names: no test or fixture shares a name with a module (`argv`, `sandbox`, `gateway_template`, `launch_refusals`).

Test count of the target (as `--list` prints it): 29 = 28 own (`argv` 9, `sandbox` 4, `gateway_template` 5, `launch_refusals` 10) plus the one `common::` test. Removed exactly `sandbox_argv_matches_worked_vector_without_external_resolv_target` and `gateway_run_prints_the_slack_warning_once_and_discord_does_not`; added exactly the 7 names above (4 + 3). The base has 24 listed (23 own). No assert is dropped or added.

## 3. Expected stays

Large Method may remain on the link-mount test (one scenario with two daemon generations) and the socket test; Code Duplication may remain between the tiny Slack and Discord argv tests (L827, L851) and between the three `gateway run` tests: the asserts are the examples under test. The resolv bind (`src/gateway_launch.rs` L44-47) is asserted by no test, before or after (the with-external test checks only paths, `--chdir` and `--remount-ro`); a mutant there is expected to survive and the tester classifies it (gap, a candidate for `docs/verification-debt.md` with a tests-only hardening spec, not part of this one).

## 4. Acceptance

Same checks as 3j82 §4: fmt, clippy, `git diff --check`, `cargo test --test gateway_up` and `A2AMX_REQUIRE_BWRAP=1 cargo test --test gateway_up` (bubblewrap is installed; the four real probes run, they do not skip), the full suite with a saved log, `--list` comparison with names, every `assert*` expression of the base present exactly once in the split (the four argv tests and the three `gateway run` tests take them from the two removed tests), no file over 1,000 lines, `cs check` per file, the architect's staged scan against `target/scratch/base-3j82`, and the tester's mutation pass:
- `src/gateway_launch.rs` `sandbox_argv`: `--die-with-parent`, the three `--unshare-*`, the tmpfs root, the link, gateway config and token binds and their mode (`--ro-bind`), the gateway state `--bind`, `--remount-ro`, `--clearenv`, the `PATH` value, the `RUST_LOG` setenv, `--chdir`, the `--` separator, the provider token files (Slack and Discord);
- `prepare` (`src/gateway_launch.rs` L131-152, ending before `pair_then_background`): the pairing refusal, the link-file check, bubblewrap resolution and preflight, and that a refusal creates no lock; not the `current_exe` line and not `up`, `pair_then_background` or `start_background` (they re-execute the binary; per AGENTS.md no mutant touches a re-exec path);
- `src/commands/gateway.rs` L140-143: the Slack warning printed once (the `if !pair_only` condition at L140 and the `eprintln!`), not on `--pair-only`, not for Discord;
- `ensure_gateway_file` (`src/config`) and the `gateway token` command: the template created once, not for an empty token, not after a failed write.
The resolv branch is expected to survive (§3). Every `gateway up` test runs with `PATH` empty (`run_gateway_up`, L224) or with a `/bin/false` bubblewrap (L630, L890), so a mutant that turns a refusal into success reaches `start_background` with a fake bubblewrap and does not re-execute `a2amx`; the tester still marks the `prepare` mutants not isolated and runs the `pgrep` guard.

Order of side effects: unchanged. Each test makes its own temp root, spawns the same processes in the same order as in the base; a split test repeats its own setup and shares nothing with its siblings.

## 5. Claims

| Claim | Where | How |
| --- | --- | --- |
| 908 lines, 23 own tests plus 1 `common::` test in `--list` (24 listed), 10 findings at the lines named in §1 | `wc -l`, `cargo test --test gateway_up -- --list`, `base-3j82/findings.tsv` | probed |
| 9 `LaunchPlan {` literals, 9 `from_mode(0o600)`, 3 `gateway token` spawns, 5 `child.kill()`, 22 `tempfile::tempdir` | `rg -c` | probed |
| `LaunchPlan` has all-public fields and `#[derive(Debug, Clone)]` | `src/gateway_launch.rs` L17-26 | read |
| a top-level `tests/*.rs` is a crate root (`mod x;` resolves beside it); the directory form with `#[path = "../common/mod.rs"]` is the repo's | `tests/status/main.rs`, `tests/confine/main.rs` | read |
| `async fn -> !` in a match arm compiles on 1.98.1 with `-D warnings` | scratch `rustc` probe | probed |
| the four real-bubblewrap tests run (no skip) with `A2AMX_REQUIRE_BWRAP=1` | `cargo test --test gateway_up <name>`, 4 of 4 pass | probed |
| no other file names `tests/gateway_up.rs` outside `docs/backlog.md` I24 and specs | `rg gateway_up docs src scripts .github` | probed |
| the resolv bind (L44-47 of `src/gateway_launch.rs`) is pinned by no test | `rg resolv tests`, the test body L15-37 | read |
| `prepare` calls `current_exe` (L144) and `up` re-executes | `src/gateway_launch.rs` | read |
| `prepare` is L131-152; the Slack warning condition is `if !pair_only` at `src/commands/gateway.rs` L140 | `sed -n` | read |
| each import is used where §2 puts it (`symlink` only `launch_refusals`; `FileTypeExt`, `UnixListener`, tokio readers only `sandbox`; `LaunchPlan`, `sandbox_argv`, `PathBuf` in `argv` and `sandbox`; `Stdio` in `gateway_template` and `sandbox`) | `rg` per import over the base | read (consultant) |
| the 10 asserts of base L51-111 and the 6 of L771-823 each land in one new test | walk by hand | read (consultant) |

## Amendment 1 (architect review of the developer's first result)

The implementation followed section 2 and the link-mount test grew from 91 to 101 lines: `rustfmt` wraps each `kill_and_panic(..)` call over six lines, and the two read-and-compare blocks stay. That is a change that does not read better, so the `sandbox.rs` item of section 2 is replaced by:
- keep `async fn kill_and_panic(child: &mut tokio::process::Child, message: String) -> !` (it now has 3 sites: two inside the new fixture and the exit wait of the base L720-728);
- add `async fn read_link_address(reader: &mut AsyncBufReader<tokio::process::ChildStdout>, child: &mut tokio::process::Child, which: &str, expected: &str)`: read one line with the base's 10-second timeout, `kill_and_panic` with `timed out waiting for {which} link address: {error}` on timeout, and with `{which} link address was {line:?}, expected {expected}` (the line trimmed, as the base prints `first.trim()`) when the trimmed line differs; `which` is `"initial"` for the first call and `"restarted"` for the second, so every message equals its base message;
- the test calls it twice (`read_link_address(&mut reader, &mut child, "initial", &old_address).await;` and the `"restarted"` one with `&new_address`) in place of the base blocks L665-687 and L698-719, and keeps its own exit wait with `kill_and_panic`.
The test count, names and asserts do not change. Section 3's forecast stands, with the new expectation that the link-mount test drops under the Large Method threshold; if it does not, it stays (one scenario with two daemon generations). Other items of section 2 are as built.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5` (a2amx-consultant, harness `claude`); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 BLOCKED; 1 amendment, found by the architect's review (Amendment 1).

Result: `tests/gateway_up.rs` (908 lines, 10 findings) became `tests/gateway_up/main.rs` (72 lines) plus `argv.rs` (205), `sandbox.rs` (303), `gateway_template.rs` (98) and `launch_refusals.rs` (193); 23 own tests to 28 (2 removed, 7 added), 29 listed with the `common::` test; 50 `assert*` macros in the base and 50 in the split. CodeScene 568 to 558: the file's 10 findings cleared, none added; `cs check` 10.00 on all five files.

Time: developer round about 25 min plus the Amendment 1 round (not timed); tester round about 50 min (14:50Z to about 15:40Z by its plan), of which the 29-mutant pass on the split took 433 s (first build cold 91 s, later builds 6 to 22 s, tests about 1 s each) and the full 29-mutant rerun on the base 669 s. The base rerun of every mutant was not asked for (the assignment asked for survivors only).

Mutants: tester 29 on `src/gateway_launch.rs`, `src/commands/gateway.rs` and the `gateway token` command, 25 killed, 4 survivors, each rerun on the base and surviving there too:
- M01 omit `--die-with-parent` when set: gap (no test asserts the flag when it is true);
- M05 tmpfs root target `/` to `/tmp`: gap (the root target is asserted by no test);
- M18 omit the resolv bind: gap, expected by section 3;
- M28 bypass the command-level empty-token check: equivalent (`relay_files::write_token` also rejects an empty token).
Developer 5 (4 killed, the resolv survivor); architect 3 killed (`--remount-ro` to `--remount-rw`, the pairing check, the Slack warning condition). The three gaps are on a confinement path, so they are not left open: they are closed by a tests-only hardening spec, locked and assigned next (it needs the owner's approval to stay open otherwise, per the verification standard).

Full `cargo test --no-fail-fast`: 2159 passed, 0 failed, 3 ignored.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | no home stated for an import two children use; wrong `LaunchPlan` field count and "at most one field" claim; `prepare` range 131-155 reached a re-exec function; warning condition is L140; the pair-only test now runs on a fresh root; the Slack root is built in full once; `binds` has 3 callers | folded into the lock (7 findings) |
| Architect review | architect | the spec's `kill_and_panic` shape made the link-mount test longer (91 to 101 lines; `rustfmt` wraps each call over six lines) and left two read-and-compare blocks: a spec-driven change that did not read better | Amendment 1: `read_link_address` with two callers; the test is 52 lines (architect and consultant miss: the shape was not tried in `rustfmt` form before the lock) |
| Implementation | developer | `argv.rs` omits `use super::*;` because it uses nothing from `main.rs` and `-D warnings` rejects an unused glob import | accepted, same as `tests/confine/harness_prepare.rs` |
| Tester pass | tester | the first mutation pass was invalid (runner naming mismatch, a malformed mutant, a fixed `ulimit`) and reported M01 from it before rerunning | the tester said so, rebuilt from a clean checkout and reran; only the valid rows count |
| Architect review | architect | three gaps in committed code found by the mutation pass (M01, M05, M18) | tests-only hardening spec, next |

Change tags: the directory target, the four modules, `sample_plan`, `binds`, `write_private`, `run_gateway_token`, `slack_home`, `gateway_run`, `read_link_address`, the split of the two long tests: `engineering`. `kill_and_panic` as first specified: `cs-driven` and not clearer, replaced by `read_link_address` (it stays for its three sites).
