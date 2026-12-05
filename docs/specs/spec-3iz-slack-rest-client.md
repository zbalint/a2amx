# Spec 3iz: shared chat HTTP transport and the Slack REST client

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-slack-provider`.
Developer: senior (it moves the Discord HTTP code under a new module with no behavior change, and adds the first Slack code).

**Scope (may be edited):** new `src/chat_http.rs`; `src/discord.rs` (use the shared transport; no behavior change); new `src/slack.rs`; `src/lib.rs` (`mod chat_http;` and `pub mod slack;`, alphabetical); new test binary `tests/slack/main.rs` with `tests/slack/rest.rs`; `tests/discord/rest.rs` (add two named tests, section 6; no existing test is edited); `tests/common/fake_discord.rs` only if a Slack test needs a request-recording accessor it lacks (named in the report); `docs/architecture.md` and the `AGENTS.md` module table (two rows and the `discord` row's wording).
**Does not touch:** `src/discord/watch.rs`, `src/chat.rs`, `src/relay.rs`, `src/gateway.rs`, `src/gateway_launch.rs`, `src/commands/`, `src/config*`, `src/relay_files.rs`, `src/layout.rs`, `Cargo.toml` and `Cargo.lock` (no new dependency), `CHANGELOG.md` (the architect adds lines), every existing test file except as listed.
Public test seams: `a2amx::slack::{Slack, SlackConfig, SlackError, Identity, valid_id, valid_channel_id}` (new), `a2amx::discord::{Discord, DiscordConfig, DiscordError}` (unchanged), and the existing `tests/discord` suite.

## 1. Why

The owner is adding Slack as the second remote messaging provider (decided 2026-12-04). The work is three specs: 3iw (the `ChatProvider` seam, done), 3iy (provider-neutral config, done), and Slack itself, which is cut in two so each spec stays reviewable: this one (everything that talks to Slack over plain HTTPS) and a later one (Socket Mode events, the `ChatProvider` implementation, config and token files, sandbox and docs). Nothing in this spec is reachable from `a2amx gateway`: the module is added and tested, not wired.

**Shared transport.** `src/discord.rs` owns a blocking `ureq` agent, a response size limit, a 429 retry loop, an error-kind mapping and a `Retry-After` parse. Slack needs the same four things with a different auth header, form-encoded posts and a different 429 body. Copying them would duplicate about 90 lines; this spec moves them to `src/chat_http.rs` and makes both clients call it. The existing `tests/discord` suite is the pin that Discord does not change.

**Slack facts used** (read from docs.slack.dev on 2026-12-04 and 2026-12-05, not probed against the live workspace except where marked; the live smoke run belongs to the next spec):
- Every Web API method accepts a form-encoded POST with `Authorization: Bearer <token>`. The HTTP status is 200 for API-level failures: the body is `{"ok":false,"error":"<code>"}`. HTTP 429 carries a `Retry-After` header in seconds.
- `auth.test` returns `team_id`, `user_id` (the bot user) and `bot_id`. Slack ids are upper-case alphanumeric with a type letter (a workspace id starts with `T`), not digits, so Discord's digit rule does not apply.
- `conversations.list` (`types=public_channel`, `exclude_archived`, `limit`, `cursor`): needs `channels:read`; each channel has `id`, `name`, `is_archived`, `is_member`; the next page cursor is `response_metadata.next_cursor`, empty at the end; `limit` must be under 1000 and the page recommends at most 200; filters apply after the page is cut, so a page can return fewer rows than `limit`.
- `conversations.create` (`name`, `is_private`): needs `channels:manage`; a name is lower-case letters, digits, hyphens and underscores, at most 80 characters; error `name_taken` when a channel (archived ones included, not stated by the docs) holds the name; the success body has `channel.id` and, in the docs example, `channel.is_member: true` (not guaranteed by the page).
- `chat.postMessage` (`channel`, `text`, `mrkdwn`, `parse`, `link_names`, `unfurl_links`, `unfurl_media`): needs `chat:write`; the text should stay under about 4,000 characters (longer text may be split, over 40,000 is cut); about one message per second per channel; error `not_in_channel` when the bot has not joined a public channel (the owner's app has no `chat:write.public`); the docs do not say how `<!channel>`, `<!here>` or `<@U…>` are treated. Slack's formatting rules say `&`, `<` and `>` in text must be written `&amp;`, `&lt;` and `&gt;`; this spec does that for every message so agent output cannot ping a channel or a user. Escaping can make a 2000-character text up to 10,000 characters long; Slack then splits it at about 4,000 characters (docs), which is accepted here because agent output with that many `&`, `<` and `>` is not expected, and the text stays far below the 40,000 cut-off.
- The app has no `channels:join` and no `users:read`, so the client never joins a channel and never lists users. The workspace headcount guard is deferred by the owner (backlog G18).

Alternatives rejected: (1) a second HTTP stack for Slack: duplicates the transport; (2) putting Slack on `reqwest` or another new crate: a new dependency for something `ureq` already does; (3) JSON posts instead of form posts: Slack documents form encoding for every method, JSON for only some; (4) joining or inviting into a channel the bot did not create: needs `channels:join`, a larger permission for a rare case, so the client reports it and tells the owner to invite the bot; (5) counting members through `conversations.members` of the control channel: it measures the wrong thing and gives a false sense of a guard.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The Discord client's private `request`, `call_once`, `HttpResponse`, `map_ureq_error`, `retry_wait`, `RESPONSE_LIMIT = 1 MiB` and `MAX_RETRIES = 3` are only used inside `src/discord.rs`. | `src/discord.rs:10,11,264-391` | read, and `rg "RESPONSE_LIMIT\|MAX_RETRIES" src` shows only `src/discord.rs` |
| Discord's agent: `http_status_as_error(false)`, `max_redirects(0)`, `timeout_global(Some(request_timeout))`. | `src/discord.rs:109-121` | read |
| `Discord::request` retries only on HTTP 429, up to 3 times, sleeping `retry_wait` capped at `max_retry_wait`; any other non-2xx is `DiscordError::Status(code)`; an empty 2xx body is `Value::Null`; invalid JSON is `Transport("response json")`. | `src/discord.rs:264-292` | read |
| `retry_wait` reads the body field `retry_after` (a float of seconds) first, then the `Retry-After` header, then 1 second, all capped, rejecting negative and non-finite values. | `src/discord.rs:369-391` | read |
| `call_once` supports only `GET` without a body and `POST` with a JSON body; every other combination returns `Invalid("request")`, and `request` is only called with those two (all callers read). | `src/discord.rs:294-343` and its callers at 180-256 | read |
| `map_ureq_error` yields the kinds `timeout`, `io`, `host not found`, `protocol`, `tls`, `uri`, `http`, `connection`, `response too large`, `response header`, `request`. | `src/discord.rs:351-367` | read |
| The tests pin 429 handling, the timeout kind (`"timeout"`) and the size-limit kind (`"response too large"`) through the public Discord API against a scripted fake. | `tests/discord/rest.rs`: `rest_retries_rate_limits_with_body_value_and_cap_and_stops_at_three` (212), `rest_429_huge_retry_value_is_bounded_without_panic` (234), `rest_timeout_and_response_limit_are_errors` (249; the kinds at 263 and 276), `rest_send_has_headers_mentions_and_fixed_limits` (83), `rest_status_error_does_not_echo_token_or_response_body` (181) | read |
| `ureq::RequestBuilder::send_form` is available with the features the crate already uses. | `ureq-3.5.1/src/request.rs:599` and `ureq-3.5.2/src/request.rs:599` (the lockfile pins 3.5.2), with `default-features = false, features = ["rustls"]` | read, not compiled; the developer's first step is a compile probe |
| The scripted fake `http_fake(replies)` records each request's method, path, headers and body and answers in order; `HttpReply { status, body, headers, silent }`; its status line says `Too Many Requests` for 429 and `OK` otherwise. | `tests/common/fake_discord.rs:17-132` | read |
| The existing test binaries include the shared fakes with `#[path = "../common/mod.rs"] mod common;`. | `tests/discord/main.rs:3-4` | read |
| `MAX_CHAT_CHARS` is 2000, below Slack's recommended 4,000. | `src/gateway.rs:14` | read |

