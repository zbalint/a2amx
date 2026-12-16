# Spec 3j78: Slack REST tests split by what they pin, repeated 429 setup gets a name

## 0. Status

LOCKED. Context `a2amx-slack-rest-tests-3j78-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `5686197`. Test-only.

Scope (may be edited): `tests/slack/rest.rs`; new `tests/slack/rest/calls.rs`, `tests/slack/rest/channels.rs`, `tests/slack/rest/send.rs`, `tests/slack/rest/rate_limit.rs`, `tests/slack/rest/identifiers.rs`.
Does not touch: `src/`, `tests/common/`, `tests/slack/{main,bots,provider,watch,watch_envelopes}.rs` and `tests/slack/watch/` (nothing outside `rest.rs` imports from it: `rg "rest::" tests/slack` has no hit).

## 1. Why

`tests/slack/rest.rs` (601 lines, 36 tests) has 12 CodeScene findings at base `target/scratch/base-3j77`: Low Cohesion (file), 4 Large Assertion Blocks (lines 16, 134, 317, 340), 7 Code Duplication (221, 235, 393, 406, 436, 450, 478). It mixes five concerns: what a reply becomes, channel lookup and creation, `send`, the 429 retry rules and the id validators. Same cure as 3j74 to 3j77: split by concern, name the repeated shape, and say what each test pins.

Lessons carried from 3j77: a split cannot clear a finding that comes from a shared fixture, and duplication moved into a child stays duplication; the expected stays are named in §3. The finding count may therefore fall less than 12.

Alternatives rejected: a builder for `channels_reply` and `channel_entry` (they live in `main.rs`, shared with `provider.rs`, out of scope); a table over the `ensure_channel_*` error cases (two named tests become one row each: the opposite of the project rule); a helper for the two-line `http_fake` + `slack_for_http` opening (a pass-through).

## 2. Target shape

`rest.rs` keeps only `use super::*;`, `mod calls; mod channels; mod send; mod rate_limit; mod identifiers;` and `debug_output_redacts_the_token` (a config test with no fixture). Each child has `use super::*;`.

| Module | Tests (base lines) | Count |
| --- | --- | --- |
| `calls.rs` | what a call sends and what a reply becomes (`#[test]` attribute lines at base): 15, 48, 68, 81, 94, 116, 126, 491, 507, 523 | 11 (10 plus the request-shape test) |
| `channels.rs` | `ensure_channel`: 133–314; owns `ensure_after_listing_one_channel` | 12 |
| `send.rs` | `send`: 316–390 | 4 |
| `rate_limit.rs` | 429 handling: 392–489; owns `slack_with_max_retry_wait` | 7 |
| `identifiers.rs` | `valid_id`, `valid_channel_id`: 549–589; owns `assert_id_cases` | 2 |

Split inside tests (each new test pins one behavior and its name says which):
- `auth_test_returns_team_and_bot_user` keeps lines 17–29 only (identity). New `requests_are_form_posts_with_the_bot_token_and_user_agent`: the same fake and call, then the request checks of lines 30–45 (`len == 1`, method, path, the three headers). The three headers are compared in one `assert_eq!` of an array of `(name, value)` pairs, not three asserts.
- The list-call form asserts (base 146–151: path, `types`, `exclude_archived`, `limit`, no `cursor`) move from `ensure_channel_returns_an_existing_member_channel_without_creating` into `ensure_channel_follows_the_cursor_across_pages` (base 155), which already pins the cursor on both pages: for each of its two requests the path is `/conversations.list` and `form_fields(&body)`, sorted, equals the sorted literal of `types=public_channel`, `exclude_archived=false`, `limit=200` (plus `cursor=page2` on the second request). The first request equality pins that no `cursor` is sent on page 1, as line 151 did; the two `field(.., "cursor")` asserts at 170–174 are subsumed. The existing-channel test keeps its result assert and `requests.len() == 1`. No new test: a copy of the fixture would add duplication.
- New helper in `channels.rs`, the shape `provider.rs:161 existing_channel_error` already has: `async fn ensure_after_listing_one_channel(archived: bool, member: bool) -> Result<String, SlackError>`: `http_fake(vec![channels_reply(vec![channel_entry("C11111111", "agent", archived, member)], None)])`, `slack_for_http`, `slack.ensure_channel("agent").await`, and asserts the fake recorded exactly 1 request before returning. The two tests at base 221 and 235 call it and keep their own expected `SlackError::Channel(..)`. Three steps and two callers, not a pass-through.
- `send_posts_escaped_text_with_notifications_disabled`: the 7 field asserts become one: `fields` sorted equals the sorted literal of the 7 expected pairs (`form_fields` returns `Vec<(String, String)>`: convert the literal rows with `.map(|(k, v)| (k.to_string(), v.to_string()))`, the same way in both places) (channel, escaped text, mrkdwn false, parse none, link_names false, unfurl_links false, unfurl_media false). It subsumes `fields.len() == 7`. The path assert stays.
- `send_rejects_bad_channel_ids_and_text_without_a_request`: the four `assert_eq!` become one loop over a table of `(String channel, String text, &str expected_field)` rows (the long text is an owned `String`), the failing row named in the assert message; one loop is right here because the test is already one behavior (a bad argument sends nothing) and `ensure_channel_rejects_bad_names` at base 294 uses the same pattern; the empty-request-list assert stays after the loop.

