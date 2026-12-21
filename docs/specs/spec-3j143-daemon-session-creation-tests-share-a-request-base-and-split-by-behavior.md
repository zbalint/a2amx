# Spec 3j143: the daemon session-creation tests share one request base and one refusal helper, and the 196-, 220- and 89-line tests are split by behavior

## 0. Status

LOCKED. Context `a2amx-daemon-session-creation-3j143-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `41c657c`. Scan baseline: `target/scratch/cand-3j142` (316 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/daemon/main.rs` (two helpers, `create` rebuilt on them), `tests/daemon/session_creation.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), every other file in `tests/daemon/` (`attach_streams.rs`, `confine.rs`, `status_reporting.rs`, `own_name_precedence.rs`, `serve_dispatch_pins.rs` still build `NewSession` literals; a later spec can adopt `new_session`), `tests/common/`.

Public test seams, unchanged: the daemon over `Client` (`NewSession`, `Confine`, `List`, `Kill`, `attach`, `bridge`). Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j142/findings.tsv`, `tests/daemon/session_creation.rs`: Large Method `:4` (196 lines), `:305` (220 lines, also Complex Method cc 15), `:542` (89 lines), plus the file-level Overall Function Size and Low Cohesion rows at `:1`.

The cause is one shape repeated: a 17-field `NewSession` literal written out in nine places (`:166, 213, 551, 612, 644, 662, 706, 772` and the base closure `:314`), thirteen `if let Request::NewSession(NewSession { .. }) = &mut x` mutations between `:335` and `:528`, and a ten-element tuple table that spells every field of every row. Two named helpers in `tests/daemon/main.rs` and two in `session_creation.rs` carry it:

```rust
// tests/daemon/main.rs
/// A generic 40x5 session request with no name, cwd, env, reset, watch or team; callers override
/// fields with struct update (`NewSession { cols: 0, ..generic_session(&["cat"]) }`).
fn generic_session(argv: &[&str]) -> NewSession

/// Creates `session` and returns its id; any other response fails the test with it.
async fn create_session(client: &mut Client, session: NewSession) -> String
```

`create(client, argv, env)` (34 call lines in `tests/daemon`) keeps its signature and becomes `create_session(client, NewSession { env, ..generic_session(argv) }).await`. The values of `generic_session` are exactly the literal `create` has today (`cols: 40, rows: 5, deliver: None, harness: Generic`, the rest empty). The name is not `new_session` because `common::new_session(name, argv)` (rows 10, `deliver: Some(Hold)`) is already in scope in this binary through `mod common`, and two builders with one name and different defaults would trap the later spec that adopts the base in the sibling files.

```rust
// tests/daemon/session_creation.rs
/// The daemon refuses `session` with exactly `expected`.
async fn assert_new_session_refused(client: &mut Client, session: NewSession, expected: &str)

/// Each row edits a fresh `base()` request and the daemon refuses the result with the row's text.
async fn assert_edits_refused(
    client: &mut Client,
    base: impl Fn() -> NewSession,
    rows: &[(fn(&mut NewSession), &str)],
)

const NEEDS_COMMAND_AND_SIZE: &str = "command and nonzero dimensions are required";
fn empty_activity() -> Option<ActivityWatch>  // ActivityWatch { working_after: None, idle_after: None }
fn bad_team() -> TeamScope                    // TeamScope { private: true, ..common::team_scope("Bad_Team") }
```

`assert_new_session_refused` sends `Request::NewSession(session)` and asserts `Response::Error { message: expected.into() }` (the failure message prints `expected`, replacing the old `"{name}"` label that every row shared); `assert_edits_refused` builds each request with `base()`, applies the row's edit and calls it. Rows are non-capturing closures (`|s| s.cols = 0`) so they coerce to `fn(&mut NewSession)`; this is why `empty_activity` and `bad_team` are functions (a capturing closure cannot be a `fn` row). `common::team_scope` is the existing builder (`private: false`, empty allow and agents; the old literal set `private: true`, empty allow and agents).

