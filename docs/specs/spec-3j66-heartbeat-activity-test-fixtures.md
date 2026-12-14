# Spec 3j66: heartbeat and activity CLI tests share three assertion helpers and split by notice kind

## 0. Status

LOCKED. Context `a2amx-heartbeat-activity-fixture-3j66-2026-12-14`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base commit `036118b`.

**Scope** (test-only; no `src/` change, no behavior change):
- `tests/daemon_cli/heartbeat_and_activity.rs` (deleted; its 12 tests move, see section 2)
- `tests/daemon_cli/heartbeat.rs` (new), `tests/daemon_cli/activity_notices.rs` (new)
- `tests/daemon_cli/main.rs` (the `mod` list: `heartbeat_and_activity` out, `heartbeat` and `activity_notices` in, alphabetical; plus the two shared helpers of section 2)
- `docs/verification-debt.md` (the activity-order gap row names `tests/daemon_cli/heartbeat_and_activity.rs`: the developer rewrites that path to `tests/daemon_cli/activity_notices.rs`; nothing else changes there)

Does not touch: `src/`, `tests/common/`, any other `tests/daemon_cli/` file (`notice_pins.rs`, `reset.rs`, `daemon_lifecycle.rs` and `activity_start_reset.rs` keep their findings), historical specs under `docs/specs/` that name `heartbeat_and_activity` (they record what was true then). Public test seam: `cargo test --test daemon_cli`.

## 1. Why

CodeScene at `036118b` lists eight findings in `heartbeat_and_activity.rs`: Low Cohesion, Code Duplication at lines 164, 357, 397 and 447, Large Method at 198 (81 lines), 281 (71) and 496 (72). A read shows four real causes:

1. The two held-delivery tests (`held_delivery_keeps_at_most_one_heartbeat_open`, 164, and `held_activity_delivery_keeps_at_most_one_open_message`, 357) end with the same block: sleep 5 s, list the messages, count the open lines, `assert_eq!(count, 1, ..)`.
2. The two CLI validation tests (397 and 447) and `new_activity_validates_before_connecting_to_daemon` (570) each run `new --detach --harness generic <flags> -- sleep ..`, assert failure and assert one stderr substring, five times between them.
3. `activity_notices_report_peer_transitions_once_in_order` (198) holds 30 lines of count and position assertions after its poll; `starting_peers_send_no_activity_notice_until_they_work` (281) builds a 20-line `Vec<String>` argument vector for each peer only to call `run_owned`, although every element is already a `&str` and `run` takes `&[&str]` (`main.rs:18`).
4. The file holds two notice kinds that the daemon produces separately (`daemon/notices.rs`: heartbeat and activity) and share only the fixtures in `main.rs`.

Rejected: building the `NewSession` of `daemon_new_session_activity_validation_rejects_invalid_requests` (496, 73 lines, three over the limit) with `common::new_session_request`: the builder returns a `Request`, not a `NewSession`, so setting `watch`, `activity` and `name` means destructuring the enum, which reads worse than the literal. (Its `rows` and `deliver` defaults differ too, but a rejected request never reads them.) A senior developer leaves the literal; the finding stays and is recorded as accepted (section 5). Also rejected: a `spawn_claude_fixture` helper (one call site; the fix is to call `run` with a `&str` array inside the loop).

## 2. Target shape

All helpers are private to the module that uses them; none moves to `main.rs` unless two modules call it.

`heartbeat.rs` holds the six heartbeat tests: `idle_watcher_receives_heartbeat_for_busy_peer`, `idle_watcher_skips_heartbeat_for_ready_peer`, `idle_watcher_receives_heartbeat_for_queued_idle_peer`, `held_delivery_keeps_at_most_one_heartbeat_open`, `new_heartbeat_validates_interval_and_requires_watch`, `not_ready_watcher_does_not_receive_heartbeat`.

`activity_notices.rs` holds the six activity tests: `activity_notices_report_peer_transitions_once_in_order`, `starting_peers_send_no_activity_notice_until_they_work`, `held_activity_delivery_keeps_at_most_one_open_message`, `new_activity_validates_interval_and_requires_watch`, `daemon_new_session_activity_validation_rejects_invalid_requests`, `new_activity_validates_before_connecting_to_daemon`, plus `activity_notices` (the screen splitter) and `CLAUDE_FIXTURE_SCRIPT`.

Shared by both, in `main.rs` next to `run`, `stdout`, `stderr` (two callers, one responsibility: a `new` the CLI must refuse):

