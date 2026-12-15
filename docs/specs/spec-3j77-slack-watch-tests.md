# Spec 3j77: Slack watch tests split by what they pin, repeated setup gets names

## 0. Status

LOCKED. Context `a2amx-slack-watch-tests-3j77-2026-12-15`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `2063c41`. Test-only.

Scope (may be edited): `tests/slack/watch.rs`; new `tests/slack/watch/events.rs`, `tests/slack/watch/reconnect.rs`, `tests/slack/watch/credentials.rs`.
Does not touch: `src/`, `tests/common/`, `tests/slack/{bots,provider,rest,watch_envelopes,main}.rs` (they import `watch::{AckingServer, acking_server, auth_ok, message_envelope, next_event, open_ok, slack_for_watch, watch_config}` through `super::watch`; each stays at the same path, `pub(super)`, same signature).

## 1. Why

`tests/slack/watch.rs` is 1,344 lines (the goal is under 1,000) with 12 CodeScene findings at base `target/scratch/base-3j75`: Low Cohesion and String Heavy Function Arguments (file level), Excess Number of Function Arguments (`message_envelope`, line 56), Large Method (`watch_is_fatal_for_all_nine_fatal_codes_and_retries_non_fatal`, 83 lines, line 1031), 8 Code Duplication (lines 152, 273, 335, 740, 774, 1194, 1218, 1243). It mixes which frames become events, connection lifetime, credentials and the connect step, and the shared fixtures three sibling files import. Same cure as 3j74 and 3j75: the parent keeps the shared fixtures, children are split by concern, repeated shapes get names.

Alternatives rejected: change `message_envelope` to a builder (11 call sites in `bots.rs` (10) and `provider.rs` (1), both out of scope; a follow-up); move the helpers to `tests/common` (Slack-specific); reuse `tests/slack/main.rs:49 slack_config` (it sets bot token `test-token` and a request timeout; `rest_calls_still_use_the_bot_token` asserts `xoxb-test-token`, so sharing it changes meaning).

## 2. Target shape

`mod events; mod reconnect; mod credentials;` in `watch.rs` (non-`mod.rs` layout; Cargo does not treat `tests/slack/watch/` as a target). Imports: the parent imports only what its own fixtures use plus `HttpFake`; each child has `use super::*;` and explicit imports for what only it uses (`events.rs`: `ChatWatch`; `reconnect.rs`: `Instant`, `SinkExt`, `Message`, `CloseFrame`, `Frame`, the opcode and close-code types, `next_raw_frame`; `credentials.rs`: `valid_socket_url`). `let mut` only where the binding is mutated (`-D warnings`).

Parent `watch.rs` (about 170 lines): the existing fixtures unchanged (`watch_config`, `slack_for_watch`, `next_event`, `auth_ok`, `open_ok`, `message_envelope`, `AckingServer`, `acking_server`) plus
- `pub(super) fn connections_opened(http: &HttpFake) -> usize`: count of recorded requests whose path is `/apps.connections.open`. The 5-line chain is written 11 times at base (lines 367, 551, 672, 763, 795, 939, 1055, 1077, 1155, 1276, 1336); the 12th occurrence of the path (the `find` at 969) stays as it is.
- `fn base_config(api_base: &str) -> SlackConfig`: `SlackConfig::new("xoxb-test-token".into(), "xapp-test-token".into(), "T12345678".into())` with `api_base` set and nothing else. `watch_config` starts from it and adds its timing fields. The five inline copies (lines 453, 504, 590, 717, 1140) start from it and keep exactly the fields each sets (checked: none would change meaning; starting from `watch_config` would, so they must not).
- `fn secret_config() -> SlackConfig`: the same with tokens `xoxb-secret-bot` and `xapp-secret-app`; used by the two fatal-token tests (746, 779, each then sets `api_base` and `reconnect_base`) and the debug-redaction test (1019).
- `async fn next_error(watch: &mut Watch) -> String`: `timeout(2 s, watch.recv()).await.unwrap().unwrap_err().to_string()`, beside `next_event`. Used at base lines 542, 754, 787, 1050, 1072. Lines 465, 516 and 729 keep their own timeouts and their own shape.

`events.rs` (which frames become events, 11 tests): base lines 128–332 and 1166–1240. Plus `async fn first_event(envelopes: Vec<Value>) -> (Event, AckingServer, Watch)`: `acking_server(envelopes)`, `http_fake(vec![auth_ok(), open_ok(server.ws_url())])`, `slack_for_watch`, `slack.watch()`, `next_event`. It returns the `Watch` and the server: the tests that wait for acks afterwards must keep the watch alive or the last ack is lost. Used by the tests at base lines 152, 169, 205, 250, 273, 290, 1166, 1194, 1218; the test at 128 keeps its own setup (it pins `ChatWatch::recv`), and the test at 309 (non-JSON and binary frames) is not an `acking_server` shape.