New helper in `rate_limit.rs`: `async fn elapsed_sending_after(limited: HttpReply, cap: Duration) -> Duration`: builds `http_fake(vec![limited, HttpReply::json(200, json!({"ok": true}))])`, `slack_with_max_retry_wait(&fake, cap)`, times `slack.send("C12345678", "hi").await.unwrap()`, asserts the fake recorded exactly 2 requests, returns the elapsed time. The six tests at base 393, 406, 418, 436, 450, 478 call it and keep their own bounds (`>=` and `<` exactly as at base). The 429-gives-up test keeps its own four-reply setup.

Meaning changes, named: the tests at 406, 436, 450 and 478 gain the 2-request assert (stronger, same fixture); no assert is removed or loosened.

Test count: `cargo test --test slack -- --list` 96 to 97 (rest 36 to 37). Module prefixes ignored, the list differs by exactly the one new name `requests_are_form_posts_with_the_bot_token_and_user_agent`.

## 3. Out of scope and expected stays

`src/`; `main.rs` helpers (`channels_reply`, `channel_entry`, `rate_limited`, `slack_config`, `form_fields`, `field`); shortening any timing.

Findings the architect expects to remain, recorded as accepted and not chased, each by test: the shared opening (`http_fake`, `slack_for_http`, `auth_test().await.unwrap()`) of `auth_test_returns_team_and_bot_user` and `requests_are_form_posts_with_the_bot_token_and_user_agent` in `calls.rs`; and any similar two-line `http_fake` + `slack_for_http` openings that remain between tests in `channels.rs` (the 221 and 235 pair is cleared by the helper). A new duplication not on this list is a finding to report, not to silence. Low Cohesion on `rest.rs` goes with the split. If a Large Assertion Block remains after the rewrites above, the developer runs the probe (`CS_DISABLE_VERSION_CHECK=1 cs check --file-name <path> < <path>`, for every new file, not only `send.rs`), reports it, and the architect decides; the developer does not add a helper to clear it.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test slack`: 97 passed, 0 failed. Full `cargo test --no-fail-fast` passes with the tester idle (a daemon-startup flake under load is rerun once).
3. `--list` comparison as in §2.
4. `wc -l` of every new file under 1,000 (none expected over 300).
5. The architect stages every file, the new ones included, then runs `scripts/codescene-count.sh scan --index` (it scans the staged tree) against `target/scratch/base-3j77`: findings of `tests/slack/rest.rs` cleared except §3; every new file's findings listed; none added beyond §3.
6. Every `assert*` of the base appears in the result, in its test or subsumed by the sorted-equality asserts of §2; no `contains` becomes looser.
7. Tester mutation pass in a scratch snapshot (AGENTS.md bounds, no ulimit command): the behaviors pinned: auth identity and ids, bearer token, user agent, form content type, API error code and the 64-character boundary, `unknown` code, non-JSON, status 500, 302, timeout, oversize, base trailing slash, list form fields, cursor, create call, `name_taken` relist once, page bound 50, name validation, send field set and escape, the 2,000-character bound counted in characters, no request on a bad argument, `Retry-After` header used and capped, body hint ignored, `inf` falls back to 1 s, three retries then 429, id length bounds and case rules, token redaction.

## 5. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| rest.rs has 36 tests; the slack binary 96 | `cargo test --test slack -- --list` (96; `^rest::` 36) | probed |
| nothing outside `rest.rs` imports from `rest` | `rg "rest::" tests/slack` no hit | probed |
| helpers used by rest tests but defined in `main.rs`: `channel_entry`, `channels_reply`, `rate_limited`, `slack_config`, `slack_for_http`, `form_fields`, `field`, `single_request_fields` | `tests/slack/main.rs:17–140` | read |
| `slack_with_max_retry_wait` is used only by the 7 rate-limit tests, `assert_id_cases` only by the 2 id tests | `tests/slack/rest.rs:3, 9` and call sites | read |
| `debug_output_redacts_the_token` uses no fixture | `rest.rs:591–601` | read |
| `RecordedRequest.headers` is a `HashMap<String,String>` (names lower-cased by the fake) | `tests/common/fake_discord.rs:48` | read; developer confirms the `headers[name]` keys are lower case, as the base asserts use |
| `provider.rs:161 existing_channel_error(archived, member)` is a two-caller helper of the same shape as `ensure_after_listing_one_channel` | `tests/slack/provider.rs:161–185` | read (consultant found it) |
| `form_fields` returns `Vec<(String, String)>` | `tests/slack/main.rs:88` | read |
| findings list at base | `target/scratch/base-3j77/findings.tsv` | read (12 rows for rest.rs) |

## 6. Order of operations

Test-only; no file system or authorization effect beyond temp fakes. The developer leaves changes unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/slack/rest.rs` 601 lines to a 24-line parent (`debug_output_redacts_the_token` plus the module list) and `rest/{calls,channels,send,rate_limit,identifiers}.rs` (185, 199, 79, 77, 49 lines). Tests 96 to 97 (one new, `requests_are_form_posts_with_the_bot_token_and_user_agent`). Architect fresh checks on the staged tree: fmt, clippy, `git diff --cached --check`, full `cargo test --no-fail-fast` 2132 passed, 0 failed, 3 ignored. CodeScene against `base-3j77`: 616 to 604; all 12 `rest.rs` findings cleared (Code Duplication 7, Large Assertion Blocks 4, Low Cohesion 1), none added; the shared-opening duplication §3 predicted for `calls.rs` did not appear.

