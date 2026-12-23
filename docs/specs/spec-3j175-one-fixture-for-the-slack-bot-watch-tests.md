# Spec 3j175: one fixture for the Slack bot watch tests

## 0. Status

LOCKED.

Scope: `tests/slack/bots.rs` only. No production code, no other test file, no docs.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `5c7dc03`. Public seam unchanged (`Slack::watch`
against the fake Socket Mode server). Context `a2amx-slack-bots-3j175-2026-12-23`.

## 1. Why

Six tests in this file wire a watch the same way (acking server with their envelopes, HTTP fake with the two opening
replies, a `Slack` with an allowlist, `watch()`). The wiring buries what differs: the envelopes, the allowlist and the
expected events. This is from the next-fix queue of `docs/cs-false-positive-candidates.md`; whether a CodeScene row
clears is not a goal. Rejected: a helper that also reads the first event or asserts the acks (it would hide what each
test checks, and the tests differ in both), and a table-driven test (it loses the names).

## 2. `tests/slack/bots.rs`

Add below `from_bot`:

- `struct BotWatch { watch: a2amx::slack::Watch, _http: HttpFake, server: AckingServer }`, fields in exactly this
  order: Rust drops fields in declaration order, and this is today's teardown order. A doc comment says that the fakes
  must live as long as the watch and why the order matters. A test keeps the value whole until after `assert_acked`
  (no field is moved out).
- `async fn bot_watch(envelopes: Vec<Value>, allowed: &[(&str, &str)]) -> BotWatch`: `acking_server(envelopes)`,
  `http_fake(vec![auth_ok(), open_ok(server.ws_url())])`, `slack_with_bots(&http.base, allowed).watch()`, in that
  order.

Every test that calls `acking_server` today uses `bot_watch` and keeps its envelopes, allowlist, assertions and
`assert_acked` call, reading `server` and `watch` from the returned value. `slack_with_bots` stays.

The two `send_tagged_*` tests are not changed: their shared lines are few and their inputs and expectations are the
point.

## 3. Out of scope

Production code, other test files, merging or renaming tests, the `send_tagged_*` tests, CodeScene results.

## 4. Acceptance

1. `cargo test --test slack`: 97 passed, 0 failed (as at the base); the list of test names is unchanged.
2. The tester reads old against new: same envelopes, allowlists, expected events, assertions and acked ids.
3. In a scratch copy under `target/scratch/3j175/`, with a private `CARGO_TARGET_DIR` inside that directory, two
   production mutants in `src/slack/watch.rs` near lines 352-353, each isolated and run separately, fail on an
   assertion or event timeout (a compile failure does not count): a bot missing from a nonempty allowlist is delivered
   with no bot name (caught by `unlisted_bot_is_dropped_and_empty_allowlist_drops_all_bots`), and a listed bot's name
   is left unset (caught by `allowlisted_bot_sets_bot_name_and_human_event_stays_human`).
4. `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| six tests call `acking_server` and then wire a watch the same way; two more call `slack_for_http` | `tests/slack/bots.rs:34-288` | read |
| `acking_server`, `auth_ok`, `open_ok`, `next_event` come from the watch tests' module; `Watch` is `a2amx::slack::Watch` | `tests/slack/bots.rs:6-8`, `tests/slack/watch.rs:9,49,73,80,134` | read |
| `HttpFake` is the type `http_fake` returns | `tests/common/fake_discord/http.rs:48,108` | read |
| baseline: 97 tests pass | `cargo test --test slack` at `5c7dc03` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (model not stated in its report); developer planning and working Gemini Helium (Medium), no advisor; tester planning and working openai-codex/gpt-6.1-terra, no advisor finding. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Codex) | the draft listed the fixture fields with `server` first, which reverses the teardown order and contradicts its own lifetime comment | fixed before lock: `watch`, `_http`, `server`, order stated as a requirement |
| tester pass | tester (gpt-6.1-terra) | pre-existing: `unlisted_bot_is_dropped_and_empty_allowlist_drops_all_bots` only uses a non-empty allowlist; the empty case is pinned by `watch::events` | renamed in a follow-up commit |
| architect review | architect (Sonnet 5.6) | CodeScene unchanged at 211: the five duplication rows of the file remain | recorded in the next-fix queue; clearing them was not a goal |

Checks: developer 2 mutants and full suite; tester 7 mutants, 0 survivors; architect 3 mutants, all caught (dropped envelopes not acked; a listed user without `bot_id` named as bot; message id off by one). Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2368 passed, 0 failed, 3 ignored. CodeScene 211 to 211, none added. Change tag: `engineering`.