`reconnect.rs` (connection lifetime and liveness, 12 tests): base lines 335–560 (disconnect envelope, close frame and dropped connection, backoff grows and resets, backoff after immediate disconnects, socket mode disabled), 562–737 (backpressure, hello first, pings), 990–1015 (dropping the watch), 1116–1163 (connect plus hello timeout), 1242–1344 (oversized frame, oversized fragmented message).

`credentials.rs` (tokens, fatal codes, the socket URL allowlist and the open request, 11 tests): base lines 739–988 and 1017–1114: rejected app token, rejected bot token, ratelimited and server errors transient, `valid_socket_url_table`, URL outside the allowlist, open call with the app token and empty form body, REST with the bot token, debug redaction, and the split of the nine-code test.

Split of the nine-code test (base 1031–1114), each test's `let`s assigned by first read:
- module `const FATAL_CODES: [&str; 9]` (the nine strings, as at base) and `fn reply_error(code: &str) -> HttpReply` = `HttpReply::json(200, json!({"ok": false, "error": code}))` (8 sites at base: 743, 776, 826, 828, 1045, 1067, 1105, 1107).
- `watch_is_fatal_for_all_nine_codes_at_auth_test`: for each code, `http` = `http_fake(vec![reply_error(code), auth_ok()])`, `slack`, `watch`, `err = next_error(&mut watch).await`, assert `err == format!("Slack rejected the token: {code}")` and `connections_opened(&http) == 0` with message `code={code}`.
- `watch_is_fatal_for_all_nine_codes_at_open_connection`: `vec![auth_ok(), reply_error(code), open_ok("ws://127.0.0.1:9")]`, same assertions, count 1.
- `watch_retries_a_non_fatal_error_code`: `server` = `acking_server(vec![message_envelope("E1", "U12345678", "C12345678", "retried", "1503435956.000247")])`, `http` with `internal_error` twice around `auth_ok()` and `open_ok(server.ws_url())`, `event` text `retried`.

Single-connection `ws_fake` closures that are `acking_server` written by hand (base lines 806 `after_outage`, 915 `allowed`, 951 `ok`, 1087 `retried`) become `acking_server(vec![message_envelope(...)])` with `server.ws_url()`. The only difference the client sees is that the server records acks; the assertions are unchanged (allowed meaning change, named). Two-connection handlers (335, 1243, 628, 683, 1117, 1288) keep their closures.

Test count of the `slack` binary: 94 to 96 (watch.rs has 32 tests at base, 34 after: 1 removed, 3 added, 31 kept). `cargo test --test slack -- --list` before and after, module prefixes ignored: exactly `watch_is_fatal_for_all_nine_fatal_codes_and_retries_non_fatal` removed and the three new names added.

## 3. Out of scope

`src/`; the `message_envelope` builder (follow-up, needs `bots.rs` and `provider.rs`); `bots.rs`, `provider.rs`, `rest.rs` findings; the private `message_envelope` in `watch_envelopes.rs`; shortening any timeout; the poll loops of `wait_for_acks`.