Mutants: developer ran its own bounded checks; tester 34 mutants, 31 killed, 1 equivalent (`retry_body`: Slack passes no body hint and the JSON numeric parse of the body is a no-op), 2 gaps (below), both closed here; architect: the two gap mutants killed after the fix, `src/slack.rs` restored by checksum. No survivor goes to `docs/verification-debt.md`.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Claude) | the new request-shape test copied the `auth_test` fixture and the list-form test copied the existing-channel fixture, adding duplication §3 did not name (architect miss) | list-form asserts moved into the existing paging test; the copied-opening stay for `calls.rs` named by test |
| Draft review | consultant | rejecting a helper for base lines 221 and 235 as a "pass-through" was false: `provider.rs:161 existing_channel_error` has the same shape and two callers (architect miss) | `ensure_after_listing_one_channel` adopted |
| Draft review | consultant | `responses.rs` named for replies only but holds what a call sends; mixed line-number convention; staged-tree note for `scan --index`; type of the sorted-equality literal; rationale for the `send` table | renamed `calls.rs`; conventions and notes stated in the spec |
| Tester pass | tester | gap in committed test: the unknown-code test used `Bad Code!` (space), so allowing `!` in an API code survived | `invalid!` row added (architect, tiny edit), mutant killed |
| Tester pass | tester | gap in committed test: `debug_output_redacts_the_token` did not check each token marker | now asserts the app token is absent and exactly two `<redacted>` markers; mutant killed |
| Tester pass | tester | three harness failures before valid mutants (wrong restore path, unescaped replacement) | reported by the tester, no mutant credited from them; rerun valid |
| Architect review | architect | first full `cargo test --no-fail-fast` showed 1 failure (2131 passed) while the CodeScene scan ran; the failing test was not captured | rerun with the log kept and the machine quiet: 2132 passed, 0 failed; not identified, treated as a load flake of the kind recorded in 3j77 |

Change tags: the five-module split, `elapsed_sending_after`, `ensure_after_listing_one_channel`, the sorted-equality asserts, the table in `send_rejects_bad_channel_ids_and_text_without_a_request`: `engineering` (each replaces a shape written 3 to 7 times or a run of seven field asserts with one exact statement of the request). No `cs-driven` change. Remaining design note: the three expected list-form pairs are written for page 1 and page 2 in `channels.rs`; page 2 could be built from page 1, left as is because it reads plainly and CodeScene scores every new file 10.00.
