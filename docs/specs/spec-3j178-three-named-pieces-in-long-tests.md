# Spec 3j178: three named pieces in long tests

## 0. Status

LOCKED.

Scope: `tests/table.rs`, `tests/quota/omp_usage_daemon.rs` and `tests/codex/main.rs` only. No production code, no
other file.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `8902446`. No public seam changes. Context
`a2amx-long-tests-3j178-2026-12-23`.

## 1. Why

Three long test functions each hide one thing that has its own name. From the next-fix queue of
`docs/cs-false-positive-candidates.md`; clearing a CodeScene row is not a goal. Rejected: splitting the three ordinary
ready cases too (they are one contract), and a params type for the Codex request (four values need none).

## 2. `tests/table.rs`: the waiting AGY case

Move the `waiting` block at the end of `explain_ready_states` (the `let waiting` binding and its `assert_eq!`),
unchanged, into a new `#[test] fn explain_waiting_agy_session_names_the_background_job` placed right after it.
`explain_ready_states` keeps the yes, starting and no cases. `open_explain()` is unchanged.

## 3. `tests/quota/omp_usage_daemon.rs`: send and read the recipient's quota

Add one free function above `send_message_uses_recipient_omp_provider_quota`:

```rust
/// Sends one held message and returns the recipient quota note of its acceptance.
async fn recipient_quota_of_send(sender: &mut Client, to: &str) -> Option<String>
```

It sends `Request::SendMessage { to: to.into(), subject: "s".into(), message: "m".into() }`, awaits and unwraps it, and returns `recipient_quota` from
`Response::Accepted`, else `panic!("expected {to} to accept the message")`. Both send-and-match blocks of the test
become one call each, both made before the assertions, in today's order; the two assertions keep their expected values (`None` and
`Some("5h and weekly quota exhausted")`). No other test changes.

## 4. `tests/codex/main.rs`: the request of a Codex session

Add one free function after `impl Case` (or next to the other free helpers):

```rust
/// The request that starts the fake Codex as the session `agent-impl`.
fn codex_session_request(
    program: String,
    cwd: Option<String>,
    env: Vec<(String, String)>,
    role: Option<String>,
) -> Request
```

It holds the `Request::NewSession(NewSession { .. })` literal of `Case::launch`, every field as today. In `launch`,
the `create` binding keeps building `program`, `env` and `role` as today, calls the builder, and its `async move`
block only sends the request and unwraps the response. The env construction, the spawn, the socket wait and the fake
server setup stay where they are, in the same order.

## 5. Out of scope

Other tests and helpers, expected strings and values, `open_explain()`, CodeScene results.

## 6. Acceptance

1. `cargo test --test table`: 13 passed (12 before). `--test quota`: 60 passed. `--test codex`: 38 passed. The test
   name lists differ only by the one added name.
2. The tester confirms that no expected value, request field, env entry or assertion changed, and that each moved or
   replaced statement is accounted for.
3. In a scratch copy under `target/scratch/3j178/` with its own `CARGO_TARGET_DIR`, isolated mutants: changing the
   text of `Activity::Waiting` in production is caught by the new table test; making the accepted send report no
   recipient quota (`src/daemon/admission.rs`) is caught by `send_message_uses_recipient_omp_provider_quota`;
   passing `role: None` inside `codex_session_request` (a test-code mutant) is caught by `app_server_launch::codex_role_reaches_only_the_operator_instructions` (rename the unused parameter in the mutant).
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 7. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the waiting case shares only `open_explain()` with the three others | `tests/table.rs`, `explain_ready_states` | read |
| the two send blocks differ only in `to`, the binding name and the panic text | `tests/quota/omp_usage_daemon.rs:238-329` | read |
| the `NewSession` literal of the Codex `Case` is built once, in `Case::launch` | `tests/codex/main.rs:103` onwards | read |
| the accepted send's quota note is set in one place | `src/daemon/admission.rs:158` | probed with `rg` |
| role tests launch with `A2AMX_ROLE` | `tests/codex/app_server_launch.rs:57-82` | probed with `rg`; that they fail on `role: None` is unverified |
| baselines: table 12, quota 60, codex 38 pass | `cargo test` per target at `8902446` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, advisor model not stated). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the inline `SendMessage` literal would not compile as written; the role mutant named no test | fixed before lock |
| lock commit | architect (Sonnet 5.6) | the first lock commit `311b603` held the draft unchanged: the edit script failed and the commit ran anyway | corrected in `231e384` before assignment |

Checks: developer 3 mutants and full suite; tester compared counts and names with an `8902446` copy and ran 3 other mutants; architect 2 mutants, both caught. Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2373 passed, 0 failed, 3 ignored. CodeScene 210 to 208, none added; the `codex/main.rs` row remains. Change tag: `engineering`.