```rust
/// Runs `new --detach --harness generic <flags> -- sleep 60` and asserts it fails with `expected` on stderr.
fn assert_new_rejected(home: &Path, flags: &[&str], expected: &str)
```

In `main.rs` too, for the two held-delivery tests (the `assert!(status.success())` that follows each test's first wait stays inline, before the call):

```rust
/// Lets a held session's queue settle for 5 s, then asserts `session` holds exactly one message line for which `is_notice` is true.
fn assert_one_open_message(home: &Path, session: &str, is_notice: impl Fn(&str) -> bool)
```

The predicates select the notice kind (`line.contains("heartbeat")` in the heartbeat test, `line.trim_end().ends_with("activity")` in the activity one); the held delivery is what keeps the notice open.

In `activity_notices.rs`, for the order test (its one caller; it is the named domain assertion of the test, tagged `cs-driven`, and the architect's design read reverts it if the test does not read better):

```rust
/// Asserts each of the four transition lines occurs once, idle before working per peer, a before p inside one notice, and `third` never.
fn assert_peer_transitions_once_in_order(text: &str)
```

It calls `activity_notices(text)` itself and carries the four needles as local constants it shares with the poll through module constants (`IDLE_A`, `IDLE_P`, `WORKING_A`, `WORKING_P`); the poll and the assertions both read them.

`starting_peers_send_no_activity_notice_until_they_work` calls `run(&daemon.home, &["new", "--detach", "--name", name, "--harness", "claude", "--no-channel", "--", "sh", "-c", "exec python3 -u \"$1\" \"$2\" \"$3\"", "fixture", script, delay, mode])` inside its loop, with `let script = script.to_str().unwrap();` before it; the failure text `"{name}: stderr: {}"` is kept. `run_owned` stays (other callers).

## 3. Rules

1. Every command argument, literal, sleep, deadline, poll interval and assertion is unchanged, with two permitted exceptions: `new_activity_validates_before_connecting_to_daemon` runs `sleep 1` after `--` today and `sleep 60` through `assert_new_rejected` (`plan_new` refuses before `Client::connect`, `src/commands/launch.rs:184-190`, and the argv after `--` is only stored in `NewPlan.command`); and the failure text of `assert_new_rejected` is `"{flags:?}: {stderr}"` (the loop sites print `"{value}: {stderr}"`, the single sites the stderr alone).
2. No test is added, removed or renamed; only the module path changes (`heartbeat_and_activity::x` becomes `heartbeat::x` or `activity_notices::x`).
3. A helper replaces a block only where both callers run it unchanged; a block that differs between callers (the first wait of the two held tests: `screen_contains_until(.., "heartbeat")` against `poll_until(.., 30 s, "activity")`) stays inline.
4. `main.rs` changes only the `mod` list and the two helpers of section 2.
5. No new finding anywhere (CodeScene scan of the staged tree against the base), with one case reported rather than refused: a Low Cohesion finding on `heartbeat.rs` or `activity_notices.rs` (the base has one for the old file). The developer reports it with the scan; the architect decides between a design change and accepting it, and the total finding count must still fall.

## 4. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| Findings at 164, 357, 397, 447 (Code Duplication), 198, 281, 496 (Large Method), Low Cohesion | `target/scratch/base-3j66/findings.tsv` | probed (CodeScene scan of `036118b`) |
| The two held tests share sleep 5, `messages`, filter count and `assert_eq!(count, 1, "{}", stdout)`; they differ in the predicate, the session and the first wait | `heartbeat_and_activity.rs:182-194`, `380-393` | read (architect, consultant) |
| All five `new` refusals fit `new --detach --harness generic <flags> -- sleep ..` with one stderr substring | `:400-419`, `421-442`, `449-468`, `470-491`, `574-593` | read (consultant) |
| The refusal messages come from `plan_new` before `Client::connect` | `src/commands/launch.rs:38-52`, `99-109`, `184-190` | read (consultant) |
| `run` takes `&[&str]`, so the `Vec<String>` of the starting-peers loop is unneeded | `tests/daemon_cli/main.rs:18`, `heartbeat_and_activity.rs:306-326` | read |
| `activity_notices` and `CLAUDE_FIXTURE_SCRIPT` are used only by activity tests (`:241`, `251`, `333`, `304`); no heartbeat test uses a module-level item | `heartbeat_and_activity.rs` | read (consultant) |
| Heartbeat and activity are produced by separate loops | `src/daemon/notices.rs:299`, `324` | read (consultant) |
| `common::new_session_request` returns a `Request` with rows 10 and deliver hold; the test at 496 uses rows 5 and deliver None | `tests/common/mod.rs:24-51`, `heartbeat_and_activity.rs:536,546` | read |
| Only `main.rs:153` and the debt row at `docs/verification-debt.md:76` name the module outside historical specs; CI, `scripts/` and `.semgrep` do not | `rg heartbeat_and_activity` excluding `target/` | probed (consultant) |
| 91 tests in the `daemon_cli` target, 12 of them in this file | `cargo test --test daemon_cli -- --list` | probed (architect, 91 and 12) |

## 5. Out of scope

`daemon_new_session_activity_validation_rejects_invalid_requests` stays as it is (Large Method, 73 lines, accepted with the reason in section 1). `notice_pins.rs` `setup_heartbeat_peers` (Large Method, 72 lines) shares a queued-message setup with `idle_watcher_receives_heartbeat_for_queued_idle_peer`; a follow-up spec may unify them.

## 6. Acceptance

1. `cargo test --test daemon_cli -- --list`: 91 tests, names identical to the base except the module prefix of the twelve moved tests.
2. `cargo test --test daemon_cli`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`: clean; full `cargo test` rc 0 (known flake `attach_session::client_file_prefix_reaches_attached_session`: rerun once).
3. `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out <dir> --index` on the staged tree (stage the new files, scan, `git restore --staged .`), compared with `target/scratch/base-3j66`: rule 5 holds and the total falls.
4. Tester mutation pass (scratch snapshot, bounded, each mutant isolated): production mutants, kill sets identical before and after the refactor: (a) `system_notice_blocked` guard removed in `heartbeat_digest` (`src/daemon/notices.rs:474-478`), expected killer `held_delivery_keeps_at_most_one_heartbeat_open`; (b) the same guard in `send_activity` (`:374-379`), expected `held_activity_delivery_keeps_at_most_one_open_message` (timing dependent: run twice and report each); (c) `changes.sort_by` removed (`:363`), expected the in-notice `a < p` checks of the order test (may survive: the known gap, `docs/verification-debt.md` activity-order row); (d) `!has_busy_peer ||` replaced by `false ||` (`:494`), expected `idle_watcher_skips_heartbeat_for_ready_peer`; (e) `watcher_ready &&` replaced by `true &&` (`:431`), expected `not_ready_watcher_does_not_receive_heartbeat`. Helper mutants, each named with its killing test or classified: refusal success check inverted, stderr substring dropped, `sleep 5` removed, count compared with `!= 1`, a needle swapped in the order helper, the `status.success()` after each first wait. Survivors per AGENTS.md classes; a mutant that also survives in the base is pre-existing (the tester runs those in the base snapshot too).

## Amendment 1 (architect, 2026-12-14): the refusal helper returns stderr; the two activity tests share their watcher setup

The developer reported BLOCKED: the scan of the section 2 shape adds `String Heavy Function Arguments` in `tests/daemon_cli/main.rs` (`assert_new_rejected` takes a `&Path`, a `&[&str]` and a `&str`, the same shape as the `detach_argv` finding of spec 3j64), and `starting_peers_send_no_activity_notice_until_they_work` stays a Large Method (74 lines: rustfmt puts the 16-element `&str` array on 16 lines, so replacing the `Vec<String>` did not shorten it). The architect read the scan (`compare` of `target/scratch/base-3j66` and the developer's candidate: 717 to 712, those two findings plus the accepted 73-line test as `added`) and the code and changes sections 2 and 3 as follows. The rest of the spec stands.

1. `assert_new_rejected` is replaced in `main.rs` by

```rust
/// Runs `new --detach --harness generic <flags> -- sleep 60`, asserts it fails, and returns its stderr.
fn rejected_new_stderr(home: &Path, flags: &[&str]) -> String
```

   The five call sites keep their own `assert!(stderr.contains(..), ..)` with today's literals and today's failure texts (the loop sites keep `"{value}: {}"`), so the second permitted exception of rule 1 (the failure text) is withdrawn; the first (`sleep 1` to `sleep 60`) stands. `main.rs` changes only the `mod` list, `rejected_new_stderr` and `assert_one_open_message` (rule 4). If `main.rs` still gains a finding, the developer reports it and does not add a parameter object.

2. The order test and the starting-peers test both start the same watcher `w`: `--name w --harness generic --deliver auto`, one `--watch` per peer, `--activity-working-after`, `--activity-idle-after`, command `stty -echo; printf '\033[?2004h'; cat` (`heartbeat_and_activity.rs` lines 200-218 and 283-301 at `036118b`, read: only the watched peers and the two durations differ). That is real duplication, two callers, one responsibility. In `activity_notices.rs`:

```rust
/// Starts watcher `w` (generic harness, auto delivery) that watches `watch` and reports activity after `working_after` and `idle_after`.
fn detach_activity_watcher(daemon: &StartedDaemon, watch: &[&str], working_after: Duration, idle_after: Duration)
```

   It formats each duration as `{secs}s` for the flags; the arguments the CLI receives stay `1s`, `1s` and `15s`, `1s`, `--watch p --watch a` and `--watch a --watch b` in their current order. The held-activity test starts a different watcher (`--deliver hold`, one watch, another command) and keeps its inline call.

3. The starting-peers loop keeps the inline `run(.., &[..])` the developer wrote; the method is expected to fall under 70 lines with the watcher helper. If a finding on it remains after the helper, the developer reports the line count and the architect decides between accepting it and a further change; no helper is added for the loop.

4. Claims (read): the two watcher blocks are identical apart from the watched peers and the durations (above); `Duration` is already imported in the module through `use super::*` (`main.rs:8`); the `String Heavy Function Arguments` rule counted `detach_argv` in spec 3j64 and cleared with a single slice parameter (the 3j64 record).

Acceptance additions: `main.rs` has no added finding; `starting_peers_send_no_activity_notice_until_they_work` is not an added Large Method, or the developer reports its line count; the tester adds the watcher helper's mutants (a duration formatted wrong, a `--watch` omitted, `--deliver auto` changed) to the section 6.4 helper list.

## Amendment 2 (architect, 2026-12-14): the held-activity test makes its peer transition twice inside the settle window

The tester's pass (mutant (b), the `system_notice_blocked` guard removed from `send_activity`, `src/daemon/notices.rs:374-379`) killed `held_activity_delivery_keeps_at_most_one_open_message` in one of its two candidate runs and in one of two base runs; the other runs ended on the tester's timeout or passed. The test can therefore not kill the mutant deterministically, in the base too: it is a pre-existing gap on a message-delivery path (the held watcher must keep at most one open activity notice). The owner's standing direction (relayed for specs 3j64 and 3j65) is that a feasible gap found by a mutation pass is closed in the same candidate, so this amendment closes it before the commit.

Cause (read, `notices.rs:324-372`, `send_activity`): the test's peer `p` runs `sleep 15; while :; do printf x; sleep 1; done`, so it makes ONE transition (idle to working, about 16 s) and never goes idle again. The guard only matters when a second change is ready while the first notice is still open; with one transition, the guarded and the unguarded daemon behave the same, and a kill happens only when a startup change lands as the second one.

Change (one test, `activity_notices.rs`): the peer of `held_activity_delivery_keeps_at_most_one_open_message` becomes `printf '\033[?2004h'; sleep 2; for i in 1 2 3; do printf x; sleep 1; done; sleep 60`: working after about 3 s (`--activity-working-after 1s`), then silent from about 5 s, so the idle transition (`--activity-idle-after 1s`) is ready about 6-7 s, which is after the first poll sees the open working notice (the test's 30 s poll for `activity`) and inside the 5 s settle of `assert_one_open_message`. The watcher command, flags, the first wait, the helper call and its predicate are unchanged. This is the one permitted change of a literal to rule 1.

Claims (to confirm by running): the unmutated test passes five times in a row, each timed; mutant (b) is killed three times in three runs (the failure shows two `activity` lines) in the candidate snapshot. If the peer's timing makes the first poll see both notices or none, the developer reports the observed notice times and the architect adjusts the script, not the helper.

Acceptance additions: the two runs above, reported by the developer and repeated by the tester (mutant (b) killed three of three in the candidate; the same mutant runs in the base only to say the gap pre-existed). Ledger rows for the helper survivors of the tester's REPORT are written by the architect at acceptance.

## Amendment 3 (architect, 2026-12-14): the peer script respects the 10 s quiet period

The developer ran Amendment 2's script (three runs on the mutant: all passed; one diagnostic run: one `activity` message at 17.47 s and still one at 22.68 s) and traced why, in `src/daemon/views.rs:346-369` (read by the architect): `session_working` returns `None` while a session is within `ACTIVITY_QUIET` (10 s, `src/daemon.rs:42`) of its `calm_from`, and `Some(true)` for 10 s after the last screen change. So output between 2 s and 4 s keeps `p` working until 14 s and the first notice is the working-to-idle one at about 16-17 s; no second change fits in the 5 s settle. Amendment 2's cause (one transition) stands; its script did not make a second one.

New peer command for `held_activity_delivery_keeps_at_most_one_open_message` (the developer's proposal, accepted): `printf '\033[?2004h'; sleep 2; for i in 1 2 3; do printf x; sleep 1; done; sleep 13; printf x; sleep 60`. The first notice (working to idle, about 14 s plus the 1 s idle delay and the poll) opens while `w` holds it; output at about 18 s makes `p` working again, which is ready as a second change about 19-20 s, inside the settle that starts when the poll first sees the first notice (about 17.5 s) and ends 5 s later. The guarded daemon keeps the second change pending; the unguarded one posts it, and the count becomes 2.

Acceptance as in Amendment 2 (the unmutated test passes five timed runs; mutant (b) is killed three of three). The test now takes about 25 s instead of 23 s; the tester's timing note reports the daemon_cli target time before and after. Nothing else changes.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness.

BLOCKED/amend cycles: 1 BLOCKED cycle (Amendment 1) and two owner-driven amendments (Amendments 2 and 3, the held-activity gap).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft's `docs/verification-debt.md:76` row names the old module and was not in scope; `assert_new_rejected`'s failure text dropped the loop value; `is_open` named the wrong thing (the predicates select the notice kind); `spawn_claude_fixture` was a single-caller helper and `run_owned` was not needed because every element is a `&str`; the Low Cohesion outcome was a guess; the reason for leaving the 496 table test was weak | All applied before the lock (debt row in scope, helper renamed, the spawn helper dropped, the CodeScene Low Cohesion case written as reported, not refused) |
| Draft review | consultant | The consultant cited a memory from a digest without reading it | Corrected by the consultant (m_13133); no claim relied on it |
| Implementation | developer | BLOCKED: `assert_new_rejected` (`&Path`, `&[&str]`, `&str`) adds String Heavy Function Arguments in `main.rs`, and the inline 16-element array keeps `starting_peers_send_no_activity_notice_until_they_work` a 74-line Large Method; the spec's "about 15 lines saved" was wrong, rustfmt expands the array | Amendment 1: the helper returns stderr (callers keep their asserts), and the watcher setup shared by two activity tests becomes `detach_activity_watcher`; rescan 717 to 710, none added |
| Tester pass 1 | tester | Production mutant (b) (the held-activity guard in `send_activity`, `src/daemon/notices.rs:374-379`) is killed by `held_activity_delivery_keeps_at_most_one_open_message` about half the time in the base too: its peer made one transition only | The owner (via Majel) required closing feasible gaps before a commit; Amendments 2 and 3 |
| Amendment 2 implementation | developer | The architect's script (sleep 2, three outputs) did not make a second transition: `ACTIVITY_QUIET` (10 s, `views.rs:346-369`) keeps the peer working for 10 s after any output, and the architect had not read that rule before writing the script | Developer traced it and reported; Amendment 3 (`sleep 13; printf x`); mutant killed three of three by the developer and the tester, counterfactual script mutants survive |
| Tester pass 1 | tester | Runner setup bugs (`set -u`, a local variable) cost three failed attempts before any test ran; later a BLOCKED on `ulimit -u` current+300 (the confined limit was already 315 with a user count of 25) | Tester fixed its runner; the architect adjudicated the inherited 315 limit with the pgrep guard and a 275 stop (m_13170); no evidence credited from failed setup |
| Tester pass 1 | tester | Helper survivors: refusal helper assertions and tail, settle sleep, count and predicate, first-wait status assertions, watcher durations, needle swap and `a < p` checks | Ledger rows (unobservable, no seam, gap for the durations; the order assertions are the existing debt row) |

Final checks (architect, final tree): see the acceptance commit; `--list` parity 91 identical modulo the module prefix of the twelve moved tests; CodeScene 717 to 710, none added except the accepted 72-line `daemon_new_session_activity_validation_rejects_invalid_requests` (it moves with its file); `main.rs` none added.

Change tags: `engineering` for `rejected_new_stderr`, `assert_one_open_message` and `detach_activity_watcher` (each replaces copies a senior would collapse) and the split by notice kind (the daemon produces the two notices in separate loops); `cs-driven` for `assert_peer_transitions_once_in_order` (single caller; it is the test's named domain assertion and reads better than 30 inline lines, confirmed by the architect's design read).
