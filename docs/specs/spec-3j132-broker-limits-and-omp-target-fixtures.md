# Spec 3j132: the broker limit tests and the OMP reset-diagnostic tests share one fixture each instead of re-spelling their rig

## 0. Status

LOCKED. Context `a2amx-broker-fixtures-3j132-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a0a0739` (spec 3j131). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/broker/limits_and_lifecycle.rs` and `tests/broker/reset_diagnostics.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/broker/main.rs` (`omp_reset_target` and `omp_reset_target_bridge` stay as they are), `reset_in_flight.rs`, `reset_stale_draft.rs`, every other test in the two files, `pending_limit_and_content_errors` (different limits, two sessions), `reset_diagnostic_native_bridge_refused` (uses `omp_reset_target_bridge`, no hello).

Public test seams, unchanged: the real daemon, `Request::NewSession`, `send`, `Request::Reset`, the OMP bridge frames. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j131/findings.tsv` (348 findings), four Code Duplication rows: `limits_and_lifecycle.rs:226` and `:253`, `reset_diagnostics.rs:221` and `:235`. One cause in each file: the rig a test needs is spelled out by hand and the two tests that carry the row share it.

- `limits_and_lifecycle.rs`: `stored_limit_and_rate_limit_are_independent` (`:225`) and `rate_limit_does_not_cross_sender_sessions` (`:252`) both build `start_with_limits(Limits { max_pending_per_recipient: 100, rate_per_minute, max_stored_messages, ..Limits::default() })`, then the same three `hold_session` calls (`sender`, `other`, `recipient`). They differ in two numbers (`rate_per_minute` 100 or 2, `max_stored_messages` 2 or 100) and in what they then send.
- `reset_diagnostics.rs`: the six tests that call `omp_reset_target` (`:71`, `:100`, `:164`, `:209`, `:221`, `:235`) each spell tempdir, daemon, admin and the call; the three draft tests (`:209`, `:221`, `:235`) then share a second prefix, `send_native_state(&mut bridge, NativeFlags::IDLE_DRAFT)` and the `"native draft=true"` rejection. `HeldClaudeDraft` in the same file is the precedent: a struct for a rig the tests share, with `held.daemon.shutdown()` at the end.

Target (a hand count, to be confirmed by the scan): the four rows cleared. The riskiest rows are `limits_and_lifecycle.rs:226/253`: after the change both bodies are short but still share two `send_held` lines and a parallel `assert_eq!` block that differs in `"queue_full"` versus `"rate_limited"`. If a duplication row remains on these tests it is read and recorded as parallel on purpose; no helper beyond the two below is added to clear it, and a `String Heavy Function Arguments` or argument-count row on a new helper is recorded, not contorted away (3j131 precedent).

Alternatives rejected: a table of two limit sets driving one test (the two tests pin different behaviors; AGENTS.md: no rows added to tests); an `OmpTarget::finish(self)` (test 164 moves the bridge out with `drop(bridge)`, which a consuming `finish` would reject as a partial move; the tests end with `t.daemon.shutdown()` like `HeldClaudeDraft`); moving `omp_reset_target` callers in `reset_in_flight.rs` and `reset_stale_draft.rs` onto the new fixture (no finding there, a later spec if wanted).

## 2. Target shape

2.1 `tests/broker/limits_and_lifecycle.rs`: after `start_with_limits`, one struct and one constructor.

```rust
/// A daemon where `sender` and `other` (separate rate windows) can both send to `recipient`,
/// every session holding delivery; only the two limits under test vary.
struct TwoSenders {
    sender: Client,
    other: Client,
    _recipient: Client,
    _admin: Client,
    daemon: Daemon,
    // Declared last so fields drop in order and the temp dir outlives daemon and clients on panic.
    _dir: TempDir,
}

async fn two_senders(rate_per_minute: u32, max_stored_messages: u32) -> TwoSenders
```

