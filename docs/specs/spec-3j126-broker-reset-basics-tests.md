# Spec 3j126: the broker reset-permission and reset-hold pins are named tests over shared helpers

## 0. Status

LOCKED. Context `a2amx-broker-reset-basics-3j126-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `e8e2c7f` (spec 3j125 and its push).

Scope (may edit): `tests/broker/reset_basics.rs` only (lines 1 to 252, the two tests before `exited_reset_target`, plus two private helpers added above them).

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/broker/main.rs` (`spawn_reset_target` is reused as it is), `tests/common/`, every other test and helper in `reset_basics.rs` (`exited_reset_target` and everything below it), and the other files of `tests/broker`.

Public test seams, unchanged: the real daemon (`common::start_daemon`) and its client requests (`Request::Reset`, `Request::Screen`, `Request::SendMessage`). Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j125/findings.tsv` (366 findings), four rows in `tests/broker/reset_basics.rs`: Large Method at 4 (135 lines, `reset_authorizes_controller_and_rejects_unlisted_or_self`) and at 143 (110 lines, `reset_holds_message_delivery_until_sequence_finishes`, also Complex Method cc 9 and Bumpy Road Ahead). Both bodies hand-roll a 25-line `Request::NewSession(NewSession { .. })` literal that `spawn_reset_target` (`main.rs:447`) builds already, repeat a five-line `match .. Response::Screen { lines } => lines, other => panic!` read five times, and the second test has two hand-written 100 x 20 ms polling loops. The first test also packs two behaviors (two senders denied with the screen unchanged, a listed controller resets its target) and one step that pins nothing (a controller with an empty `control_from` resetting itself, see 2.2) into one body.

Target: the first test becomes two named tests; the second keeps its name and one flow (it pins one ordering) but reads like it: `spawn_reset_target`, `screen_lines`, `wait_for_screen_text`.

Alternatives rejected: moving `screen_lines` and `wait_for_screen_text` to `main.rs` (the other `Request::Screen` sites in `tests/broker` (`agy.rs:57, 557, 609`, `sessions_and_naming.rs:139`) have different shapes, a poll inside `eventually` returning `Option`, a loop with a joined text, a request list; only this file has the identical five-line read, so the helper is private here and a later spec may widen it); a `ResetBroker` fixture (the tests use `common::start_daemon()` and one admin client, nothing worth owning); adding a `deliver` parameter to `spawn_reset_target` (5 arguments, and the probe below shows `Deliver::Auto` is accepted by the first test's flow).

## 2. Target shape

All in `tests/broker/reset_basics.rs`.

1. Two private helpers above the first test:

```rust
/// The screen lines of `session`, read through `client`.
async fn screen_lines(client: &mut Client, session: &str) -> Vec<String>
/// Polls the screen of `session` until a line contains `needle`; returns the lines.
async fn wait_for_screen_text(dir: &Path, session: &str, needle: &str) -> Vec<String>
```

   `screen_lines` is the old five-line match; `.unwrap()` is not allowed outside tests in a non-test fn, so the request error goes through `unwrap_or_else(|err| panic!("screen request: {err}"))` and a response other than `Response::Screen` panics naming it. `wait_for_screen_text` is `common::eventually` whose closure opens `Client::connect(dir)` on each try, as `exited_reset_target` does (a closure cannot borrow a captured `&mut Client` across the await: the future would escape the `FnMut` body), calls `screen_lines` on it and returns `lines.iter().any(|line| line.contains(needle)).then_some(lines)`. The old loops were 100 tries 20 ms apart (2 s); `eventually` waits 10 s and spins without sleeping, so a slow machine fails later and with its own `condition becomes true` message, not the old custom ones; a pass is unchanged. No `#[allow]`.

