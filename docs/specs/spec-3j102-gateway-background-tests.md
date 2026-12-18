# Spec 3j102: gateway background tests share one rig and name their repeated steps

## 0. Status

LOCKED. Context `a2amx-gateway-background-tests-3j102-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `949a453`.

Scope (may edit): `tests/gateway_background.rs` only. Does not touch: `tests/common/`, `src/`, any other test file, `docs/`.

## 1. Why

`tests/gateway_background.rs` (977 lines, 19 test attributes; `cargo test --test gateway_background -- --list` lists 20 because `tests/common/fake_discord.rs` adds one) has four CodeScene findings in `target/scratch/base-3j101/findings.tsv`: Large Method at L375 (70 lines, `pair_handover_runs_background_gateway_after_confirmation`), L631 (99 lines) with Bumpy Road Ahead bumps = 2 (`background_gateway_lifecycle_survives_launcher_and_stops_by_group`), L841 (84 lines, `gateway_up_bwrap_flags_match_each_launch_mode`), and Low Cohesion at L1. The long tests are long because the same preparation and steps are written inline each time (counts are `rg -c`, lines matching):

- ten tests start with `let Some(_bwrap) = bwrap_for_test() else { return };`; nine of them then build `common::start_daemon()`, `FakeDiscord::new("123", 2)` and `prepare_real_gateway` (the tenth, `background_gateway_failed_start_is_bounded_and_releases_lock`, has no fake Discord and writes its own dead-endpoint config); `remove_file` of the pairing file appears eight times (seven `state/gateway/pairing.json`, one `layout.pairing()`);
- `run/gateway.pid` appears on nine lines: one remove (L87, a unit test), one exists check (L706) and seven reads, four of them `eventually` reads (L345, L418, L521, L880) and three bare reads after a synchronous `up` (L650, L814, L926);
- `wait_with_output` appears seven times, each under a 20 s timeout (L394, L466, L534, L562, L906, L920, L960; L906 drops the io result inside `let _ =`); `next_line` five times: L314 and L482 are search loops, L401, L460 and L954 drain to the end;
- `String::from_utf8_lossy(..)` 26 times, most of them `.stdout`/`.stderr` of a command output.

The 99-line test checks two things in one body (the launcher exits while the gateway lives on in its own session and refuses a second `up` or `up --pair`; `stop` removes the process and pid file, the log mode stays 0600, and a restart works). The 84-line test checks four launch modes in one body.

Alternatives rejected: a shared `tests/common` rig (only this file runs real-bubblewrap gateway processes); a table over the launch modes (each has different steps); a `Rig` struct (a fixture struct holding a `Daemon` drops its fields in declaration order, so `home` before `daemon` would delete the state directory first; a tuple keeps today's reverse drop order and keeps the `daemon.shutdown()` calls as they are, with no one-line pass-through); folding every launch mode into a new test each (two of them would be near-twins of `foreground_gateway_is_stoppable` and `pair_foreground_stays_running_until_stopped`, so those two take the flag assertions instead).

## 2. Target shape (settled after the consultant's attack)

File-local helpers:

- `async fn rig() -> Option<(TempDir, Daemon, FakeDiscord)>`: `bwrap_for_test`, `common::start_daemon`, `FakeDiscord::new("123", 2)`, `prepare_real_gateway`. Tests bind `let Some((home, daemon, discord)) = rig().await else { return };`; each keeps its own `daemon.shutdown()` (unwrapped where it is unwrapped now, `let _ =` where it is `let _ =` now). Nine tests use it; the failed-start test keeps its own setup (gate, `start_daemon`, its config).
- `fn unpair(home: &Path)`: removes `state/gateway/pairing.json` (the seven `state/gateway/pairing.json` sites; the `layout.pairing()` site in the last test stays).
- `fn gateway_pid(home: &Path) -> Option<u32>`: reads and parses `run/gateway.pid`. The three bare read sites become `gateway_pid(home).unwrap()` (this keeps the pin that the pid file exists when `up` returns); the `eventually` sites become `common::eventually(|| async { gateway_pid(home) })`; L880's closure calls it inside the existing closure (it also requires `--unshare-user` in the command line).
- `async fn finish(child: tokio::process::Child, what: &str) -> std::process::Output`: `timeout(20 s, child.wait_with_output()).await.expect(what).unwrap()`; used at the `wait_with_output` sites that remain after the flags test is replaced (L394, L466, L534, L562, L920 and L960; L906 goes with the replaced test).
- `async fn stderr_to_end(lines: &mut Lines<BufReader<ChildStderr>>) -> String`: no timeout inside. The L401 site keeps its own 20 s wrapper around the call and keeps its order (drain after `wait_with_output`); L460 and L954 keep draining before the wait and have no timeout (as now).
- `fn text_of(bytes: &[u8]) -> String` is NOT added (a one-line pass-through of `from_utf8_lossy`); `String::from_utf8_lossy` stays as it is.
- `async fn up_background(home: &Path, rust_log: Option<&str>) -> u32`: replaces `run_up_background_cmdline`; spawns `gateway up` (with `RUST_LOG` set or removed), asserts success with the stderr in the message, returns `gateway_pid(home).unwrap()`. Callers use `cmdline(pid)`. It wraps the launch in a 20 s timeout (the 99-line test already does; flag modes (a) and (d) gain a bound they did not have: declared).
- `fn spawn_foreground(home: &Path) -> std::process::Child`: `gateway up --foreground` in its own process group with `RUST_LOG` removed (used by `foreground_gateway_is_stoppable` and the flag assertion; the former did not remove `RUST_LOG`: declared, it needs the variable absent for the flag assertion and nothing else in that test reads it).
- `const DEAD_ENDPOINT_CONFIG: &str`: the config string that appears twice (L742, L950).

Test changes (every assertion survives; each new test starts its own rig):
- `background_gateway_lifecycle_survives_launcher_and_stops_by_group` (99 lines) becomes `background_gateway_outlives_its_launcher_and_refuses_a_second_up` (up with its 20 s timeout and stdout check; session of the pid is its own and not the test's; control channel through `common::eventually` in place of the hand-written 10 s yield loop, which is the same 10 s and yield; status running with the pid; the 3 s sleep and status again; `up` and `up --pair` refused with "already running"; then `stop_gateway`) and `background_gateway_stop_removes_process_and_pid_file_and_allows_restart` (up; stop with its 10 s timeout and stderr message; status exit 1 and "not running"; the `/proc/{pid}` wait loop and assertion; pid file gone; log mode 0600; restart with its 20 s timeout; stop). The second starts the gateway and stops it without the control-channel wait and the 3 s gap: declared timing change (`up` waits for readiness).
- `gateway_up_bwrap_flags_match_each_launch_mode` (84 lines) is replaced by two tests: `gateway_up_background_bwrap_carries_rust_log_warn_or_the_launchers_and_no_die_with_parent` (modes (a) and (d) with `up_background`, `cmdline`, `assert_bwrap_flags`, `stop_gateway`) and `pair_step_bwrap_is_pair_only_and_its_background_successor_is_not` (mode (c), including `unpair` first). Mode (b) moves into `foreground_gateway_is_stoppable` (after `spawn_foreground`: the `eventually` that waits for the pid and `--unshare-user`, then `assert_bwrap_flags(&args, None, true)`, then its existing steps), and mode (b2) into `pair_foreground_stays_running_until_stopped` (after `start_pair_handover`: `cmdline(handover.pid)`, `assert_bwrap_flags(.., None, true)`, contains `--pair`, not `--pair-only`).
- `pair_handover_runs_background_gateway_after_confirmation` (70 lines) keeps its name and shrinks through `rig`, `unpair`, `gateway_pid`, `finish`.
- The remaining pair-handover, kill and failed-start tests use the helpers where the shapes match.

Test count: 19 attributes become 21 (one removed, two added for the flags test, one added by the lifecycle split); `-- --list` lists 22.

## 3. Out of scope

`tests/common/`, the nine unit-style `gateway_proc` tests and `run_gateway`, `src/`, any change of a timeout other than those declared above, the 3-second and 200 to 300 ms sleeps. The Low Cohesion finding at L1 is expected to stay: the file holds two unrelated jobs (unit tests of `gateway_proc` and process-integration tests with about a dozen helpers that share no data with them); the honest fix is moving the unit tests into their own file, which is a separate follow-up spec, not part of this one.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `bwrap --version` first; every `cargo test` run of this file uses `A2AMX_REQUIRE_BWRAP=1` so a missing bubblewrap fails instead of skipping. `cargo test --test gateway_background -- --list` lists 22 entries (19 file attributes become 21; one more from `tests/common/fake_discord.rs`), all pass.
- Staged `scripts/codescene-count.sh scan --out target/scratch/cand-3j102 --index` (stage the file first, remove the output directory first) then `compare target/scratch/base-3j101 target/scratch/cand-3j102`: the three Large Methods and the Bumpy Road cleared, no finding added; Low Cohesion at L1 dispositioned on merit.
- Full `cargo test --no-fail-fast` once.
- Tester pass: diff read; the suite twice; base-versus-candidate mutants on argument data only, in a scratch snapshot: `--die-with-parent` removed from `sandbox_argv` (`src/gateway_launch.rs` L28-31), the RUST_LOG `--setenv` (L91) removed, the `warn` default (L125) changed to `info`, plus a few of the tester's own on `src/gateway_proc.rs` (pid file kept on stop, log mode). None edits the re-exec (`current_exe`, L144) or the foreground path. The mutation plan marks each mutant isolated or not (these run real launches: not isolated), uses `timeout`, a lowered `ulimit -u` where the tester's limit allows (else the inherited limit), and stops when `pgrep -c -x a2amx` passes its start plus 40. Each killed mutant is also run against the base file: a mutant killed on the base must be killed on the candidate.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 977 lines, 19 test attributes, 20 listed | `tests/gateway_background.rs`, `tests/common/fake_discord.rs` L22 | probed (consultant) |
| findings L1 Low Cohesion, L375, L631 (+ Bumpy Road), L841 | `target/scratch/base-3j101/findings.tsv` | probed |
| 10 gates; 9 `FakeDiscord::new`; 8 pairing removals; 9 `run/gateway.pid` lines (1 remove, 1 exists, 7 reads); 26 `from_utf8_lossy`; 7 `wait_with_output`; 5 `next_line` | the file | probed with `rg -c` (lines matching) |
| `common::eventually`: 10 s timeout, yields between checks | `tests/common/mod.rs` L396-408 | read |
| FakeDiscord, daemon and gateway lock bind port 0 or per-home paths; no shared state between parallel tests | `tests/common/fake_discord/{guild,http,ws}.rs`, `tests/common/mod.rs` L358-375 | read (consultant) |
| `--die-with-parent` is added in pure `sandbox_argv`; the `RUST_LOG` `--setenv` and the `warn` default are argument data; the re-exec is a separate step | `src/gateway_launch.rs` L28-31, L91, L125, L144 | read (consultant) |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 (the tester raised a timing BLOCKED and withdrew it after checking the base). Fix requests after the implementation: 0.

Result: `tests/gateway_background.rs` 977 to 881 lines; 19 test attributes became 21 (22 listed with the common fake_discord entry). CodeScene 464 to 460: the three Large Methods and the Bumpy Road cleared, nothing added; Low Cohesion at L1 stays (advisory file score 8.81).

Time: developer about 35 min (including a full `cargo test --no-fail-fast`, 2219 passed); tester about 55 min.

Mutants: developer 1 (`--die-with-parent` removed, killed by five tests). Tester 6 argument-data mutants, all killed on the candidate and on the base: M1 `--die-with-parent` removed, M2 RUST_LOG `--setenv` removed, M3 detached default `warn` to `info`, M4 detached plan with die-with-parent, M5 pid file kept after stop, M6 log mode not 0600; none lost a pin, none touched the re-exec path; all are not isolated (real launches). Architect 1: `--unshare-user` replaced by `--unshare-ipc` in `sandbox_argv`, killed by `foreground_gateway_is_stoppable`, file restored by sha256.

Architect full run: one `tests/attach_cli` failure (`client_file_prefix_reaches_attached_session`), passed standalone: the known timing flake under load.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: a `Rig` struct drops `home` before `daemon` (drop order trap), and `Rig::shutdown` is a one-line pass-through | tuple return `(home, daemon, discord)`; callers keep `daemon.shutdown()` (architect miss) |
| Draft review | consultant | HIGH: the draft's mutants named flag and RUST_LOG edits without the bounded-run rules and isolation marks (downgraded to MED after reading `sandbox_argv`: argument data, not the re-exec) | acceptance names argument-data mutants only, bounds, isolated or not |
| Draft review | consultant | HIGH: claim "ten tests use the rig" was false (nine had a fake Discord) | corrected; failed-start test keeps its own setup |
| Draft review | consultant | MED: pid-read count, anchors, drain timeouts and orders differed per site; the `--list` count missed the common test; the split test name overclaimed; flag modes (b) and (b2) would duplicate existing tests | pid helper decided, drains keep per-site timeout and order, count 22, honest names, flags folded into the existing foreground tests |
| Draft review | consultant | LOW: Low Cohesion at L1 will survive (two jobs in one file) | accepted on merit, split named as the follow-up |
| Tester pass | tester | BLOCKED on the two 300 ms sleeps removed with the replaced flags test (not declared in the spec); withdrawn: they belonged only to that test | undeclared but intended; recorded here (architect miss: the spec did not list them) |
| Tester pass | tester | spec says nine tests use `rig`; the candidate has 11 call sites (nine originals plus the second lifecycle test and the pair-step test) | spec count wrong (architect miss); no behavior effect |
| Tester pass | tester | first mutation harness attempts invalid (M4 regex no-op, M6 mode set before the chmod) and left scratch gateways | discarded, rerun with verified diffs, launchers cleaned |

Change tags: `rig`, `unpair`, `gateway_pid`, `finish`, `stderr_to_end`, `up_background`, `spawn_foreground` and the test splits are `engineering` (the repeated setup and the two-job tests were what made the methods long). No cs-driven change. Low Cohesion at L1 left on merit: the file holds the `gateway_proc` unit tests and the process-integration tests; moving the unit tests to their own file is the follow-up.