Body: `start_with_limits(Limits { max_pending_per_recipient: 100, rate_per_minute, max_stored_messages, ..Limits::default() })`, then `hold_session` three times in the old order (`sender`, `other`, `recipient`, same names). `_dir` is a field only to outlive the daemon (the tests read nothing from it, and clippy's dead-code lint requires the underscore).

The two tests become: `let mut rig = two_senders(100, 2).await;` / `two_senders(2, 100)`, then their old bodies with `rig.sender`, `rig.other`, and end with `rig.daemon.shutdown().await.unwrap();`. Every send, id (`m_1`..), assertion and comment stays. The comment "The other sender has a separate rate window, but the shared stored limit applies." stays in the first test.

2.2 `tests/broker/reset_diagnostics.rs`: after `HeldClaudeDraft`'s helpers, one struct and two constructors.

```rust
/// A live OMP target whose extension bridge has said hello; `reset` controls it.
struct OmpTarget {
    reset: ResetController,
    bridge: BridgeLink,
    target_token: String,
    _admin: Client,
    daemon: Daemon,
    // Declared last so fields drop in order and the temp dir outlives daemon and client on panic.
    dir: TempDir,
}

impl OmpTarget {
    async fn start() -> Self
    /// The extension reports an idle composer draft, and reset is refused for it.
    async fn start_with_native_draft() -> Self
}
```

`start`: tempdir, `common::start_daemon_in(dir.path(), Some("host-a"), Limits::default())`, `Client::connect`, `omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0])`: the old six lines, unchanged. `start_with_native_draft`: `start`, then `send_native_state(&mut t.bridge, NativeFlags::IDLE_DRAFT)` and `t.reset.rejection("draft_present", "native draft=true").await`.

Conversions (all other lines keep their text, `bridge`/`reset`/`dir` become `t.bridge`/`t.reset`/`t.dir`; `target_token` is read only by test 164):

- `reset_diagnostic_busy_names_native_flags_and_idle_for`, `reset_diagnostic_extension_queue_tracks_state_and_reconnect`, `reset_diagnostic_native_timing_survives_reconnect`: `let mut t = OmpTarget::start().await;`. Test 164's `drop(bridge)` becomes `drop(t.bridge)`, its `daemon.addrs()[0]` becomes `t.daemon.addrs()[0]`, its `&target_token` becomes `&t.target_token`.
- `reset_diagnostic_draft_names_native_flag`: `let mut t = OmpTarget::start().await;` and keeps its own `send_native_state(&mut t.bridge, NativeFlags::IDLE_DRAFT)` and `t.reset.rejection("draft_present", "native draft=true")`, because those two lines are the behavior the test names (claim 6); it does not use `start_with_native_draft`.
- `reset_diagnostic_hold_names_human_draft`: `let t = OmpTarget::start_with_native_draft().await;` (it never takes `&mut t`: it reads `t.dir`, `t.reset` and moves the daemon out at shutdown, so `let mut` would be an `unused_mut` warning); `reset_stale_omp_draft_hold_clears_after_margin`: `let mut t = OmpTarget::start_with_native_draft().await;` (it takes `&mut t.bridge`). Both then keep their old remaining lines. For every converted test the binding is `let mut` only if the body takes `&mut` of a field (`t.bridge`, `rig.sender`, `rig.other`); the developer checks each with clippy.
- Each test ends with `t.daemon.shutdown().await.unwrap();`.

Order change to note: sessions, daemon and clients are created in the old order; only the drop order of the clients after the test's own `daemon.shutdown()` changes (struct fields drop in declaration order, the old locals in reverse). Nothing depends on it, and on a panic the daemon still drops before the temp dir.

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | CodeScene rows: `limits_and_lifecycle.rs` 226, 253; `reset_diagnostics.rs` 221, 235 | `target/scratch/cand-3j131/findings.tsv` lines 93-96 | read |
| 2 | the two limits tests differ only in `rate_per_minute` (100 / 2), `max_stored_messages` (2 / 100) and the sends | `limits_and_lifecycle.rs:225-266` | read |
| 3 | `omp_reset_target(` has 10 calls in 3 files (plus its definition in `main.rs:426`); six are in `reset_diagnostics.rs` and are converted, `reset_in_flight.rs` (2) and `reset_stale_draft.rs` (2) stay | `rg -n "omp_reset_target\(" tests` | probed |
| 4 | `reset_diagnostics.rs` and `limits_and_lifecycle.rs` already import `Daemon` and `TempDir` | `reset_diagnostics.rs:2-3`, `limits_and_lifecycle.rs:3,5` | read |
| 5 | `Limits.rate_per_minute` and `max_stored_messages` are `u32` | `src/messaging.rs:155-167` | read |
| 6 | the three draft tests at `:209/:221/:235` share the lines `send_native_state(.., IDLE_DRAFT)` + `rejection("draft_present", "native draft=true")`; test 209 contains nothing else, so converting it to `start_with_native_draft` would leave a test with no assertion of its own | `reset_diagnostics.rs:208-248` | read |
| 7 | `tests/broker` lists 84 tests, the change keeps 84 | `cargo test --test broker -- --list` | probed |

`start_with_native_draft` therefore has two callers (`:221`, `:235`); the third draft test, `:209`, is the one that pins the rejection and keeps it inline.

## 4. Out of scope

`omp_reset_target` and `omp_reset_target_bridge` in `main.rs`, the OMP callers in `reset_in_flight.rs` and `reset_stale_draft.rs`, `pending_limit_and_content_errors`, `HeldClaudeDraft` and the Claude draft helpers, the `sleep` timings, any change to message ids, session names or the limits' values.

## 5. Acceptance

- `cargo test --test broker` passes twice (84 tests, names unchanged); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -c "omp_reset_target\(" tests/broker/reset_diagnostics.rs` is 1 (`omp_reset_target_bridge(` does not match the pattern) (the call inside `OmpTarget::start`); `rg -c "start_with_limits\(" tests/broker/limits_and_lifecycle.rs` is 3 (the definition, `pending_limit_and_content_errors`, and `two_senders`).
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j131`: the four rows cleared, nothing added; a remaining or added row is read and recorded.
- Tester pass in a scratch snapshot: mutants in `src/` for these behaviors, each run on the old and the new test files: the per-sender rate window key (`src/daemon/admission.rs:200-205`, a constant key) and the rate check (`:225`, `insert_message_rate_limited`), killed by `rate_limit_does_not_cross_sender_sessions`; the stored-message limit (`src/store.rs:503`, `stored_count >= max_stored_messages`), killed by `stored_limit_and_rate_limit_are_independent`; in `src/session/reset.rs` the `native draft=true`, `native busy: idle=... in_flight=...` and `native bridge not connected` results, and the `ext_` suffix rule; the human-draft margin (`human_draft_is_quiet`, `STALE_DRAFT_MARGIN`); test-helper mutants: `two_senders` swaps the two numbers (killed by both tests), or creates `other` under the name `sender`; dropping `max_pending_per_recipient: 100` is expected equivalent (the default is 50, `src/messaging.rs:172`, and the tests send at most 3); `OmpTarget::start_with_native_draft` skips the `IDLE_DRAFT` state. Name the killers or classify each survivor. Each converted test passes alone twice. The tester uses `ulimit -S -u` only (never plain `ulimit -u`), deletes only paths it created, and leaves the owner's `AGENTS.md` alone.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor active).

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | `TwoSenders.dir` is never read, so clippy `-D warnings` would fail on dead code | field named `_dir`, spec says why |
| draft review | consultant | `reset_diagnostic_hold_names_human_draft` converted with `let mut t` would be an `unused_mut` warning | spec binds `let t` there and says the rule per test |
| draft review | consultant | the "order change: none" sentence was false (clients' drop order after shutdown changes, harmlessly) | reworded |
| draft review | consultant | claim 3 said 4 files (it counted the definition); src anchors were unnamed and the stored limit lives in `store.rs`, not `admission.rs`; the `max_pending_per_recipient` mutant is equivalent | claim, anchors and the equivalent mutant corrected in the spec |
| draft | architect | claim 6 (found while drafting): test 209 holds only the two lines the new constructor would take, so converting it would leave a test with no assertion of its own | 209 keeps its inline pin, `start_with_native_draft` has two callers |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, `ulimit -S -u`, all isolated): 23 run, 22 killed, 1 equivalent survivor. Killed on both old and new test files: per-sender rate window key, rate check, stored limit (`store.rs`), native draft branch, native busy text, native bridge not connected text, `ext_` suffix, `human_draft_is_quiet`, `STALE_DRAFT_MARGIN`. Helper mutants on the new fixtures: `two_senders` swapped numbers and duplicate `other` name (both limits tests fail), `start_with_native_draft` without `IDLE_DRAFT`, `OmpTarget::start` without the bridge hello. Survivor: dropping `max_pending_per_recipient: 100` (equivalent: the default is 50, the tests send at most 3).

CodeScene (whole tree, `scripts/codescene-count.sh`): 348 to 344. `limits_and_lifecycle.rs` Code Duplication 2 to 0, `reset_diagnostics.rs` Code Duplication 2 to 0, nothing added. Tags: both fixtures `engineering` (six tests lose the same five setup lines, two tests lose the same limits and sessions block); `start_with_native_draft` has two callers and names a precondition.

Fresh checks (architect): `cargo fmt --check`, `git diff --check`, `cargo clippy --all-targets -- -D warnings` clean; no new suppressions; full `cargo test` exit 0, 75 `test result: ok`, 0 failed.