Rustfmt puts every struct literal of more than one short field on its own lines, so the old shape (13 rows as struct updates) would still be about 100 lines; the closure rows measure about 3 lines each (4 to 6 with two edits). The consultant's probe of struct rows and the architect's probe of closure rows (`target/scratch/3j143/probe*.rs`, formatted with the repo's `rustfmt`) are the basis of the counts below; the developer reports counts from the formatted files.

The file's tests after the change (fifteen; eight today):

1. **`new_session_refuses_an_invalid_request_shape`**: base `worker()` = `NewSession { name: Some("worker".into()), ..generic_session(&["cat"]) }` (the old rows all carried the name `worker`; two texts quote it). Rows, with the old texts: `argv.clear()`, `cols = 0`, `rows = 0` (each `NEEDS_COMMAND_AND_SIZE`); `reset = ["clear"]` gives `reset step 1 must start with '/'`; `role = Some("")` gives `role must not be empty`.
2. **`new_session_refuses_bad_names_watch_lists_and_heartbeats`**, same base: `control_from = ["Bad_Name"]` gives `control_from entry "Bad_Name": invalid name "Bad_Name": expected [a-z0-9][a-z0-9-]{0,62}`; `watch = ["Bad_Name"]` gives the same text with `watch entry`; `watch = ["worker"]` gives `session worker watches itself`; `watch = ["peer"]` with `heartbeat = Some(0)` gives `invalid heartbeat "0s": expected a number followed by s, m or h, from 1s to 24h`; `heartbeat = Some(1)` (no watch) gives `session worker: heartbeat needs a non-empty watch`; `name = Some("Bad_Name")` gives `invalid name "Bad_Name": expected [a-z0-9][a-z0-9-]{0,62}`.
3. **`new_session_reports_the_command_or_control_from_error_before_a_later_one`**, same base: empty argv with `control_from = ["Bad_Name"]` gives `NEEDS_COMMAND_AND_SIZE`; `control_from = ["Bad_Name"]` with `watch = ["worker"]` gives the control_from text (the old precedence rows 12 and 13 of the `:4` table).
4. **`a_refused_new_session_does_not_consume_a_session_number`**: fresh daemon, `assert_new_session_refused` of `NewSession { cols: 0, ..generic_session(&["cat"]) }` (the old `:334-344` used the sleep base, which a zero-width request never reaches), then `create(&["cat"])` returns `"s1"`.
5. **`new_session_input_checks_are_refused_in_a_fixed_order`**: base `generic_session(&["sh", "-c", "sleep 30"])` (unnamed, as the old `base_request`), rows in the old order: empty argv with `reset = ["bad"]` gives `NEEDS_COMMAND_AND_SIZE`; `reset = ["bad"]` with `control_from = ["Bad_Name"]` gives the reset text; `watch = ["Bad_Name"]` with `heartbeat = Some(0)` gives the watch-entry text; `heartbeat = Some(0)` gives the invalid-heartbeat text; `heartbeat = Some(10)` with `empty_activity()` gives `session unnamed: heartbeat needs a non-empty watch`.
6. **`new_session_activity_team_role_and_remote_checks_are_refused_in_a_fixed_order`**, same base: `empty_activity()` with `bad_team()` gives `session unnamed: activity needs a non-empty watch`; `bad_team()` with `role = Some("")` gives `team: invalid name "Bad_Team": expected [a-z0-9][a-z0-9-]{0,62}`; `role = Some("")` with `remote = Some(RemoteMode::Both)` gives `role must not be empty`.
7. **`confinement_without_cwd_is_refused_even_when_the_team_scope_conflicts_with_a_running_team`**: `create_session` of `NewSession { name: Some("worker".into()), team: Some(TeamScope { private: true, ..common::team_scope("alpha") }), ..generic_session(&["sh", "-c", "sleep 30"]) }`, then `Request::Confine { confine: ConfineRequest::default(), request: Box::new(Request::NewSession(<name "other", team alpha private: false>)) }` through `client.request` (the helper does not wrap in `Confine`) answers `Error { message: "confinement requires an explicit cwd" }`. What it pins: admission (the cwd check, `session_request.rs:82-88`, called from `launch.rs:240`) runs before the registry check that would report the team conflict (`launch.rs:255, 317-323`).
8. **`an_exited_session_keeps_its_name_in_use`**: `create_session` of name `done`, argv `true`; the old `common::eventually` probe (a fresh client lists until `done` has an exit code); then `assert_new_session_refused` of `NewSession { name: Some("done".into()), ..generic_session(&["sh", "-c", "sleep 30"]) }` with `session name done is already in use`. The registry refuses a name held by any registered session, running or exited (`launch.rs:311-332`), so the wait for the exit is what makes the test about *exited* sessions but nothing observable pins it (mutation plan).
9. **`failed_spawns_and_zero_sizes_leave_no_sessions`** (under the 70-line threshold today): its four-row table builds `NewSession { argv, cols, rows, ..generic_session(&[]) }` instead of the literal.
10. **`ids_are_numerically_ordered_and_not_reused_after_kill`**: unchanged.
11. **`generic_session_with_channel_env_refuses_the_bridge`** and 12. **`codex_session_strips_no_authorize_peers_from_the_app_server_env`**: the two halves of the old `:542` test, each with its own daemon: the first (token file, `A2AMX_CLAUDE_CHANNEL=1`, name `generic-channel`, `bridge()` answers `session is not an omp session`), the second (stub script recording `A2AMX_NO_AUTHORIZE_PEERS`, `Harness::Codex`, name `codex-env-strip`, `cwd` the temp dir, the recorded value is `ABSENT`). Both use struct update; the first uses `create_session`, the second keeps the old `let _codex_resp = client.request(..).await.unwrap();` (Amendment 1).
13. **`concurrent_new_session_with_one_name_creates_exactly_one`**: the two identical literals become one `let request = || Request::NewSession(NewSession { name: Some("concurrent-name".into()), ..generic_session(&["sleep", "60"]) });` called twice.
14. **`cwd_environment_and_argument_boundaries_reach_the_child`** and 15. **`a_descriptor_without_close_on_exec_is_not_passed_to_a_session`**: struct update over `generic_session` (`cols: 100`, `cwd`, `env`; 80x24 and `cwd`); both use `create_session` (the old `let Response::Created { .. } = result else { panic! }`).

What the split loses: the old `:305` test shared one daemon across its steps, so the running `worker` and the exited `done` existed while the other rows ran; no row depended on them except those now in tests 7 and 8. The session-number claim (`s1` after one refusal) is unchanged; the old test never asserted another id after later refusals. The old test names `new_session_validation_messages_and_precedence`, `failed_validation_does_not_burn_session_number_and_precedence_is_exact` and `generic_session_with_channel_env_refuses_bridge_and_codex_strips_no_authorize_env` go.

Tag: `engineering` (one request base replaces nine literals and thirteen in-place mutations; named helpers replace the build-send-assert block; each test is named for the behavior it pins and measures well under 70 lines).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `session_creation.rs:4` (196), `:305` (220, cc 15), `:542` (89); file-level `:1` rows | `target/scratch/cand-3j142/findings.tsv` | probed |
| Eight tests in the file today, 72 in the binary; 79 after (fifteen in the file) | `cargo test --test daemon -- --list` | probed (72) |
| `create` literal values: `cols: 40, rows: 5, deliver: None, harness: Generic`, rest empty | `tests/daemon/main.rs:21-45` | read |
| `create` has 34 call lines in `tests/daemon` | `rg "\bcreate\(" tests/daemon` | probed by the consultant |
| `common::new_session` differs (`rows: 10`, `deliver: Some(Hold)`) | `tests/common/mod.rs:30-48` | read |
| `common::team_scope(name)` is `private: false` with empty allow/agents | `tests/common/mod.rs:209-216` | read |
| Check order in the daemon: command and size, name, reset, control_from, watch (with self-watch), heartbeat interval, heartbeat-needs-watch, activity, team, role, remote, confinement cwd | `src/daemon/session_request.rs:39-119` | read by the consultant; the test rows cover every adjacent pair except name before the rest (mutation plan) |
| `Bad_Team` fails the name check before the privacy check | `src/daemon/session_request.rs:140-146` | read |
| Admission (cwd check) runs before the registry check (team conflict, name in use) | `src/daemon/launch.rs:240` before `:255, 311-332`; `session_request.rs:82-88` | read by the consultant |
| Rustfmt expands multi-field struct literals vertically; a one-edit closure row is one to three lines | probe files in `target/scratch/3j143/` | probed (consultant for structs, architect for closures) |
| Other `tests/daemon` files with `NewSession` literals: `attach_streams.rs:492`, `confine.rs:6, 41, 79`, `status_reporting.rs:56, 425, 595`, `serve_dispatch_pins.rs:75`, plus the mutations in `own_name_precedence.rs` | `rg -n "NewSession \{" tests/daemon` | probed; out of scope |

## 3. Out of scope

- The other `tests/daemon` files (they keep their literals; adopting `generic_session` there is a later spec), `tests/common`, `src/`.
- Changing what any request returns; reordering the validation rows; adding a precedence row for the name check (new coverage, a verification-debt entry instead).

## 4. Acceptance

- `cargo test --test daemon -- --list`: 72 before, 79 after; the three old names gone, the new names present.
- `cargo test --test daemon`: all pass, twice in a row.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions.
- The architect's whole-tree scan: the three Large Method rows and the Complex Method row are gone and none is added; if `session_creation.rs:1` Low Cohesion remains, the architect records a row in `docs/cs-false-positive-candidates.md`.
- Mutation pass (tester, scratch snapshot): `generic_session` field values (cols 40, rows 5, harness Generic) changed; each expected text altered by one character (killed); `assert_new_session_refused` asserting `Created` (killed); `assert_edits_refused` skipping the edit (killed by every row whose base is valid); `create_session` accepting `Error` (unobservable unless a caller refuses through it; classify); product-side, in `src/daemon/session_request.rs` only (never a re-exec path): control_from after watch, heartbeat check after activity, team after role (killed by tests 3, 5, 6) and `launch.rs` calling the registry check before admission (killed by test 7, whose conflict makes the team error visible); expected survivors, classified up front: the `done` wait removed (the registry refuses running sessions too: no observable difference, `unobservable`), `alpha` private flipped in test 7 (`equivalent`: the cwd error wins either way), and the name check moved after another check (a `gap`: no row combines a bad name with another failure; the architect adds a `docs/verification-debt.md` row, a pure refactor does not add coverage).
- Developer evidence: the non-blank line count of each new or changed test, from signature to closing brace, taken from the rustfmt-formatted files, and `cargo test --test daemon -- --list` before and after.

## Amendment 1

Found by the developer (BLOCKED, 2026-12-21): §1 item 12 said the codex test should use `create_session` because a refusal "would have timed the `eventually` out anyway". That was wrong. The stub script exits 0 at once, so the daemon answers `Response::Error` ("the Codex app-server exited at startup (exit status: 0); last error: No such file or directory (os error 2)", `src/codex/launch.rs:193`) and the old test ignored that answer on purpose-by-accident, then read the recorded environment file. `create_session` panics on it. Decision: test 12 (`codex_session_strips_no_authorize_peers_from_the_app_server_env`) keeps the old ignored answer (`let _codex_resp = client.request(Request::NewSession(NewSession { .. })).await.unwrap();`) with struct update over `generic_session`; only test 11 uses `create_session`. Nothing else changes. The claims table gains: the codex stub's session request answers `Error` at startup (read: `src/codex/launch.rs:193`; probed by the developer's run).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Tests 1 and 3 stayed Large Method as drafted: rustfmt expands every multi-field struct row, so the hand counts (55 and about 50) were really about 107 and 88 | Rows became non-capturing closures (`fn(&mut NewSession)`) behind `assert_edits_refused`, and the two big tests became five; the architect probed the closure shape with `rustfmt` and `rustc` before the lock |
| Draft review | consultant | The `done`-wait and the `alpha` private-flip mutants were mis-predicted (both survive: the registry refuses running names too; the cwd refusal wins either way); the name-check-order mutant had no killing row; check-order line anchors wrong; `create` has 34 call lines, not 28; `NEEDS_COMMAND_AND_SIZE` count wrong; `new_session` clashes with `common::new_session` | Mutation plan reclassified up front (unobservable, equivalent, gap), claims table corrected, the base renamed `generic_session` |
| Implementation | developer (Gemini Helium) | BLOCKED: §1 item 12 told the codex-env test to use `create_session`, which panics because the stub exits 0 and the daemon answers `Error` at startup (`src/codex/launch.rs:193`) | Architect error (an unprobed claim that a refusal would have timed the wait out): Amendment 1 keeps the ignored answer. Developer also fixed `clippy::type_complexity` with a `SessionEdit` alias, no suppression |
| Tester pass | tester (gpt-5.6-luna) | None in the diff: 50 mutants, 43 killed, 7 survivors (see below); one malformed name mutation not credited and replaced | Survivors classified; name-order gap entered in `docs/verification-debt.md` |

