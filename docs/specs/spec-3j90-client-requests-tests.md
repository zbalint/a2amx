# Spec 3j90: client request tests, failure-text fixtures and a flatter fake daemon

## 0. Status

LOCKED. Context `a2amx-client-requests-tests-3j90-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `7d29ac5`.

Scope (may edit): `tests/client_requests.rs` only. Does not touch: any `src/` file, `tests/common/`, other test files, `docs/` other than this spec's review record and `docs/verification-debt.md` if the tester finds survivors.

Public seams: the typed `Client` methods (`src/client/requests.rs`) against a scripted fake control daemon (`spawn_fake`, `exchange`). No production change.

## 1. Why

CodeScene reports 8 findings on `tests/client_requests.rs` (654 lines, 16 tests): Complex Method cc 12 on `spawn_fake` (L17) and Code Duplication on seven tests (L123, L154, L188, L231, L287, L324, L414): `sessions`, `kill`, `reset`, `shutdown`, `explain`, `screen` and `issue_lease_code` each repeat the same three-block shape: an `exchange` for the success reply with a request assertion, an `exchange` for an error reply followed by `res.unwrap_err().to_string()` against a literal, and an `exchange` for the unexpected reply `Created { session: "x" }` followed by the same long expected text (9 times in the file). Spec 3ge introduced `exchange`; this finishes it. Risk named up front: the seven tests still share a success-block-then-failures shape, so CodeScene may keep some of the seven Code Duplication findings after the fixtures (precedent: removing boilerplate left a score flat before); a finding that stays is recorded with the evidence, never cleared by moving code.

The fake daemon's `spawn_fake` task is a chain of 9 `let ... else { return/break }` steps in one closure.

Alternatives rejected:
- One table of (method, reply, expected) rows: the calls have different argument and result types; a table needs boxed futures and loses the typed calls these tests exist to exercise.
- A macro for the three-block shape: hides the calls; a senior would not.

## 2. Target shape

### 2.1 Fixtures

- `async fn failure_text<T: std::fmt::Debug>(reply: Response, call: impl AsyncFnOnce(&mut Client) -> anyhow::Result<T>) -> String`: `exchange(reply, call).await.0.unwrap_err().to_string()`. Used for the `Failed` replies (3: `reset`, `messages`, `cancel_message`, written as `Response::Failed { code, message }` literals, no extra fixture), the two `Ok`-reply texts, the `create_session` error replies and `shutdown`. rustfmt wraps `assert_eq!(failure_text(error_reply("..."), async |c| c.kill("s1".into(), false).await).await, "..")` into an unreadable chain, so call sites use `let text = failure_text(..).await; assert_eq!(text, "..");`.
- `async fn assert_error_and_unexpected<T: std::fmt::Debug>(error: &str, call: impl AsyncFn(&mut Client) -> anyhow::Result<T>)`: `exchange(error_reply(error), &call)` asserts the failure text equals `error`, then `exchange(created_reply(), &call)` asserts it equals `UNEXPECTED_CREATED`. Each of `sessions`, `kill`, `explain`, `screen` and `issue_lease_code` then ends with one call of it (the developer probes `&F: AsyncFnOnce` for `F: AsyncFn` first; if it does not compile, the closure is built twice). `shutdown` keeps `failure_text`: its error call uses `shutdown(true)` and its unexpected call `shutdown(false)`, and merging them would change an argument the base varies. The fixture name says it runs two exchanges.
- `fn error_reply(message: &str) -> Response`: `Response::Error { message: message.to_owned() }`; 13 uses.
- `const UNEXPECTED_CREATED: &str = "unexpected daemon response: Created { session: \"x\" }";` and `fn created_reply() -> Response` (`Created { session: "x" }`): the unexpected-reply block becomes `assert_eq!(failure_text(created_reply(), async |c| ..).await, UNEXPECTED_CREATED)`. The `Ok`-reply texts (`unexpected daemon response: Ok`, 2 uses) stay literals.
- `spawn_fake` flattened: the task body moves to `async fn serve_one(listener: TcpListener, replies: Vec<Response>, recorded: Arc<Mutex<Vec<Request>>>) -> Option<()>` using `?` for the accept, the hello frame, the Ok send and each request/reply. Traps: the hello check stays one let-else, `let Request::Hello { .. } = serde_json::from_slice::<Request>(&bytes).ok()? else { return None };` (the turbofish is needed); the push stays `if let Ok(mut guard) = recorded.lock() { guard.push(request); }` (a `?` there would end the task on a poisoned lock and send no reply: a behaviour change); nothing follows the loop, so `?` inside it equals the base `break`. CodeScene counts `let ... else` and `if` toward cc but not `?` (base cc 12 = 1 + 7 let-else + 3 if + 1 for), so `serve_one` comes to about 4. `spawn_fake` keeps its signature and binds the listener, address and recorded vector, then `tokio::spawn(async move { serve_one(..).await; })`.

### 2.2 Tests

The 16 tests keep their names, requests, replies and asserted values. Success reply blocks stay as they are (their request and value assertions are the pins). Error and unexpected blocks use the fixtures. `reset`, `messages` and `cancel_message` pass their `Failed` replies as literals to `failure_text` (3 uses; a `failed_reply` fixture would save lines but not clarity).

Hand counts (rustfmt form, consultant): each three-block test about 18 to 25 lines.

## 3. Out of scope

`src/client/requests.rs`; the version-skew texts; splitting the file; `create_session_*` tests' `exchange` bodies except the failure-text pairs.

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test client_requests`: the same 16 tests, all pass (`-- --list` diff empty).
- `cs check` on the file; staged `scripts/codescene-count.sh compare target/scratch/base-3j89 CAND`: the Complex Method cleared; each of the seven Code Duplication findings cleared or named with the remaining pair (a finding that stays after the fixtures is recorded with evidence, not cleared by moving code).
- Full `cargo test` once; mutation check (developer 4, tester 10+): in `src/client/requests.rs` and the client code the tests cover: `sessions` request kind, `kill` `now` flag, `reset` step count, `version` old-daemon mapping (`Error` to `None`; the version test uses `error_reply` but not `failure_text`, its error case returns `Ok(None)`), `Failed` message text vs code, the unexpected-reply text, the `--confine` version-skew text, the transport failure (`Err`), `issue_lease_code` field mapping; in the fake: a dropped recorded request; `exchange` not awaiting the server task is expected to be equivalent (the fake pushes the request before it sends the reply, so the recorded vector is already filled); `Failed` dropped from the `messages` or `cancel_message` mapping; `create_session` `confined &&` changed to `||`. Every mutant is isolated (no path re-executes the binary), run in a scratch snapshot under the AGENTS.md bounds. A `Failed` reply to `issue_lease_code` is untested (a gap, not a mutant).

