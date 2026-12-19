# Spec 3j128: the broker native-reset tests ask the daemon to reset through one `ResetController`

## 0. Status

LOCKED. Context `a2amx-broker-reset-controller-3j128-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `e2beb7c` (spec 3j127).

Scope (may edit): `tests/broker/main.rs` (`omp_reset_target_bridge`, `omp_reset_target`, `reset_rejection`, `reset_success`, and the new `ResetController`), `tests/broker/reset_diagnostics.rs`, `tests/broker/reset_in_flight.rs`, `tests/broker/reset_stale_draft.rs` (only the destructuring and use of what `omp_reset_target` returns).

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/common/`, `agy.rs`, every other helper in `main.rs` (`session` at 57 with five arguments, `reset_rejection_admin` and `reset_success_admin`, `spawn_reset_target`, the Claude helpers), every other test.

Public test seams, unchanged: the real daemon, the bridge link, `Request::Reset` over a controller's authenticated client. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j127/findings.tsv` (356 findings): `tests/broker/main.rs:383` Excess Number of Function Arguments (5) on `reset_rejection(address, token, target, expected_code, source)`. The five arguments are two groups that always travel together: who asks (`address`, `token` of the controller session) and what is asked (`target`), then the expectation (`expected_code`, `source`). Every one of the 17 calls (15 `reset_rejection`, 2 `reset_success`) repeats the first three from a five-element tuple that `omp_reset_target` returns (`(target, bridge, controller_address, controller_token, target_token)`), and a rustfmt-expanded call is 7 lines (one is 2) (spec 3j127 showed that the length of these calls is what keeps `reset_diagnostic_native_timing_survives_reconnect` at 59 lines and the two OMP-draft tests duplicated).

Target: a small named type for the controller's side of a reset, with the rejection and success checks as its methods; the five-tuple shrinks to three elements. The two methods keep the old bodies (a `common::eventually` over a fresh `Client::connect_addr`, so a reconnecting controller keeps working).