CodeScene findings the architect expects to remain and records as accepted, not chased: Excess Number of Function Arguments and String Heavy Function Arguments on the parent (both from the unchanged `message_envelope`), Low Cohesion on the parent if it stays, and whatever Code Duplication remains in `reconnect.rs` (335, 1243) and `credentials.rs` (740, 774). Each is listed with its reason in the review record; none is added.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test slack`: 96 passed, 0 failed; full `cargo test` passes (count reported, 2129 at `2063c41`, plus 2).
3. `cargo test --test slack -- --list` comparison as §2.
4. `wc -l` of every file under 1,000 (the parent about 170).
5. The architect's `scripts/codescene-count.sh scan --index` against `target/scratch/base-3j75`: the 12 findings of `watch.rs` are cleared except those §3 names, none added beyond them.
6. Tester mutation pass in a scratch snapshot (AGENTS.md bounded run, inherited limit counts, no `ulimit` command): the behaviors the tests pin: `ts` conversion, bad `ts` rejection, entity unescape (once), hello first, backoff growth and reset, the nine fatal codes at both steps, the URL allowlist, token redaction in errors and debug output, backpressure, oversized frames, ack of every envelope.
7. No assertion is loosened: every `assert*` of the base appears in the result (each in its test), `contains` stays `contains`.

## 5. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `bots.rs`, `provider.rs`, `watch_envelopes.rs` import the listed names from `super::watch`; `message_envelope` has 11 external callers (bots 10, provider 1) | `rg "super::watch"`, `rg -c "message_envelope\("` | probed |
| the open path occurs 12 times: 11 count chains and 1 `find` | `rg -c '"/apps.connections.open"' tests/slack/watch.rs` | probed |
| the 5 inline configs and the 3 secret-token sites differ from `base_config` and `secret_config` only by fields each sets | read lines 453–463, 504–514, 590–598, 717–726, 746–753, 779–786, 1019–1023, 1140–1149 | read (consultant checked) |
| the slack binary has 94 tests (bots 8, watch_envelopes 3, rest 36, provider 14, watch 32, 1 in `tests/common/fake_discord.rs`) | `cargo test --test slack -- --list` | consultant counted by rg; developer confirms with `--list` |
| `src/slack.rs:31` `SlackConfig::new` takes `String` arguments | read | read |
| `Watch` has an inherent `recv` and a `ChatWatch::recv`; only the test at base line 140 needs the trait | `src/slack/watch.rs:41, 63` | read |
| tests that wait for acks after the event need the `Watch` alive | `acking_server` acks per envelope, `wait_for_acks` | read |

## 6. Order of operations

Test-only; no file system or authorization effect beyond temp fakes. The developer leaves changes unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning and working Gemini 4 Hydrogen (Medium), no advisor; tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/slack/watch.rs` 1,344 lines to a 153-line parent plus `events.rs` (262), `reconnect.rs` (523) and `credentials.rs` (268). Test count 94 to 96 (the nine-code Large Method removed, three named tests added). Architect fresh checks on the staged tree: fmt, clippy, `git diff --cached --check`, full `cargo test --no-fail-fast` 2131 passed, 0 failed, 3 ignored. CodeScene against `base-3j75`: 616 to 616. Cleared in `watch.rs`: Large Method, Low Cohesion, all 8 Code Duplication; the parent keeps Excess Number of Function Arguments and String Heavy Function Arguments (the unchanged `message_envelope`, as §3 said). Added in the children: 10 Code Duplication findings (credentials 4, events 4, reconnect 2): the scenario openings those tests share (`http_fake`, `slack_for_watch`, `slack.watch()` and the two-connection `ws_fake` handler with the recover-and-ack tail). This is accepted, not chased: no change of mine would be clearer to read without a new helper for a two-line opening, and a `serve_one_message` helper for the recovery tail (about 8 sites in `reconnect.rs`) is a candidate follow-up, listed in `docs/cs-false-positive-candidates.md` terms as a possible real improvement, not a false positive. The finding count did not fall; the file-size goal (every file under 1,000 lines) and the named-test goal were met.

Mutants: developer 6 killed (ts scale, unescape, hello first, one fatal code dropped, URL allowlist, ack send); tester 16 killed (including `connections_opened`, `next_error`, `reply_error` helper mutants, backpressure, ping, oversized fragmented, Debug and error redaction); architect: the 12-digit `ts` mutant (below) killed after the new row. Survivors: (1) `ts` ceiling `> 11` to `> 12`: a gap in committed code, the base test had the same hole; closed here by adding the row `100000000000.000000` (and the ack counts 8 to 9) in `ts_parse_rejects_bad_shapes`, mutant now killed, a tiny architect edit; (2) the backoff reset `0` to `1`: no seam, ledger row; (3) `first_event` dropping its `Watch`: unobservable, ledger row; (4) the frame size limit doubled: equivalent, the message limit rejects the same payload first.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | the acceptance asked for all 12 findings to clear though `message_envelope` stays in the parent (architect miss) | the expected stays are named in §3 and §4.5 |
| Draft review | consultant | duplicates moved into one child stay duplicates: a `first_event` helper is needed, and it must return the `Watch` or late acks are lost | `first_event` in `events.rs` returning the `Watch` |
| Draft review | consultant | four hand-written single-connection `ws_fake` closures are `acking_server` | replaced, assertions unchanged |
| Draft review | consultant | miscounts: 32 tests not 34, 11 external `message_envelope` callers not 12, base_config site list, `.into()` in the snippet (architect miss) | corrected before the lock |
| Draft review | consultant | `fatal_error(http)` too narrow; `connect.rs` is really credentials | `next_error(&mut Watch)` and `credentials.rs` |
| Tester pass | tester | the `ts` ceiling mutant survived (a hole already in the base test) | row added to the table test |
| Tester pass | tester | SALTMDB timed out for the tester under the load of the architect's full run | evidence sent by message; owner told as FYI |
| Architect review | architect | a stale 0-byte `.git/index.lock` (24 minutes old, no git process) blocked `git add` | removed after checking no git process ran |
| Architect review | architect | full `cargo test` run concurrently with the tester failed in `confine_show` (`confine_default_hides_controls_home_visibility`, the 10 s daemon startup deadline at `tests/common/mod.rs:331`), unrelated to the diff; passes alone 3 of 3 and in the quiet full run | rerun with the tester idle: 2131 passed; recorded as a load flake of the startup deadline, not a pre-existing defect fix |

Change tags: the three-module split by concern, `connections_opened`, `base_config`, `secret_config`, `next_error`, `first_event`, `reply_error`, `FATAL_CODES` and the nine-code split: `engineering` (each replaces a shape written 5 to 11 times or an 83-line test). No `cs-driven` change.
