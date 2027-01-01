# Spec 3j262: typed stages in the Slack Web API client

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-3j262-slack-types`.
Public test seams: `a2amx::slack::Slack` and its `ChatProvider` impl against the fake HTTP
server of `tests/slack`.

**Scope:** `src/slack.rs`, `tests/slack/rest/send.rs`, `tests/slack/rest/calls.rs`. Does not
touch `src/slack/envelope.rs`, `src/slack/watch.rs`, `src/gateway.rs`, `src/chat.rs`,
`src/chat_http.rs` or any other file.

## 1. Why

CodeScene reports `String Heavy Function Arguments` on `src/slack.rs`: the private stages pass
the token and method name, channel names, channel ids and message text as bare strings. The
types below say what each one is: which Web API method is called and which of the two tokens
authorises it, that a channel name was already checked, and that a message text is already
escaped and mention-prefixed. Rejected: moving the validators to another module (it moves the
string arguments, it does not type them); only the method type (probed: the finding stays).

## 2. `src/slack.rs`

The public signatures of `Slack` (`auth_test`, `ensure_channel`, `send`, `send_tagged`,
`watch`, and the crate-visible `open_connection`) and the `ChatProvider` impl do not change. Errors, request paths,
headers, form fields and their order do not change.

New private items:

```rust
/// A Web API method this client calls; each one is authorised by one of the two tokens.
#[derive(Clone, Copy)]
enum WebApi { AuthTest, ListChannels, CreateChannel, PostMessage, OpenConnection }

impl WebApi {
    fn method(self) -> &'static str;                  // auth.test, conversations.list,
                                                      // conversations.create, chat.postMessage,
                                                      // apps.connections.open
    fn token(self, config: &SlackConfig) -> &str;     // app token for OpenConnection only
}

/// A channel name Slack accepts.
struct ChannelName(String);                           // parse(&str) -> Result<Self, SlackError>

/// Message text as it goes on the wire: escaped, with any mentions in front.
struct PostText(String);                              // plain(&str) -> Self
                                                      // tagged(&[String], &str) -> Result<Self, SlackError>
