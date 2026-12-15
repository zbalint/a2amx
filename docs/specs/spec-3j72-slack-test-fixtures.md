# Spec 3j72: Slack bots, provider and REST tests reuse the watch fixtures and name their repeated shapes

## 0. Status

LOCKED. Context id `a2amx-slack-tests-3j72-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `008ccd4`. Test-only (no `src/` change).

Scope (may be edited): `tests/slack/main.rs`, `tests/slack/bots.rs`, `tests/slack/provider.rs`, `tests/slack/rest.rs`, and in `tests/slack/watch.rs` only the visibility of `message_envelope`, `AckingServer` (with its `ws_url`, `wait_for_acks` and `acks` methods) and `acking_server`.
Does not touch: `src/`, the rest of `tests/slack/watch.rs` (its own findings and its split are a later spec), `tests/slack/watch_envelopes.rs` (its two-argument `message_envelope` has a different shape), `tests/common/`, `docs/verification-debt.md` and `docs/cs-false-positive-candidates.md` (the architect records them), CodeScene config.

## 1. Why

CodeScene findings at `008ccd4` (baseline `target/scratch/base-3j71`, 667 total): 7 in `tests/slack/bots.rs` (375 lines, 8 tests), 2 in `tests/slack/provider.rs` (274 lines, 14 tests) and 14 in `tests/slack/rest.rs` (594 lines, 36 tests). They are Excess Number of Function Arguments (`bots.rs:16`, six arguments), Code Duplication at `bots.rs` 90, 136, 194, 239, 270 and 332, at `provider.rs` 164 and 181, at `rest.rs` 209, 223, 383, 398, 432, 448 and 480, Large Assertion Blocks at `rest.rs` 4, 122, 305, 330, 554 and 577, and Low Cohesion at `rest.rs:1`.

Read in the files:
- `bots.rs` carries its own six-argument `message_envelope`, which is the five-argument `message_envelope` of `watch.rs:56` plus an optional `bot_id` on the event (the JSON is otherwise identical field for field). The 5-argument form is a third copy next to `watch_envelopes.rs:12` (a different two-argument shape; not this spec).
- Five of the six `bots.rs` tests spell the same 20-line `ws_fake` script: send `hello`, then for each envelope send it and read one ack. The assertion on the ack runs inside the spawned server task (`ws_fake` spawns the handler with `tokio::spawn`, `tests/common/fake_discord.rs:218`), so a wrong ack panics that task and the test passes as long as the events it waits for still arrive (the server's panic is silent). `acking_server` also waits for each envelope's ack before it sends the next (`watch.rs:108-112`, `next_json` has no timeout), so a missing ack on an earlier envelope stalls the script and fails through the 2 s `next_event` timeout both before and after this change; what the change adds is a failure, with a message, for a wrong ack or for a missing ack on the last envelope. `watch.rs:100` already has `acking_server(envelopes)`, which sends `hello`, each envelope and records every ack for the test thread to assert (`wait_for_acks`, `acks`). One of the six tests (`mention_rule_drops_messages_tagging_only_others`) uses the same script over a loop.
- The four allowlist tests each build `vec![AllowedBot { name, user_id }]` in six lines.
- `send_tagged_prepends_mention_...` (239) and `send_tagged_formats_multiple_tags_...` (270) end with the same five lines (one request, decode the form, assert `channel`, assert `text`); `rest.rs:305` and `rest.rs:361` decode the first request's form the same way.
- Seven rate-limit tests in `rest.rs` (383 to 493) each start from `slack_config(&fake)`, set `max_retry_wait` and call `Slack::new`: three lines that differ only in the wait.
- `rest.rs:554` and `rest.rs:577` hold 16 and 4 unlabelled `assert!(valid_id(..))` and `assert!(valid_channel_id(..))` calls (24 runs at 554, the prefix loop runs three times); a failure names the line, not the id.
- `provider.rs:164` and `provider.rs:181` are the same eleven lines with `archived` and `member` flipped and a different expected word.
- `provider.rs:222` spells the `message` envelope inline (the same JSON as `watch::message_envelope`), the `auth.test` reply (the same JSON as `watch::auth_ok`) and the `apps.connections.open` reply (`watch::open_ok`), and asserts its ack inside the spawned task.

Prior lesson in this area (spec 3j59, same files): `slack_for_http` sets a 1 s request timeout where `SlackConfig` defaults to 30 s, so a fixture that rebuilds a config instead of starting from `slack_config` is a timing change; and the rate-limit logic is `src/chat_http.rs` (`MAX_RETRIES`, `retry_wait`), Slack supplies only the body hint. Spec 3j59 left the remaining `rest.rs` duplication as accepted debt because each test is a named behavior with its own scripted reply list; this spec does not reopen that for the `ensure_channel` and `auth_test` tests, only for the shapes that repeat exactly.

Alternatives rejected: merging `bots.rs` into `watch.rs` (the file is 1,338 lines, over the 1,000-line goal); a `MessageEnvelope` parameter object for the six-argument function (reusing the five-argument one removes the function and its arguments, a struct would only relocate them); a macro for the rate-limit tests (a plain helper reads better); splitting `rest.rs` along rate limit, ids and send (candidate row 10 of `docs/cs-false-positive-candidates.md` records why the architect judged a split to hide the behavior each test names, and the owner has not been asked; Low Cohesion at `rest.rs:1` stays); table-driving `ensure_channel` and `auth_test` (each test's scripted replies are its behavior); a loop over the four asserts of `send_rejects_bad_channel_ids_and_text_without_a_request` (they already name their case, a table would only add a label; the consultant judged it a change made for the finding); changing `watch.rs` beyond visibility (its own spec).

## 2. Target shape

### 2.1 `tests/slack/watch.rs` (visibility only)

`fn message_envelope`, `struct AckingServer`, its three methods `ws_url`, `wait_for_acks` and `acks`, and `async fn acking_server` become `pub(super)`. No other line of the file changes (not even `use` lines or formatting beyond what `cargo fmt` does for these seven lines). `watch_envelopes.rs` keeps its own `message_envelope`.

### 2.2 `tests/slack/main.rs`

One new helper next to `form_fields` and `field`, used by `bots.rs` (two sites) and `rest.rs` (two sites): `single_request_fields(fake: &HttpFake) -> Vec<(String, String)>`: asserts the fake received exactly one request and returns `form_fields` of its body. `rate_limited` stays where it is.

### 2.3 `tests/slack/bots.rs`

1. Delete the local six-argument `message_envelope`. Import `message_envelope`, `acking_server` and `AckingServer` from `super::watch` (with the helpers it already imports). Add `from_bot(envelope: Value, bot_id: &str) -> Value`: sets `payload.event.bot_id`; one responsibility, replacing the optional argument. Every old call `message_envelope(id, user, channel, text, ts, None)` becomes the five-argument call and `Some(b)` becomes `from_bot(.., b)`.
2. `slack_with_bots(api_base: &str, allowed: &[(&str, &str)]) -> Slack` takes `(name, user_id)` pairs and builds the `AllowedBot` values itself (an empty slice is the empty allowlist). The four literals disappear.
3. Each of the five script tests builds `acking_server(vec![..]).await`, then `http_fake(vec![auth_ok(), open_ok(server.ws_url())])`, `slack_with_bots(&http.base, ..)` and the watch, as today. `mention_rule_drops_messages_tagging_only_others` maps its `cases` array to envelopes.
4. `assert_acked(server: &AckingServer, ids: &[&str])` (async, local): `server.wait_for_acks(ids.len()).await`, then asserts `server.acks()` equals `[{"envelope_id": id}, ..]` in order. Every script test ends with it, so the ack of a dropped envelope (the `e1` of the mention, unlisted-bot, own-id and bot-raw-mention tests) is now an assertion in the test thread. The envelope ids stay `e1`, `e2` and so on.
5. The two `send_tagged` tests use `single_request_fields(&fake_http)` and keep their `channel` and `text` assertions and their pre-request refusal checks.

### 2.4 `tests/slack/provider.rs`

1. `existing_channel_error(archived: bool, member: bool) -> String` (async, local): one `channels_reply` with `channel_entry("C00000002", "team_agent", archived, member)`, `ensure_text_channel("team", "agent")`, the error text. The two tests at 164 and 181 call it and keep their own expectations (non-member: `team_agent` and `/invite @a2amx`; archived: `team_agent` and `archived`). The two old channel ids (`C00000002`, `C00000003`) collapse to one; no assertion uses either.
2. `send_and_watch_forward_through_the_provider_trait` builds its server with `acking_server(vec![message_envelope("env-1", "U11111111", "C12345678", "hello via trait", "1700000001.000100")])`, its HTTP script with `auth_ok()` and `open_ok(..)` (the `chat.postMessage` reply stays as written) and reads the event with `next_event`; it asserts the ack through `wait_for_acks(1)` and `server.acks()` equal to `[{"envelope_id": "env-1"}]` instead of inside the task. Its other assertions are unchanged.

### 2.5 `tests/slack/rest.rs`

0. `slack_with_max_retry_wait(fake: &HttpFake, wait: Duration) -> Slack` (local to `rest.rs`, all seven callers are there): `slack_config(fake)` with `max_retry_wait = wait`, then `Slack::new`. It starts from `slack_config`, so the 1 s request timeout is unchanged.
1. The seven rate-limit tests use `slack_with_max_retry_wait(&fake, <the same duration>)`. Each keeps its own wait (2 s, 20 ms, 3 s, 5 s, 20 ms, 10 ms, 3 s), its timing assertion and its reply script. `api_base_trailing_slash_is_trimmed` and `timeout_and_oversize_response_are_transport_errors` keep building their own config.
2. `send_posts_escaped_text_with_notifications_disabled` and `send_accepts_2000_characters_that_escape_to_more` use `single_request_fields`; the first keeps its seven field assertions and `fields.len() == 7`, and its `requests[0].path` check takes its own lock after the helper returns (holding the old `requests` guard across the call would lock the same `std::sync::Mutex` twice on one thread). The second gains the one-request check the helper makes (stronger than before).
3. `valid_id_and_valid_channel_id_boundaries` and `valid_ids_reject_lower_case_letters_after_the_prefix` call `assert_id_cases(check: fn(&str) -> bool, cases: &[(String, bool)])` (local), which asserts `check(id) == expected` with `{id:?}` in the message. Every id and every expectation of the old asserts stays, including the three-prefix loop (`T`, `U`, `W` build the cases for `valid_id`); the length comments (8, 9, 20, 21) stay as comments beside their cases.
4. `send_rejects_bad_channel_ids_and_text_without_a_request` is unchanged.

### 2.6 Imports

The change orphans imports the developer removes (`-D warnings`): in `bots.rs` `next_json`, `send_json`, `ws_fake` and `form_fields`; in `provider.rs` `next_json`, `send_json`, `ws_fake`, `Duration` and `timeout`. `HttpReply` and `field` stay used in `bots.rs`. `watch.rs`'s `use` lines do not change.

### 2.7 Test names and count

`cargo test --test slack -- --list` shows the same 94 tests with the same names before and after (no test is added, removed or renamed; probed at the base: `94 tests`).

## 3. Out of scope

`tests/slack/watch.rs` beyond section 2.1 (its duplication, its two Large Methods, the 1,338-line size), `tests/slack/watch_envelopes.rs`, `tests/discord/`, any `src/` change, splitting `rest.rs`, table-driving `ensure_channel` or `auth_test`, the Low Cohesion finding at `rest.rs:1`, CodeScene configuration, any new test (the spec adds none; a behavior a mutant shows untested is recorded in `docs/verification-debt.md`).

## 4. Acceptance

Run from the checkout on `develop`, after the change (the suite passes in a hosted session with its ambient environment, per AGENTS.md; use `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`):
1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check` pass with no output (the judge: their exit codes).
2. `cargo test --test slack` passes and `cargo test --test slack -- --list` equals the list the developer saved from the base before editing (94 tests, same names).
3. `cargo test` (all suites) passes; the developer states the method of counting (sum of the `test result` lines).
4. `git status --short` lists only the five scope files (the architect, at review).
5. The architect's `scripts/codescene-count.sh scan --index` and `compare` against `target/scratch/base-3j71` report no new rule and function pair in the five files; the spec does not predict which findings clear (Large Assertion Blocks is relative to the whole file; see 3j70 and 3j71) and the architect lists afterwards, by rule and function, which findings stayed.
6. Every required test here is a contract test over unchanged `src/`: it passes on the base, so there is no red phase. The ack assertions in section 2.3 item 4 and 2.4 item 2 are new in effect (they ran inside the spawned task before); the tester shows each is live by the wrong-id and last-ack mutants of section 5.