## 5. Claims (to verify before locking)

| claim | where | how |
| --- | --- | --- |
| 654 lines, 16 tests, 8 findings (cc 12 at L17; duplications at L123, L154, L188, L231, L287, L324, L414) | file, `target/scratch/base-3j89/findings.tsv` | read |
| the unexpected-text literal appears 9 times, the `Ok` text 2 times | file | probed (`rg -c`: 9, 2) |
| `Response::Error {` 13 times, `Response::Failed {` 3 times | file | probed (`rg -c`: 13, 3) |
| `AsyncFnOnce(&mut Client) -> anyhow::Result<T>` accepts the method calls (`c.kill(..).await` returns `anyhow::Result<()>`) | `src/client/requests.rs` | to read; scratch probe of `failure_text` |
| `exchange(` is used only in this file | `rg -ln` over tests | probed |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/client_requests.rs` (654 lines, 8 findings) lost all 8: Complex Method on `spawn_fake` (cc 12) and seven Code Duplication findings; CodeScene 519 to 511, none added (file score 9.07 to 10.00). Fixtures `serve_one`, `UNEXPECTED_CREATED`, `error_reply`, `created_reply`, `failure_text`, `assert_error_and_unexpected`; the same 16 tests with their names, requests, replies and asserted values. `&F: AsyncFnOnce` for `F: AsyncFn` compiled first try. The spec had warned the duplication findings might stay; they did not.

Time: developer about 12 min; tester about 15 min (13 production and 7 fixture mutants).

Mutants: tester 13 production and 5 fixture mutants killed; developer 4 killed; architect 2 (`screen` error text changed, `issue_lease_code` team replaced): both killed. Survivors, both in test fixtures: the second exchange of `assert_error_and_unexpected` deleted (survives; base survives the same way) and `exchange` not awaiting the server task (equivalent); ledger row in `docs/verification-debt.md`. No `issue_lease_code` `Failed` test (stated in the spec as a gap).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the file has 16 tests, not 17 (the spec said 17 in three places) | corrected (architect miss) |
| Draft review | consultant | `assert_eq!(failure_text(..).await, ..)` with a call that has arguments formats into an unreadable chain under rustfmt | call sites use `let text = failure_text(..).await; assert_eq!(text, ..)` (architect miss) |
| Draft review | consultant | the seven tests would keep a shared three-block shape; the spec promised a clear | risk stated up front, `assert_error_and_unexpected` added; all seven cleared |
| Draft review | consultant | the `Failed` fixture sentence contradicted itself; the hello check cannot be a bare `?`; the recorded push must stay if-let | rewritten with the traps spelled out (architect miss) |
| Draft review | consultant | `shutdown` error and unexpected calls use `shutdown(true)` and `shutdown(false)`; merging them changes an argument | `shutdown` keeps `failure_text` |
| Tester pass | tester | first mutation run lacked `cd` into the scratch snapshot | discarded and rerun, not counted |
| Architect review | architect | after the amend commit I first locked the draft with an edit script that had aborted on a wrong anchor; the stale draft was committed | amended before any push; no effect on the record |

Change tags: all fixtures and the `serve_one` split: engineering (they remove text repeated 9 to 13 times or make the fake daemon read straight through). No cs-driven change.
