# Spec 3j41: `chat_http::request` takes a `Transport` instead of six arguments

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j41-2026-12-10`. Location: main checkout, branch `develop`, from the
commit that holds this spec (03d809f or later).

Scope (edit): `src/chat_http.rs`, `src/discord.rs`, `src/slack.rs`. Does not touch: `src/discord/`, `src/slack/`,
`src/chat.rs`, `src/chat_ws.rs`, `Cargo.toml`, any test, `docs/` except the review record the architect appends,
`docs/architecture.md` (its `chat_http` mention stays true). The architect edits the `chat_http` row of the `AGENTS.md` module table in the same commit (see section 7). Behaviour preserving: no request, header, retry,
timeout or error mapping changes. Public seams unchanged: `cargo test --test discord`, `cargo test --test slack`.

## 1. Why

`chat_http::request` (`src/chat_http.rs:34-59`, signature `:34-41`) takes six arguments: the agent, the url, the headers, the call, the
retry cap (`max_wait`) and the body hint. CodeScene flags it (Excess Number of Function Arguments, 6 against a limit
of 4). The reading is right: three of the six (`agent`, `max_wait`, `body_hint`) are fixed for the life of one chat
client (the agent is built from `request_timeout` in `Discord::new` and `Slack::new`, the cap is
`config.max_retry_wait`, the hint is a per-provider constant: `retry_after_body_hint` in Discord, `|_| None` in Slack)
and only url, headers and call change per request. `retry_wait` (`:130-153`) and `call_once` (`:61-110`) pass the same
three values down.

Design: a `chat_http::Transport` that owns the three per-client values, built once, with `request(&self, url, headers,
call)`. This makes the module's one decision, "how a chat client talks HTTP under rate limits", a type, and each
provider holds a `Transport` where it held a bare `ureq::Agent`. It is not a parameter object created to clear the finding:
the three values already travel together through every layer and are constructed together in both callers.

Alternatives rejected: (a) a struct of per-request arguments (url, headers, call): url and headers are rebuilt per
call in both callers and are not a concept; (b) keep the free function and bundle the three values in a `Policy` struct
passed beside the agent: still two objects that always travel together; (c) leave the finding as accepted debt: the
callers already have the natural owner.

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `request` has six arguments; `agent()` has one caller pair | `chat_http.rs:34`, `:25`; `discord.rs:113`, `slack.rs:114` | read, `rg 'chat_http::agent\|agent\('` |
| Exactly two callers of `chat_http::request` | `discord.rs:268`, `slack.rs:318` | read, `rg 'chat_http'` over `src` and `tests` (tests reference only `max_retry_wait`/`request_timeout` config fields) |
| `Discord` and `Slack` are `Clone` and hold `agent: ureq::Agent`; `self.agent` is read only at the two call sites | `discord.rs:106-109`, `slack.rs:107-110`, `rg 'self\.agent'` | read |
| `retry_after_body_hint` is a fn item, Slack passes the closure `\|_\| None`; both coerce to `fn(&str) -> Option<f64>` | `discord.rs:287`, `slack.rs:324`, `chat_http.rs:40` | read |
| 429 behaviour (header, body hint, cap, infinite value, retries exhausted) is pinned through the public config | `tests/discord/rest.rs:181-316` (incl. `rest_429_prefers_the_body_value_over_the_retry_after_header`, `rest_redirect_is_a_status_error`, `rest_status_error_does_not_echo_token_or_response_body`), `tests/slack/rest.rs:120,444-555` (incl. `http_500_is_a_status_error`, `redirect_is_a_status_error`) | read |
| `ureq::Agent` is `Clone` (cheap shared handle) | derived `Clone` on `Discord`/`Slack` compiles today | read |
| `chat_http` is `pub(crate)`; no other module names `HttpResponse` | `lib.rs:15`, `rg 'HttpResponse' src` | read, probe at implementation |

## 3. `src/chat_http.rs`

Replace the free `agent` function and the six-argument `request` with:

```rust
#[derive(Clone)]
pub(crate) struct Transport {
    agent: ureq::Agent,
    max_wait: Duration,
    body_hint: fn(&str) -> Option<f64>,
}