```

- `call(&self, api: WebApi, form)` replaces `call(&self, token, method, form)`.
- `ensure_channel` parses the name with `ChannelName::parse` (same `valid_channel_name` rule,
  same `Invalid("channel")`) before spawning; `ensure_channel_blocking`,
  `find_channel_blocking`, `create_channel_blocking` and `check_channel_entry` take
  `&ChannelName`.
- `send` keeps its two checks before the spawn, in their order (channel id first, then text).
  `send` and `send_tagged` each keep their own `spawn_blocking` with the same
  `.map_err(|_| SlackError::Transport("task"))?`.
- `PostText` is built **inside** each blocking closure, and the closure then calls
  `post_blocking`: `PostText::plain(&text)` for `send`,
  `&PostText::tagged(&user_ids, &text)?` for `send_tagged`. The user-id check and the escaping
  stay on the blocking task, so a bad user id is still reported by that task (a task that is
  cancelled or panics still yields `Transport("task")`) and rendering stays off the async
  worker.
- `post_blocking(&self, channel: &ChannelId, text: &PostText)` replaces `post_message`.
  `send_blocking` and `send_tagged_blocking` are removed. There is no new async method.
- `ChannelId` is `crate::gateway::ChannelId`, which does not validate. `send_tagged` still
  checks neither the channel id nor the text; do not add a check. The asymmetry is current
  behaviour.
- `PostText::tagged` rejects an empty or invalid user id list with `Invalid("user_id")` before
  anything is sent.

## 3. Tests (write first; all three pass on the current code)

1. `tests/slack/rest/calls.rs`: the `conversations.list`, `conversations.create` and
   `chat.postMessage` requests carry `Bearer test-token`, the bot token. Assert the
   `(path, authorization)` pairs as one ordered list.
2. `tests/slack/rest/send.rs`: `send_tagged("not-a-channel", ["UOWNER123"], "")` posts
   `channel` = `not-a-channel` and `text` = `<@UOWNER123> ` to `/chat.postMessage`, with
   `mrkdwn=false`, `parse=none`, `link_names=false`, `unfurl_links=false`,
   `unfurl_media=false`. Compare the fields unsorted, in this order: `channel`, `text`,
   `mrkdwn`, `parse`, `link_names`, `unfurl_links`, `unfurl_media`.
3. `tests/slack/rest/send.rs`: `send("bad", "")` is `Invalid("channel")` and no request is
   made (pins which check comes first).

No existing test or assertion changes.

## 4. Out of scope

The public validators, `SlackError`, the watch and envelope modules, the Discord client,
`ChatProvider`, backlog items, any other CodeScene finding.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `CS_DISABLE_VERSION_CHECK=1 cs check --file-name src/slack.rs < src/slack.rs` reports no
  finding; the same command for the two test files reports no new finding. The architect
  compares `codescene-count.sh` scans of the staged tree and of the base: the one
  `src/slack.rs` finding gone, none added. A finding that appears goes to the architect as a
  design question, not into a workaround.
- `src/slack.rs` stays under 1,000 lines.

Mutation (tester, scratch snapshot): `token` returns the bot token for every method; returns
the app token for `ListChannels`, `CreateChannel` or `PostMessage`; two `method` strings
swapped; `send_tagged` validates the channel id; `PostText::plain` does not escape;
`PostText::tagged` does not escape the body or drops the user-id check; `ChannelName::parse`
accepts anything; `send` checks the text before the channel id. Each must fail a named test.
All mutants are isolated (none reaches a path that re-executes the binary).

## 6. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| `send` checks channel id, then text, before spawning; `send_tagged` checks only user ids, inside the blocking task; both escape inside it | `src/slack.rs` `send`, `send_tagged`, `send_blocking`, `send_tagged_blocking` | read |
| `ChannelId` is unvalidated and converts from `&str` | `src/gateway.rs:18-38` | read |
| Only `apps.connections.open` uses the app token | `src/slack.rs`, five `call` sites | read |
| `send` form, escaping and rejections are pinned | `tests/slack/rest/send.rs` | read |
| Channel-name rejection is pinned | `tests/slack/rest/channels.rs` `ensure_channel_rejects_bad_names` | read (name and assertion line) |
| User-id rejection and tagged escaping are pinned | `tests/slack/bots.rs:186-236` | read |
| The bot token is pinned for `auth.test` only, the app token for `apps.connections.open` | `tests/slack/rest/calls.rs:21`, `tests/slack/watch/credentials.rs:182` | read and `rg Bearer` |
| The §2 shape scores 10.00 | scratch copy of `src/slack.rs` with the whole production change | probed; not compiled, and the §3 tests were not part of the probe |

## Amendment 1

The tester pass found that adding a length check to `send_tagged` passes every test, although §2
says it checks no text. One more test in `tests/slack/rest/send.rs`, passing on the current and on
the new code: `send_tagged` to `C12345678` with `["UOWNER123"]` and a text of
`MAX_CHAT_CHARS + 1` times `x` returns `Ok` and posts `text` = `<@UOWNER123> ` followed by that
whole text, in one request. A length check added to `send_tagged` must fail it.

Second test, in the same file: `ensure_channel(" agent ")` is `Invalid("channel")` and no request
is made. A `ChannelName::parse` that trims before validating must fail it. Nothing else changes;
the §5 acceptance applies again.

## Amendment 2

Amendment 1 put a third copy of the seven-field post form into `tests/slack/rest/send.rs`, and
CodeScene reports `Code Duplication` there. The copies are one fact, the form of a
`chat.postMessage` request, so they get one name:

- In `send.rs`, add `fn post_fields(channel: &str, text: &str) -> Vec<(String, String)>`
  returning the seven fields in wire order, with the five fixed values as literals.
  `send_posts_escaped_text_with_notifications_disabled` (still sorting both sides, same channel
  and text literals), the §3 tagged test (unsorted) and the overlong tagged test build their
  expected form from it; the overlong test compares the whole form. This allows the one edit to
  the existing test's `expected` value and nothing else in it.
- Move `ensure_channel_rejects_surrounding_spaces_without_a_request` to
  `tests/slack/rest/channels.rs`, beside the other channel-name tests.

Scope gains `tests/slack/rest/channels.rs`. Probed: both files score 10.00 in this shape.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex; developer Gemini Helium (Medium), one
model for planning, working and advisor; tester `deepseek-v4.1-flash` (high) on OMP, advisor
model not exposed. BLOCKED cycles: 0. Amendments: 2.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Codex) | The draft moved the user-id check and escaping out of `spawn_blocking`, which changes the error of a cancelled task and moves rendering onto the async worker | Rendering stays inside each closure; no new async method |
| Draft review | consultant (Codex) | No test pinned that `send` checks the channel id before the text; `open_connection` was described with the wrong visibility | Third §3 test added; text corrected |
| Implementation | developer (Gemini) | Reported 76 suites and 2457 tests; the run had 77 and 2459 (the custom test binary was not counted) | Confirmed by the tester's and the architect's runs |
| Tester pass | tester (DeepSeek) | A length check added to `send_tagged` passed every test, against §2 | Amendment 1: a named test |
| Tester pass | tester (DeepSeek) | A channel-name parse that trimmed spaces passed every test | Amendment 1: a named test |
| Implementation | developer (Gemini) | Amendment 1's test made a third copy of the post form (`Code Duplication`) and put a channel-name test in `send.rs` | Amendment 2: `post_fields`, test moved to `channels.rs` (`engineering`) |
| Tester pass | tester (DeepSeek) | Thread placement and the join-error text have no test seam | `docs/verification-debt.md` |

Design read (consultant, before lock): `WebApi`, `ChannelName` and `PostText` are `engineering`.

Result: `codescene-count.sh` compare of the staged tree against `d82f90e` goes from 78 to 77
findings, the `String Heavy Function Arguments` of `src/slack.rs`, none added. Architect's run:
77 suites, 2461 passed, 0 failed, 3 ignored; clippy and fmt clean; mutants (trim, tagged length
check, swapped form fields) killed by the named tests.