Times: not measured for this spec.

Mutants (tester, 50 valid, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): 43 killed, including the four product-side ones (control_from after watch, heartbeat-needs-watch after activity, team after role, registry check before admission). Survivors: `generic_session` cols 40 to 41, rows 5 to 6 and `deliver` None to `Some(Auto)` (gap, per the tester's correction m_14855: `List` exposes `cols`, `rows`, `held` and `harness`, so a test could assert the defaults; the `session_creation` tests do not, and the tester's kills were judged under that filter only; the old literal had the same defaults; ledger row), `create_session` accepting `Error` (unobservable: every caller expects `Created`), the exited-session wait removed (unobservable: the registry refuses running names too), `alpha` private flipped (equivalent), name check moved after reset (gap, ledger row). The `failed_spawns` rows still assert only `Response::Error { .. }`, as before.

CodeScene: 316 to 311; Large Method x3, Complex Method and file-level Overall Function Size on `session_creation.rs` cleared, none added; `session_creation.rs:1` Low Cohesion remains and is recorded as false-positive candidate row 25. The file shrank from 818 to 595 lines; the longest new test is 44 non-blank lines (developer's formatted counts), the longest in the file 57 (`failed_spawns_and_zero_sizes_leave_no_sessions`, unchanged in shape). Tags: `engineering`: nine literals and thirteen in-place mutations collapse into one base and two named helpers; each test is named for the behavior it pins. Design read: `SessionEdit` is a type alias with one use, added for clippy's `type_complexity` and it reads better than the raw `fn` type in the signature; `worker`, `empty_activity` and `bad_team` have two or more callers; no pass-through helper.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions. Developer note: `attach_streams::output_drains_when_the_attached_client_never_reads` timed out once in a loaded run of the daemon binary and passed in four later runs plus the architect's full run; it is untouched and recorded here as a flake observation, not investigated.