impl Transport {
    pub(crate) fn new(timeout: Duration, max_wait: Duration, body_hint: fn(&str) -> Option<f64>) -> Self { ... }
    pub(crate) fn request(&self, url: &str, headers: &[(&str, &str)], call: &Call<'_>) -> Result<HttpResponse, Failure> { ... }
}
```

`new` builds the agent exactly as `agent` does now (`http_status_as_error(false)`, `max_redirects(0)`,
`timeout_global(Some(timeout))`). `request` is the old loop unchanged (the retry counter, `MAX_RETRIES`, the 429 and
non-2xx handling), calling `self.call_once(url, headers, call)` and `self.retry_wait(&response)`. `call_once` and
`retry_wait` become private methods of `Transport` that read `self.agent`, `self.max_wait` and `self.body_hint` instead of
taking them; their bodies are otherwise untouched. `map_ureq_error`, `HttpResponse`, `Call`, `Failure`,
`RESPONSE_LIMIT` and `MAX_RETRIES` stay as they are. Struct fields stay private; no getter.

## 4. `src/discord.rs` and `src/slack.rs`

In each: the field `agent: ureq::Agent` becomes `transport: chat_http::Transport`; `new` builds it with
`chat_http::Transport::new(config.request_timeout, config.max_retry_wait, <hint>)` where `<hint>` is
`retry_after_body_hint` (Discord) and `|_| None` (Slack); the call site becomes
`self.transport.request(&url, &headers, &call)` (Discord) and `self.transport.request(&url, &headers, &Call::PostForm(form))`
(Slack), keeping the existing `.map_err(...)` chains. `retry_after_body_hint` stays in `discord.rs`. Imports adjust
(`Call` and `Failure` stay used; drop nothing else). No other line changes.

## 5. Out of scope

Deduplicating the three header loops in `call_once`; the `ChatProvider` traits; websocket code; reading the retry cap
per request (it is read once at construction: `config` is immutable behind an `Arc` in both clients, so nothing can
change it later, `config: Arc<..>` at `discord.rs:107`, `slack.rs:108`; every test sets `max_retry_wait` and `request_timeout` before `new()`; no `Arc::get_mut`/`make_mut` touches a config); any other Excess Function Arguments finding;
the CHANGELOG (no user-visible change).

## 6. Acceptance

1. `cargo test --test discord --test slack` pass unchanged (the 429 and timeout tests are contract tests: they pass on
   the old code and must keep passing; there is no red phase). Judge: the architect's fresh run.
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass (memory-guarded form).
3. `rg -n 'chat_http::(agent|request)' src` matches nothing; `rg -n 'fn request' src/chat_http.rs` matches one method
   with three non-self parameters; `CS_DISABLE_VERSION_CHECK=1 cs check src/chat_http.rs` no longer lists Excess Number
   of Function Arguments, and `src/discord.rs` and `src/slack.rs` get no new finding. Judge: the architect.
4. `git diff --stat` shows only the three files.
5. Mutation (tester, scratch snapshot, non-re-executing paths only), each against the named existing test(s) (consultant-read, to
   confirm): M1 `max_wait` replaced by `Duration::from_secs(1)` in `retry_wait`: killed by
   `rest_retries_rate_limits_with_body_value_and_cap_and_stops_at_three` and `rate_limit_wait_is_capped_by_max_retry_wait`;
   M2 `body_hint` ignored: killed by `rest_429_prefers_the_body_value_over_the_retry_after_header` (the cap-and-three test
   survives it); M3 `max_redirects(0)` removed: killed by both `*redirect_is_a_status_error` tests; M4
   `http_status_as_error(false)` removed: killed by every status and 429 test; M5 `retries >= MAX_RETRIES` becomes `>`:
   killed by both give-up tests; M6 Slack built with `retry_after_body_hint`: survives (every Slack 429 test has an empty
   body): gap on a delivery-timing path, ledgered in `docs/verification-debt.md` at acceptance with the test that would close
   it (a Slack 429 with body `{"retry_after":0.05}` and `Retry-After: 1`); the owner's approval is needed to leave it open
   (AGENTS.md verification standard), so the architect asks Majel/the owner in the acceptance message.
6. CodeScene note: `chat_http.rs` keeps two other visible shapes this spec leaves alone: `call_once` (about 50 lines, three
   header loops) and `map_ureq_error` (an 11-arm match); acceptance 3 is "the argument finding is gone", not "cs check is clean".

## 7. Docs

The architect changes the `chat_http` row of the `AGENTS.md` module table to "Blocking HTTP transport shared by the chat
clients: the `Transport` (agent, retry cap, body hint), size limit, 429 retry, error kinds; no provider names" in the
acceptance commit. The type is named `Transport`, not `Client`, because `crate::client::Client` is the daemon client and
a reader grepping `Client` in the gateway code would find two unrelated types.

## 8. Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Stale line anchors in sections 1, 2, 5; test ranges missed redirect, status and body-over-header tests | anchors and ranges corrected before the lock | engineering |
| Draft review | consultant | Mutation expectations wrong: M3 and M4 are killed, not survivors; the cap-and-three test survives M2 and the body-over-header test is the killer | section 6 rewritten with named killers | engineering |
| Draft review | consultant | The name `Client` clashes with `crate::client::Client` (the daemon client) | type named `Transport`; the `AGENTS.md` row updated at acceptance | engineering |
| Developer | developer | Compile error E0599 calling a function-pointer field as a method | fixed as `(self.body_hint)(...)` | engineering |
| Architect review | architect | The developer left two `impl Transport` blocks split by `map_ureq_error`; `retry_wait` sat apart from `request` and `call_once` | architect merged them into one impl and moved `map_ureq_error` after it; guarded tests, clippy, fmt re-run | engineering |
| Tester pass | tester | M1b (the `.min(self.max_wait)` fallback of `retry_wait` removed) survives: no test bounds the wait of a 429 with no header or body hint | gap, ledger row | engineering |
| Tester pass | tester | M6 (Slack built with Discord's body hint) survives: every Slack 429 fixture has an empty body; spec 6.5 predicted it | gap, ledger row; on a delivery-timing path, so it needs the owner's approval to stay open (asked of Majel in the acceptance message) | engineering |
| Tester pass | tester | The first baseline build wrote into `target/scratch/3j39-tester/target-new` through an inherited `CARGO_TARGET_DIR`; that directory (843 MB) was still on disk although the 3j39 tester reported its scratch deleted | architect deleted it; the tester corrected its report (m_12315); a process miss of the 3j39 tester (scratch not deleted) and of this tester (environment variable not unset) | engineering |

Tester pass: baseline 43 Discord and 91 Slack; M1a, M2 (Discord), M3, M4, M5 and the tester's own timeout, argument-swap, hint and retry-counter mutants killed by named existing tests; Slack M2 equivalent (its hint is already `None`); every mutant build showed `Compiling a2amx`; scratch deleted.

Architect fresh checks: full `cargo test` 2009 passed, 0 failed, 74 suites, under the memory guard; clippy and `cargo fmt --check` clean; `git diff --check` clean; `rg 'chat_http::(agent|request)' src` empty; CodeScene `chat_http.rs` 10.00 (the Excess Number of Function Arguments finding is gone; `discord.rs` 9.68 and `slack.rs` 9.53 keep their earlier findings, none new). The diff has 137 insertions and 131 deletions in three files, mostly indentation from moving the functions into the `impl`.