## 5. Mutation check (tester, scratch snapshot, bounded as in AGENTS.md)

The developer names, for each behavior below, the repo test that fails on a mutant; the tester reruns them. Mutants break production code in a scratch snapshot only:
- `src/slack/watch.rs` `forward_envelope` (line 283): the ack carries a constant or wrong `envelope_id`. On the base the tests that wait for forwarded events (for example `human_escaped_mention_is_delivered_with_unescaped_text` and `send_and_watch_forward_through_the_provider_trait`) pass, because the assertion lives in the spawned task; after the change `assert_acked` or the provider test's ack assertion fails with a message. This is the liveness check for the moved assertions.
- the same site: no ack for a forwarded event (the last envelope's ack is missing: `wait_for_acks` fails after the change; an earlier missing ack fails by `next_event` timeout both before and after, because `acking_server` waits for each ack).
- `src/slack/watch.rs` `decode_envelope` line 352: replace `allowed_bots.iter().find(|bot| bot.user_id == user)?` by a lookup that always succeeds (for example `allowed_bots.first()?` with a non-empty list) or use `user` as the name: the unlisted bot of `unlisted_bot_is_dropped_and_empty_allowlist_drops_all_bots` then comes through as `from unlisted bot`.
- `src/slack/watch.rs` `mentions_only_others`: always false.
- `src/slack.rs` `escape_text` and `send_tagged`: drop the escape; drop the `<@id>` prefix.
- `src/chat_http.rs`: `MAX_RETRIES` 3 to 4; ignore the `Retry-After` header.
- `src/slack.rs` `valid_id` and `valid_channel_id`: the minimum and maximum length bounds by one.
- `src/slack.rs` `ensure_text_channel` error for a non-member and for an archived match.
Each row says isolated (a path that does not re-execute the binary). A survivor is named equivalent, unobservable, no seam or gap.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `bots.rs` `message_envelope` is `watch.rs` `message_envelope` plus an optional `bot_id` | `bots.rs:16-44`, `watch.rs:56-73` | read |
| `ws_fake` spawns the handler, so an assertion in it does not fail the test thread | `tests/common/fake_discord.rs:201-224` | read |
| `acking_server` sends `hello`, then each envelope and records each ack; the ack is `{"envelope_id": id}` | `watch.rs:100-119`, `watch.rs:142` | read |
| `ChatProvider::watch` returns the same `Watch` type `next_event` takes | `src/slack.rs:367`, `src/slack.rs:429`, `watch.rs:38` | read |
| Baseline `cargo test --test slack`: 94 passed, 0 failed | | probed at `008ccd4` (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`) |
| `rate_limited`, `channel_entry` and `channels_reply` are used only in `tests/slack/` | | probed (`rg` across `tests/`, only `tests/slack/{main,rest,provider}.rs` use them) |
| Seven rate-limit tests set `max_retry_wait` after `slack_config` | `rest.rs:389, 404, 423, 438, 454, 470, 486` | read |
| `slack_with_bots` has six callers and the old struct literals are four (122, 168, 226, 364) | `bots.rs` | read |
| `message_envelope` and the `acking_server` items are the only things `bots.rs` and `provider.rs` need from `watch.rs` beyond those already `pub(super)` | `watch.rs` | read |
| `acking_server` waits for each envelope's ack before it sends the next; `forward_envelope` acks every envelope after `decode_envelope` | `watch.rs:108-112`, `src/slack/watch.rs:276-287` | read |
| The `--list` count is 94 and per-file test attributes are 8 (`bots.rs`), 14 (`provider.rs`), 36 (`rest.rs`) | | probed (`--list`; `rg -c` on the attributes) |
| No other module calls `slack_with_bots`, `from_bot`, `existing_channel_error` or `assert_id_cases` | `tests/` | probed (`rg`, no hit outside the files above) |

## 7. Order of operations

A test-only refactor: no validation, authorization or external side effect beyond the fakes each test already starts; a failing edit leaves the tree unstaged for the architect. The developer works in the checkout, leaves everything unstaged and uncommitted, and writes the plan to `target/scratch/3j72-dev-plan.md`.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning, working and advisor models Gemini 4 Hydrogen (Medium) as it reported; tester harness `omp`, model `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: CodeScene `scripts/codescene-count.sh scan --index` of the staged tree (tree `c583964301a59bb6412805de531586978a1a73e4`) against base `008ccd4` (tree scan `target/scratch/base-3j71`): 667 to 661 (src 32 to 32, tests 615 to 609, other 20); no added rule and function pair. Cleared: `bots.rs` Excess Number of Function Arguments 1 to 0 and Code Duplication 6 to 5, `provider.rs` Code Duplication 2 to 0, `rest.rs` Large Assertion Blocks 6 to 4. Stayed: `rest.rs` Low Cohesion, Code Duplication 7 (the seven rate-limit tests are still near-twins of named behaviors; the retry-wait helper cleared none of them and is kept because it removes a real repeated block, not for the count), Large Assertion Blocks 4; `bots.rs` Code Duplication 5. Fresh checks by the architect: `cargo fmt --check`, `git diff --cached --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --test slack` (94 tests, same names as the base) and full `cargo test` (2089 passed, 0 failed, 3 ignored, the same total the developer reported; counted as the sum of the passed fields of the `test result` lines). Architect mutants on the checkout, restored by checksum: retry wait cap removed (`rate_limit_wait_is_capped_by_max_retry_wait`), uppercase test relaxed to alphabetic (`valid_ids_reject_lower_case_letters_after_the_prefix`), mention tags reversed (`send_tagged_formats_multiple_tags_in_order_and_rejects_empty_or_invalid_id`): all three killed. Tester: 13 production mutants killed (wrong ack id on the first and the last envelope, allowlist lookup, mention rule, escape, mention prefix, `MAX_RETRIES`, `Retry-After`, id length bounds, archived and non-member errors); two probes on the test helpers survived, classified unobservable: the one-request check of `single_request_fields` relaxed to at least one (only a mutation of the test itself; the old send tests asserted one request too, so the behavior is pinned) and the 1 s request timeout of `slack_with_max_retry_wait` raised to 30 s (no rate-limit test depends on a timeout). Neither is a production gap, so nothing goes to `docs/verification-debt.md`.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | the Why and Acceptance claimed the moved ack assertions give a clear failure for a missing ack, and the mutant listed (no ack for a dropped envelope) cannot reach them: `acking_server` waits for each ack before it sends the next, so it fails by timeout before and after (architect did not walk the mutant through the fixture) | Why, Acceptance and mutants reworded to a wrong ack id and a missing last ack |
| Draft review | consultant | `slack_with_max_retry_wait` called shared by more than one module, all seven callers are in `rest.rs` | helper local to `rest.rs` |
| Draft review | consultant | `assert_id_cases` took `(String, bool)` yet the spec said the length comments move into case labels; "12 unlabelled asserts" at `rest.rs:554` was 16 (24 runs) | comments stay beside the cases; count corrected |
| Draft review | consultant | orphan imports after the change not named, `-D warnings` would fail | spec 2.6 lists them |
| Draft review | consultant | per-file test counts written from recall were wrong (bots 8 not 6, provider 14 not 15, rest 36 not 30) | corrected from `rg -c` and `--list` (94) |
| Draft review | consultant | `single_request_fields` strengthens one test and the path check must take a fresh lock | stated in 2.5 item 2 |
| Draft review | consultant | the allowlist mutant "skip the lookup" was not an edit | made concrete (`first()` lookup or the user id as the name) |
| Draft review | consultant | the table loop for `send_rejects_bad_channel_ids_and_text_without_a_request` only adds a label; made for the finding | cut from the spec (`cs-driven`, not done) |
| Tester pass | tester | harness incidents (a sed brace escape, a perl delimiter, a relative path, a pipefail before restore), all scratch-only, recovered, plus two provider ack mutants not independently rerun (the developer's kills stand) | recorded |
| Architect review | architect | none in the diff: five files, the spec's items only | no problems found in the diff |

Change tags: `watch.rs` visibility, reuse of `message_envelope` and `acking_server` in `bots.rs` and `provider.rs`, `from_bot`, `assert_acked`, `slack_with_bots` over name and id pairs, `single_request_fields`, `existing_channel_error`, `slack_with_max_retry_wait`, `assert_id_cases`: `engineering` (the ack assertions run in the test thread instead of a silent spawned task; one `message_envelope` instead of three; the id tests name the failing id). Marginal: `existing_channel_error` has two callers, and `assert_id_cases` in the lower-case test is two calls of two cases, which reads about as directly as the four asserts it replaced; kept because the failure message names the id. No `cs-driven` change was made.