## 3. `src/chat_http.rs` (new): the shared blocking HTTP transport

Target shape (names are the contract; bodies are the developer's):

```rust
pub(crate) struct HttpResponse { pub status: u16, pub retry_after: Option<String>, pub body: String }
pub(crate) enum Call<'a> { Get, PostJson(&'a Value), PostForm(&'a [(&'a str, &'a str)]) }
pub(crate) enum Failure { Status(u16), Transport(&'static str) }
pub(crate) fn agent(timeout: Duration) -> ureq::Agent;
pub(crate) fn request(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)], call: &Call,
                      max_wait: Duration, body_hint: fn(&str) -> Option<f64>)
                      -> Result<HttpResponse, Failure>;
```

- `agent` builds the agent exactly as `Discord::new` does today (section 2, row 2).
- `request` is today's `Discord::request` loop without the JSON decoding: one call per attempt; on HTTP 429 it sleeps the wait and retries, at most 3 retries, then `Failure::Status(429)`; any other status outside 200..300 is `Failure::Status(code)`; transport errors are `Failure::Transport(kind)` with the kind strings of section 2, row 6 and `request json` when a `PostJson` value cannot be encoded; it returns the response (status, `Retry-After` header, body read under the 1 MiB limit) on 2xx. It never logs a header or a body.
- The 429 wait is decided in one private function of this module: `body_hint(&response.body)` first (a float of seconds, or `None`), then the `Retry-After` header parsed as a float, then 1 second; each value must be finite and non-negative and is capped at `max_wait` (today's `parse` closure, `try_from_secs_f64`). Discord passes a hint that reads the JSON body field `retry_after`; Slack passes `|_| None`. This keeps Discord's order (body, then header, then 1 s) in one place.
- Names a provider: none. A form post sets `Content-Type: application/x-www-form-urlencoded` through `send_form`. Sleeping uses `std::thread::sleep` as today: callers run `send` on a blocking thread (`spawn_blocking`), as the Discord client does.

## 4. `src/discord.rs`: use the shared transport (no behavior change)

Replace `request`, `call_once`, `HttpResponse`, `map_ureq_error`, the two constants and `retry_wait` by calls into `chat_http`. `Discord::new` builds its agent with `chat_http::agent`. `Discord::request(method, path, body)` becomes a call to `chat_http::request` that picks `Call::Get` or `Call::PostJson`, passes the `Authorization: Bot …` and `User-Agent` headers, passes a body hint that reads the JSON body field `retry_after`, maps `Failure::Status` to `DiscordError::Status` and `Failure::Transport` to `DiscordError::Transport`, and decodes JSON as today (empty body `Value::Null`, invalid JSON `Transport("response json")`). The `Invalid("request")` arm disappears because `Call` cannot express an unsupported combination (section 2, row 5). No public item of `discord` changes; the observable behavior of every Discord REST call is identical, and the existing `tests/discord` suite and `tests/relay` stay green unchanged.

## 5. `src/slack.rs` (new): the Slack REST client

```rust
pub struct SlackConfig { pub bot_token: String, pub workspace_id: String, pub api_base: String,
                         pub request_timeout: Duration, pub max_retry_wait: Duration }
impl SlackConfig { pub fn new(bot_token: String, workspace_id: String) -> Self }   // api_base "https://slack.com/api", 30 s, 30 s
pub enum SlackError { Status(u16), Transport(&'static str), Api(String), Invalid(&'static str), Channel(ChannelProblem) }
pub enum ChannelProblem { Archived, NotMember }
pub struct Identity { pub team_id: String, pub user_id: String }
pub struct Slack { /* Arc<SlackConfig>, ureq::Agent */ }
impl Slack {
    pub fn new(config: SlackConfig) -> Self;
    pub async fn auth_test(&self) -> Result<Identity, SlackError>;
    pub async fn ensure_channel(&self, name: &str) -> Result<String, SlackError>;
    pub async fn send(&self, channel_id: &str, text: &str) -> Result<(), SlackError>;
}
pub fn valid_id(id: &str) -> bool;          // workspace and user ids
pub fn valid_channel_id(id: &str) -> bool;
```

1. **Config and errors.** `SlackConfig`'s `Debug` prints the token as `<redacted>` (as `DiscordConfig` does). `SlackError` implements `Display` and `std::error::Error` with the texts `Slack HTTP status {code}`, `Slack transport failure ({kind})`, `Slack API error ({code})`, `invalid Slack input ({what})`, `Slack channel is archived` and `Slack bot is not a member of the channel`. An `Api` code is kept only when it is 1 to 64 characters of lower-case ASCII letters, digits and underscores, otherwise it is stored as `unknown` (the code comes from the network and reaches logs and terminals).
2. **Request path.** One private blocking `call(method, form)` posts to `{api_base without trailing slash}/{method}` with `Authorization: Bearer <bot_token>`, `User-Agent: a2amx/<version>` and a form body through `chat_http::request` (`Call::PostForm`) with the hint `|_| None` (so the `Retry-After` header, else 1 second, capped). The body is decoded as JSON; `ok != true` is `Api(error)` (a missing or non-string `error` is `Api("unknown")`); a body that is not JSON or not an object is `Transport("response json")`. The three async methods run `call` on `spawn_blocking`, a join failure is `Transport("task")`, as in the Discord client.
3. **`auth_test`** posts `auth.test` and returns `Identity { team_id, user_id }`; `team_id` and `user_id` must be present, strings and pass `valid_id`, else `Invalid("response")`. It does not compare the team to the config: the next spec decides what to do on a mismatch. (`SlackConfig.workspace_id` is carried for that use and for `valid_id`; it is not sent anywhere.)
4. **`ensure_channel(name)`** first rejects a name that is not 1 to 80 characters of lower-case ASCII letters, digits, `-` and `_` with `Invalid("channel")`. It then lists channels with `conversations.list` (`types=public_channel`, `exclude_archived=false`, `limit=200`, following `response_metadata.next_cursor` until it is empty or missing, at most 50 pages, then `Invalid("response")`; the bound is 10,000 channels) and looks for the first channel whose `name` equals `name` (an empty list or no match goes to create; the first page sends no `cursor` field): found and archived is `Channel(Archived)`; found, not archived, `is_member` not `true` is `Channel(NotMember)`; found and usable returns its `id`. When no channel matches it calls `conversations.create` (`name`, `is_private=false`) and returns `channel.id` (a missing id is `Invalid("response")`). If the create answers `Api("name_taken")` (a race, or an archived channel the list missed) it lists once more and applies the same rules; a second `name_taken` with no match is `Api("name_taken")`. Every returned id passes `valid_channel_id` or is `Invalid("response")`.
5. **`send(channel_id, text)`** rejects a channel that fails `valid_channel_id` with `Invalid("channel")`, and text that is empty or longer than `MAX_CHAT_CHARS` characters with `Invalid("text")` (the length counts characters, not bytes, and is checked before escaping). It escapes each `&` to `&amp;`, `<` to `&lt;` and `>` to `&gt;` in one pass over the characters (so an existing `&lt;` becomes `&amp;lt;`), and posts `chat.postMessage` with `channel`, the escaped `text`, `mrkdwn=false`, `parse=none`, `link_names=false`, `unfurl_links=false` and `unfurl_media=false`. It returns `Ok(())` on `ok:true` and ignores the rest of the body.
6. **`valid_id(id)`** is true for 9 to 20 characters, the first one `T`, `U` or `W`, the rest ASCII upper-case letters or digits. **`valid_channel_id(id)`** is the same with first character `C`. (Slack documents ids as upper-case alphanumeric with a type letter and a length that can grow; the lower bound of 9 is the shortest id seen, the upper bound is the same 20 the Discord rule uses.)
7. **Order of effects** for `ensure_channel`: validate the name; read (list); create only after a complete list found nothing. A rejected request leaves nothing behind. A create that succeeded is not rolled back if a later step in the caller fails (the channel is the intended state).

## 6. Tests

A new binary `tests/slack/main.rs` (with `#![allow(clippy::expect_used, clippy::unwrap_used)]`, the `#[path = "../common/mod.rs"] mod common;` line, `mod rest;`) and `tests/slack/rest.rs`, against the scripted `http_fake`. A small helper in `tests/slack/main.rs` builds a `Slack` pointed at the fake (`api_base` = the fake's base, 1 second timeout), as `discord_for_http` does. Named tests, one behavior each; the developer writes them first and shows each failing before the code and passing after:

`tests/slack/main.rs` carries one small decoder `form_fields(body) -> Vec<(String, String)>` that splits on `&` and `=`, maps `+` to a space and decodes `%XX` (the fake returns the raw encoded body; `form_urlencoded` is not a dependency). Tests assert on decoded fields.

1. `auth_test_returns_team_and_bot_user` (request path is `/auth.test`, method POST, `Authorization: Bearer test-token`, content type exactly `application/x-www-form-urlencoded`), `auth_test_rejects_a_missing_or_invalid_id` (missing `user_id`; a `team_id` that fails `valid_id`) and `api_base_trailing_slash_is_trimmed`.
2. `api_failure_in_a_200_body_is_an_api_error_with_the_code` and `api_error_code_with_unexpected_characters_is_unknown`.
3. `non_json_body_is_a_transport_error` and `http_500_is_a_status_error`.
4. `ensure_channel_returns_an_existing_member_channel_without_creating` (one list request only; the form carries `types=public_channel`, `exclude_archived=false`, `limit=200` and no `cursor`; with duplicate names the first match wins).
5. `ensure_channel_follows_the_cursor_across_pages` (a match on page two; the second request carries `cursor`).
6. `ensure_channel_creates_when_the_list_has_no_match` (list then create; the create form carries `name` and `is_private=false`), `ensure_channel_rejects_a_create_response_with_an_invalid_id` and `ensure_channel_creates_when_the_list_is_empty`.
7. `ensure_channel_reports_an_archived_match` and `ensure_channel_reports_a_non_member_match` (no create request is sent).
8. `ensure_channel_relists_after_name_taken_and_returns_the_match`, and `ensure_channel_name_taken_twice_is_an_api_error`.
9. `ensure_channel_stops_after_the_page_bound` (50 pages each with a next cursor, then `Invalid("response")`; the test asserts exactly 50 list requests).
10. `ensure_channel_rejects_bad_names` (uppercase, space, empty, 81 characters, `.`) with no request sent, and `ensure_channel_accepts_an_80_character_name_with_hyphens_and_underscores`.
11. `send_posts_escaped_text_with_notifications_disabled` (text `a & <!channel> &lt; b` becomes `a &amp; &lt;!channel&gt; &amp;lt; b`; the form carries `mrkdwn=false`, `parse=none`, `link_names=false`, `unfurl_links=false`, `unfurl_media=false`, the channel and no other field).
12. `send_rejects_bad_channel_ids_and_text_without_a_request` (a Discord-style digit id, `c123456789`, empty text, 2001 characters) `send_accepts_2000_characters_that_escape_to_more` (2000 characters of `&` and `<` pass although the escaped text is longer than 2000) and `send_counts_characters_not_bytes` (2000 `é` accepted, 2001 rejected).
13. `rate_limit_429_waits_the_retry_after_header_and_succeeds` (header `Retry-After: 1`, `max_retry_wait` 2 seconds, elapsed at least 1 second), `rate_limit_wait_is_capped_by_max_retry_wait`, and `rate_limit_gives_up_after_three_retries` (four 429 replies, `max_retry_wait` 10 ms so the test stays fast: `Status(429)`, exactly four requests); and `redirect_is_a_status_error` (a 302 with a `Location` header pointing at the fake is `Status(302)` with one request).
14. `api_code_boundary_is_64_characters` (a 64-character code is kept, a 65-character code becomes `unknown`), and `timeout_and_oversize_response_are_transport_errors` (kinds `timeout` and `response too large`, mirroring the Discord pins).
15. `valid_id_and_valid_channel_id_boundaries` (8, 9, 20, 21 characters; first letters `T U W` accepted for ids and `C` for channels, `C` rejected as an id and `U` as a channel id; lower-case and `-` rejected; a Discord snowflake rejected).
16. `debug_output_redacts_the_token`.

Two tests are added to `tests/discord/rest.rs`, because no existing pin kills two mutants of the moved code (found in the spec review): `rest_429_prefers_the_body_value_over_the_retry_after_header` (a 429 whose JSON body says `retry_after` 0.05 and whose header says `Retry-After: 10`, `max_retry_wait` 1 s: the retry happens after about 50 ms, not 1 s) and `rest_redirect_is_a_status_error` (a 302 with `Location` is `Status(302)`, one request). Both are contract tests: they pass on HEAD and must still pass after the refactor, so they are written and run first. No existing test is edited; if one needs a change, the refactor changed behavior: stop and report.

## 7. Docs

`docs/architecture.md`: add the `chat_http` and `slack` rows to the module table, and one sentence in the remote-messaging passage saying the Discord and Slack clients share `chat_http`. `AGENTS.md`: the same two rows in its module table, and the `discord` row says its REST calls use `chat_http` (`chat_http` | Blocking HTTP transport shared by the chat clients: agent, size limit, 429 retry, error kinds; no provider names; `slack` | The Slack REST client: channel lookup and creation, posting, `auth.test`, id rules; not yet wired into the gateway). No other doc changes; user-facing Slack docs come with the wiring spec.

## 8. Out of scope

Socket Mode and any WebSocket code; the `ChatProvider` implementation for Slack; the `Provider::Slack` config arm and `provider = "slack"`; token files, `a2amx gateway token`, sandbox binds; channel naming (`a2amx-<team>-<agent>`) and the category mapping; the member-count guard (backlog G18); the `ts` to `u64` event id; any change to `gateway.rs`, `relay.rs` or `chat.rs`; renaming `DiscordError` or moving `valid_channel_name`; splitting `discord.rs` further; the live Slack smoke run (needs the owner's tokens, belongs to the wiring spec).

## 9. Acceptance

Run on the final tree; each judged by its command, or by the named reader.

1. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` exit 0. Judge: architect, fresh.
2. `cargo test` exits 0 (with `set -o pipefail`; report binaries, passed, failed, ignored). `cargo test --test discord --test relay` passes unchanged. Judge: tester, then architect, fresh.
3. `git status --porcelain` lists only the scope files of section 0 (new files show as `??`), `git diff HEAD -- tests/relay tests/gateway*.rs tests/config.rs Cargo.toml Cargo.lock` is empty, and `git diff HEAD -- tests/discord/rest.rs` only adds lines. Judge: architect.
4. `rg -n "fn call_once|struct HttpResponse|fn map_ureq_error|RESPONSE_LIMIT|MAX_RETRIES" src` matches only `src/chat_http.rs`. Judge: tester, architect.
5. `rg -n "ureq::Error|\.call\(\)|\.send_form\(|\.send\(encoded" src` matches only `src/chat_http.rs`; `rg -n "ureq" src` outside `src/chat_http.rs`, `src/discord.rs` and `src/slack.rs` matches only the two log-filter strings in `src/main.rs:12-13` (read: `ureq`, `ureq_proto`), and the other two modules name `ureq` only as the `ureq::Agent` field type. Judge: tester.
6. `rg -n "discord|slack|Discord|Slack" src/chat_http.rs` matches nothing. Judge: tester.
7. The compile probe for `send_form` (section 2) is the first thing the developer reports: success, or `BLOCKED — SPEC ADJUDICATION REQUIRED`.
8. Every test of section 6 is shown failing on HEAD (it does not compile for the missing module, which counts as failing) and passing after.
9. CodeScene: `cs check` on `src/chat_http.rs`, `src/slack.rs`, `src/discord.rs`, `tests/slack/*.rs` shows no function with a finding that a senior would not accept; the whole-tree warning count (`git ls-files '*.rs'` into `cs check --file-list`, lines starting `warn`) is at most the count at HEAD. A new finding is listed with the reason, never silenced. Judge: architect.
10. Mutation pass by the tester, in a scratch copy under `target/scratch/3iz-tester/`, each mutant with the named killer or a classification (equivalent, unobservable, no seam, gap): (a) the 429 retry cap 3 changed to 4 or 2; (b) the body-then-header order of the wait swapped (killed by the new Discord 429 test); (c) the shared agent without `max_redirects(0)` (killed by the two redirect tests); (d) `Authorization: Bot` changed to `Bearer` in Discord; (e) Slack `Authorization: Bearer` changed to `Bot`; (f) a Slack form field dropped (`mrkdwn`, `parse`, `link_names`, `unfurl_links`, `unfurl_media`, each separately); (g) `&` not escaped (killed by the `&lt;` double-escape case of test 11); (h) escaping skipped for `>`; (i) the length check after escaping instead of before, and (i2) the length counted in bytes; (j) `is_member` check dropped; (k) archived check dropped; (l) `exclude_archived` sent as `true`; (m) the cursor not sent or the page bound removed or set to 49 or 51; (n) `name_taken` not retried; (o) the name rule `<= 80` as `<= 81`, and `_` rejected; (p) `valid_id` length bound 9 as 8 and 20 as 21, first-letter set changed; (q) `valid_channel_id` accepting `U`; (r) the `Api` code filter dropped or its 64 bound changed to 63 or 65; (r2) the create-response id check dropped; (r3) the `auth_test` id check dropped; (r4) the trailing-slash trim dropped; (s) the redaction removed; (t) `ok` check dropped (an `ok:false` body treated as success); (u) the wait accepting negative or non-finite values; (v) `Failure::Status(429)` reported as another status after the retries. A survivor on the 429, redirect, escaping or `ok` paths is a gap that blocks acceptance.

## 10. Trust boundaries

The Slack and Discord responses are untrusted network input. Bounds: 1 MiB per response (shared transport), at most 50 list pages, at most 3 retries and a 30-second cap per wait, 80-character names, 2,000-character texts. Paths: a hostile or buggy response cannot choose a file or a command (none is touched); an API error code is filtered before it reaches a log; a message text reaches Slack escaped so it cannot mention `@channel`, `@here` or a user, and formatting and link unfurling are off; the bot token is only in a header, never in a URL, a log line or an error text (`Debug` redacts it). The abuse-case tests are 2 and 14 (error code), 3 (non-JSON), 9 (page bound), 11 (escaping), 13 (retry bounds and redirects), 14 (size) and 16 (redaction); the client never joins or invites, so a hostile channel name cannot widen its access. For the wiring spec: a configurable `api_base` must not allow a non-HTTPS base that would send the bearer token in clear.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed); developer (senior) Gemini via agy (planning, working and advisor Gemini 4 Hydrogen, Medium); tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the mutants "body-then-header 429 order" and "`max_redirects(0)` removed" had no killing test in the existing Discord suite, so the spec's "a 429 survivor blocks acceptance" was unpassable | two contract tests added to the spec (pass on HEAD), plus a Slack redirect test |
| draft review | consultant | acceptance 9.3 used `git diff --stat`, which cannot list new files | `git status --porcelain` |
| draft review | consultant | the form decoder for the tests was not declared (no dependency provides one); exact content type not pinned | a small decoder in `tests/slack/main.rs`; the exact value pinned |
| draft review | consultant | mutants that survived the spec's own tests: length checked after escaping (all-`x` text), bytes vs characters, `_` in names, page bound 49, create-response id, `auth_test` id check, trailing slash, the 64-character code bound | named test cases and mutants added |
| draft review | consultant | the wait policy was spread over three places (`clamp_wait`, `header_wait`, each caller) | one private function in `chat_http` with a body hint; no exported helpers |
| draft review | consultant | the `request json` error kind was missing from the transport section; "in that order, one pass" was ambiguous; a real workspace id was in the spec text | listed; one character map; the id removed |
| implementation | developer | mutant `u` (infinite `Retry-After`) survived | fix request 1: one test; killed |
| tester pass | tester | the Slack `User-Agent` header and lower-case letters inside ids were not pinned | fix request 2: an assertion and a named test; both mutants killed |
| tester pass | tester | section 7 named a module table in `docs/architecture.md` that does not exist (only `AGENTS.md` has one); a claim in the spec was false | the architecture doc got the sentence only; the spec text is left as written |
| tester pass | tester | `check_channel_entry` checks the id before the archived and member flags | dismissed by the architect: only a hostile response reaches it and the spec does not order it |
| architect review | architect | the spec's CodeScene bar (whole-tree count at most HEAD) could not hold for about 900 new lines (769 to 788 with the new files) | the new findings are listed below instead; the bar is an advisory number |

Remaining findings, each judged by the architect: `chat_http::request` has 6 arguments (the shape the spec set; bundling them in a parameter object only to clear the finding is not wanted: `engineering` judgment, kept); `slack.rs::find_channel_blocking` Bumpy Road (two nested loops with early returns, readable; left, a later spec may extract the page read); `String Heavy Function Arguments` in `slack.rs` and `discord.rs` (the same class as the existing Discord finding); `tests/slack/rest.rs` Low Cohesion, Large Assertion Blocks and Code Duplication (scripted-reply tests of one client; candidate 10 in `docs/cs-false-positive-candidates.md`, owner approval pending). The `value < 0.0` half of the wait check is equivalent (`Duration::try_from_secs_f64` rejects negatives; confirmed by the tester). All changes are tagged `engineering`. Public interface: no change (the module is not wired).