Alternatives rejected: methods on one struct holding the bridge as well (`drop(bridge)` in the reconnect test moves a field out, which forbids calling `&self` methods of the whole struct; a plain named return struct with a `controller` field would still allow `setup.controller.rejection(..)`, but it is a type whose only use is being destructured, and a three-tuple destructures in one line like today's code); changing `reset_rejection_admin`/`reset_success_admin` (they connect as admin and take `home`, different shape, not flagged); moving the methods into `tests/common` (broker-only).

## 2. Target shape

All in `tests/broker/main.rs` unless said.

1. The controller type and its two checks:

```rust
/// The controller session of an OMP reset target: the credentials it asks with, and the session it asks about.
struct ResetController { address: SocketAddr, token: String, target: String }

impl ResetController {
    /// Polls `Request::Reset` until it fails with `expected_code` and a message containing `source`; returns the message.
    async fn rejection(&self, expected_code: &str, source: &str) -> String
    /// Polls `Request::Reset` until it succeeds; returns the number of steps.
    async fn success(&self) -> u32
    /// A fresh authenticated client of the controller session.
    async fn client(&self) -> Client
}
```

   `rejection` and `success` are the bodies of the free `reset_rejection` and `reset_success` (inside the closures `self.target.clone()` replaces `target.to_owned()`), which are deleted (the free functions have no other callers once the tests are converted). `client` is `Client::connect_addr(self.address, &self.token).await.unwrap()`.
2. `omp_reset_target_bridge` and `omp_reset_target` return `(ResetController, BridgeLink, String)`: the controller (its `target` is the session name that used to be the first tuple element), the bridge, and the target session's own token (the last tuple element, unchanged).
3. Every call site is converted. The local variable holding the `ResetController` is named `reset` (not `controller`: three sites already bind a `Client` called `controller`, `reset_diagnostics.rs:351`, `reset_stale_draft.rs:129` and `:279`, and a shadowing would make `controller.target` a field of `Client`; those `Client` locals keep their name, they are now `let mut controller = reset.client().await;`). Conversions:
   - `let (target, mut bridge, address, token, _target_token) = omp_reset_target(..)` becomes `let (reset, mut bridge, _target_token) = omp_reset_target(..)`;
   - `reset_rejection(address, &token, &target, "busy", "..").await` becomes `reset.rejection("busy", "..").await`; `reset_success(address, &token, &target).await` becomes `reset.success().await`;
   - every other use of the session name reads `&reset.target`: `attach_and_type(dir, &reset.target, ..)` (`reset_in_flight.rs:19`, `reset_diagnostics.rs:264, 292`), `wait_claude_ready` at `reset_diagnostics.rs:349`, `wait_explain` and the attach at `reset_stale_draft.rs:113, 125, 298`;
   - a use that moves the name (`Request::Reset { session: target }` at `reset_diagnostics.rs:355` and `reset_in_flight.rs:67`) is `session: reset.target.clone()` (a clone, so the order of uses does not matter); the return of `reset.target` out of `start_omp_esc_hold` (`reset_stale_draft.rs:132`) is `reset.target` after `reset.client().await`, the last use;
   - `Client::connect_addr(controller_addr, &controller_token).await.unwrap()` (`reset_stale_draft.rs:129, 279`, `reset_diagnostics.rs:351`, and the sender and resetter in `reset_in_flight.rs:51, 63`, which are bound as `sender_addr`, `sender_token` today) becomes `reset.client().await`.
4. `reset_stale_draft.rs`: the two `omp_reset_target` destructurings (lines 95 and 265), the `Client::connect_addr` uses of the controller credentials (129 and 279) and the uses of the session name listed in 2.3 change; the helper at line 89 returns `(String, BridgeLink, Client, String, Instant)` today and keeps returning that shape (its callers do not change).

Order of work for the developer: write the type and methods, convert `main.rs`, then each test file; the compiler lists every site.

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the finding is one row, `main.rs:383`, five arguments | `target/scratch/cand-3j127/findings.tsv` | read |
| 2 | `omp_reset_target` has 10 call sites outside `main.rs` (in-flight 2, stale-draft 2, diagnostics 6) and `omp_reset_target_bridge` 1 (diagnostics bridge-refused) plus its use in `omp_reset_target` | `rg -n "omp_reset_target(_bridge)?\(" tests` | probed |
| 3 | `reset_rejection(` is called 15 times and `reset_success(` 2 times, only in `reset_diagnostics.rs` and `reset_in_flight.rs` (plus their definitions) | `rg -n "reset_rejection\(|reset_success\(" tests` | probed |
| 4 | `reset_diagnostic_native_timing_survives_reconnect` does `drop(bridge)` and keeps calling the rejection check, so a struct owning the bridge would not do | `reset_diagnostics.rs` (the test) | read |
| 5 | the bodies of `reset_rejection` (`main.rs:383-409`) and `reset_success` (`main.rs:410-425`) connect a fresh client on every try | `main.rs` | read |
| 6 | `tests/broker` lists 81 tests | `cargo test --test broker -- --list` | probed |

## 4. Out of scope

`session` and `hold_session` (the other argument row, `main.rs:57`, five arguments: next spec), `reset_rejection_admin`/`reset_success_admin`, `agy.rs`, adopting `send_native_state` and `attach_and_type` in `reset_stale_draft.rs` and `agy.rs`, the OMP duplication pair at `reset_diagnostics.rs:249/277` (it may clear on the shorter calls, or stay and be recorded).

## 5. Acceptance

- `cargo test --test broker` passes twice (81 tests); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn reset_rejection\b|fn reset_success\b" tests/broker/main.rs` finds nothing; `rg -n "reset_rejection\(|reset_success\(" tests/broker` finds only `reset_rejection_admin`/`reset_success_admin` text.
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j127`: `main.rs:383` cleared, nothing added. The OMP duplication rows and the `session` row are read and recorded, not hidden.
- Tester pass in a scratch snapshot, hand mutants in `src/` only (none touching `foreground`, `--foreground` or `current_exe`), the same family as spec 3j127 (`src/session/native.rs` idle_for and Drop, `reset.rs` texts and `ext_` suffix, the draft and in-flight gates, the stale margin), run with `cargo test --test broker reset`; each must be killed by the same tests as in 3j127; run the old files against the same mutants. Two more mutants are of the test helper in the scratch copy of `tests/broker/main.rs`, not of `src/`: `rejection` that returns on any `Failed` message containing `source` regardless of the code, and `success` that accepts a first `Failed`. Their expected outcome is not asserted: the codes and sources are paired at every call, and the only `success` callers sit after an open gate, so either may be unobservable; the tester classifies them (equivalent or unobservable) and does not count them as survivors of the change.
- Each converted test passes alone twice.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0 BLOCKED, 0 amendments.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: the spec's counts were wrong (17 calls = 15 `reset_rejection` + 2 `reset_success`, and 10 `omp_reset_target` sites, not 25 and 9) | counts corrected before lock |
| draft review | consultant | F2: the local name `controller` is already a `Client` at three sites (`reset_diagnostics.rs:351`, `reset_stale_draft.rs:129` and `:279`); the mechanical rename would collide | the new local is named `reset`; the `Client` locals keep their name and read `reset.client().await` |
| draft review | consultant | F3, F4: session-name uses and `.clone()` moves of the target string | the helper owns `target`; clones made explicit in the spec |
| draft review | consultant | F7: helper mutants (rejection ignores the code, success accepts a first Failed) may be unobservable | the tester runs them and classifies the result |
| draft review | consultant | F8: claim 4 was half true: a named return struct would still allow `setup.controller.rejection(..)`; only whole-struct methods are forbidden after `drop(bridge)` (a partial move still allows borrowing the other fields) | claim reworded, shape unchanged |
| tester pass | tester | cleanup mistake: it removed `target/scratch/logs` wholesale, which also held older ambient mutants logs it did not own (gitignored scratch, nothing tracked; no recovery source) | recorded as a process miss; no code effect; the plan file and results were kept |
| architect review | none | no problems found in the diff: it matches section 2, no deleted tests (81 before and after) | accepted |

Times: not measured for this spec.

Mutants: 12 src variants (native idle transition, `NativeGuard::drop` and `native_accept` idle_since, idle_for zero, reported dropped, three diagnostic texts, extension suffix both ways, native draft gate, native busy gate, stale margin) each run on the old and the new files: 24 runs, all killed, identical results. Helper mutants: H1 (`rejection` ignores the code) killed by six tests; H3 (`client()` uses a wrong token) killed by 12 tests; H2 (`success` accepts a first Failed) survived 34 of 34 and is classified unobservable (every `success` caller starts with an open gate, so no caller can expose a first failure), not a ledger row.

CodeScene: 356 to 355 (`main.rs` Excess Number of Function Arguments 2 to 1; nothing added). Remaining in these files: the OMP duplication pair in `reset_diagnostics.rs`. Tags: `engineering` (a named controller replaces a five-argument pair of free helpers and a loose tuple; the call sites read as what they ask the daemon to do). Fresh checks by the architect: full `cargo test` 75 `test result: ok`, `exit=0`; clippy, fmt, `git diff --check` clean; no suppressions in `tests/broker`.