2. The first test is replaced by two tests, each `#[tokio::test]`, each starting `common::start_daemon()` (the same as the old `start_daemon_in(dir, Some("host-a"), Limits::default())`; the second test's address `target@host-a` relies on that host name) and a `Client::connect(dir)` admin, and ending with `daemon.shutdown().await.unwrap()`:

| # | Name | Setup | Asserts |
| --- | --- | --- | --- |
| 1 | `reset_denies_unlisted_and_unnamed_senders_without_touching_the_screen` | agents `other` (named) and one unnamed (`common::new_agent`, `Harness::Generic`, `Deliver::Hold`); target by `spawn_reset_target(&mut admin, Harness::Generic, "printf '\\033[?2004h'; cat", &[])` (its `control_from` is `controller`) | `screen_lines` before; `other` resets the target: `assert_reset_not_permitted`; screen equals before; the unnamed agent resets: the same; screen equals before |
| 2 | `reset_runs_the_sequence_for_a_listed_controller` | agent `controller` (`common::new_agent`, Generic, Hold); the same target as test 1 | the controller resets the target: `Response::Reset { steps: 1 }` |

   `assert_reset_not_permitted` (`reset_basics.rs:298-310`, same module) asserts the exact `Failed { code: "not_permitted", message: "sender is not permitted to reset this session" }`; the old test asserted only the code, so this tightens the check. All three denial cases return that one literal (`src/daemon.rs:238-241`, read). The old test created the controller, `other` and the unnamed agent in every flow; each new test creates only the agents it uses. The old target used `Deliver::Hold`; `spawn_reset_target` uses `Deliver::Auto`: probed, the old test passes with `Deliver::Auto` (claim 2), and delivery mode does not matter to the reset path (`Session::deliver()` returns Hold while resetting, `reset_gate_decision` does not read it; read). Test 1 needs no agent named `controller`: `reset_permitted` compares the sender's own name with the target's `control_from` and never looks the controller up.

   The old test's third step, the controller resetting itself, is not carried over as a test: `common::new_agent` gives that sender an empty `control_from`, so the self-reset was denied by the not-listed clause whatever the self clause did (the mutant that drops `sender_id != &target.id().0 &&` in `reset_permitted` survives it). The self rule is pinned by the existing `reset_rejects_self_even_when_listed_in_control_from` (`reset_basics.rs:349`), where the sender lists itself; the tester names it as the killer of that mutant. This is a deliberate removal of a step that pinned nothing, stated here.
3. The second test keeps its name and flow: `common::start_daemon()`, agent `controller` (`common::new_agent`, Generic, Hold; its address and token kept), `spawn_reset_target(&mut admin, Harness::Generic, "printf '\\033[?2004h'; cat", &["/clear", "/second"])`, a spawned reset task on a client made with `Client::connect_addr(sender_addr, &sender_token)`, `wait_for_screen_text(dir.path(), &target, "/clear")` (the reset has typed its first step; the old assert message `reset did not type its first step` is replaced by the helper's timeout), a message from a second `connect_addr` client sent with `send(&mut sender, "target@host-a", "during-reset", "queued")` and accepted with `recipient_hold: Some("deliver_hold")`, the reset task returning `Response::Reset { steps: 2 }`, then `wait_for_screen_text(dir.path(), &target, "queued")`. The old `assert!(screen.iter().any(.. "queued"), "queued message did not arrive after reset: {screen:?}")` is the helper's return plus a timeout.
4. Nothing else changes; `Duration`, `Limits` and `NewSession` are still used elsewhere (`use super::*` glob, no import edits). Test count 80 to 81 (one old test becomes two). No `#[allow]`, `NOSONAR` or `nosemgrep`.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | the four rows (Large Method at 4 and 143, Complex Method and Bumpy Road at 143) | `findings.tsv` | probed |
| 2 | the first test's flow passes with `Deliver::Auto` for its target (`cargo test --test broker reset_authorizes_controller`: 1 passed, checkout restored by checksum) | `reset_basics.rs:48` | probed |
| 3 | `spawn_reset_target(admin, harness, script, reset)` builds the old second test's `NewSession` exactly (argv `sh -c script`, cols 40, rows 10, no cwd/env, `reset` steps, `control_from: ["controller"]`, no watch, name `target`, `Deliver::Auto`, no team/role/remote/heartbeat/activity) | `main.rs:447-475` against `reset_basics.rs:155-177` | read |
| 4 | `assert_reset_not_permitted` pins the exact code and message, and two existing tests already call it (`reset_checks_permission_before_exited_for_unlisted_sender`, `reset_rejects_self_even_when_listed_in_control_from`) | `reset_basics.rs:298-310`, callers at 313 and 349 | read |
| 5 | the old names appear only in `tests/broker/reset_basics.rs` in history in `docs/specs/spec-3ew` and `spec-3ho`, and in this spec | `rg -n` over `docs tests src` | probed |
| 6 | the five `Request::Screen` reads in `reset_basics.rs` are the identical match (lines 61, 85, 109, 198 and 232; two assign inside a loop); the other `Request::Screen` sites in `tests/broker` differ in shape | `rg -n "Request::Screen" tests/broker` | read |
| 7 | `common::eventually` waits 10 s and panics `condition becomes true`; it does not sleep between tries | `tests/common/mod.rs:397-411` | read |
| 8 | `tests/broker` lists 80 tests | `cargo test --test broker -- --list` | probed |

## 4. Out of scope

`reset_in_flight.rs`, `reset_diagnostics.rs` and the other rows of `tests/broker` (next specs); widening `screen_lines` to the other files; the duplicate `reset_rejection`/`reset_success` helpers in `main.rs`.

## 5. Acceptance

- `cargo test --test broker` passes twice (81 tests by `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn (reset_authorizes_controller_and_rejects_unlisted_or_self)" tests` matches nothing; `rg -n "^async fn (reset_denies_unlisted_and_unnamed|reset_runs_the_sequence_for_a_listed_controller|reset_holds_message_delivery_until_sequence_finishes)" tests/broker/reset_basics.rs` finds three lines; `rg -n "Request::NewSession" tests/broker/reset_basics.rs` matches nothing.
- Whole-tree scan against `target/scratch/cand-3j125`: the four rows cleared, nothing added (a Low Cohesion row for this file appearing is a finding to read, not to hide).
- Tester pass in a scratch snapshot, hand mutants in `src/` only (none touching `foreground`, `--foreground` or `current_exe`; mutate in `src/daemon.rs:219` `reset_permitted` (Session arm true, Session arm false, drop the self clause `sender_id != &target.id().0 &&`, drop the name match), the literal at `src/daemon.rs:238-241`, the resetting branch of `Session::deliver()` (`src/session.rs:310`), the `deliver_hold` reason at the admission site `src/daemon/admission.rs:152` (not the `views.rs` copies), the step count in `src/session/reset.rs:265-277` (default step, `total` off by one, loop one step short) and the step typing in `submit_step` (`reset.rs:203`): name the test that fails for each; the self-clause mutant is expected to be killed by `reset_rejects_self_even_when_listed_in_control_from` only; run each new test alone; also run the same mutants against the old tests (`git show HEAD:tests/broker/reset_basics.rs`) and say whether any mutant killed by the old tests survives the new ones.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: `wait_for_screen_text(client: &mut Client, ..)` over `common::eventually` does not compile (the future escapes the `FnMut` closure) | signature changed to `dir: &Path`, a client per try as `exited_reset_target` does |
| draft review | consultant | F2: the old self-reset step pinned nothing (sender with empty `control_from`; mutant dropping the self clause survives it) and the proposed test 2 would repeat that | test dropped, step removal stated in the spec, existing `reset_rejects_self_even_when_listed_in_control_from` named as the pin; the tester confirmed the mutant survives the old combined test and dies in the existing one |
| draft review | consultant | F3 to F6: wrong scope end (232 vs 252), five wrong line anchors in the claims table, contradictory helper-panic wording, host-name clause for `start_daemon` | all corrected before lock |
| tester pass | tester | the first M8c probe (hold test alone) passed; the tester widened to `cargo test --test broker reset`, which killed it in three `reset_steps` tests | recorded: a focused oracle is not enough for a step-count mutant; no survivor |

Times: not measured for this spec.

Mutants: 11 hand mutants in `src/` (reset permission Session arm true and false, self clause, name match, denial literal, `Session::deliver` while resetting, admission `deliver_hold` reason, default step list, `total` off by one, loop one step short, step typing, a denied reset still typing), all killed by the new tests plus the existing suite; the same 11 against the old file: also all killed (the old combined test missed the self-clause mutant and the denial literal, which other existing tests kill). No survivors. Each new test passes alone twice.

CodeScene: 366 to 362 (Large Method at `reset_basics.rs:4` and `143`, Complex Method and Bumpy Road Ahead at 143 cleared; nothing added). Tags: `engineering` (three duplicated 25-line literals and five identical reads removed in favor of the existing `spawn_reset_target` and two named helpers; two behaviors named; a no-op step removed with its reason stated).
