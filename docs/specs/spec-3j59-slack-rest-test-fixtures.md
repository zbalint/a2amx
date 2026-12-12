# Spec 3j59: Slack REST test fixtures, shared reply builders and one rate-limit setup

## 0. Status

LOCKED. Context id `a2amx-slack-fixtures-3j59-2026-12-12`. Base: `develop` at the commit that holds this spec. Branch: `develop` (no new
branch). Scope (edit): `tests/slack/main.rs` (shared builders), `tests/slack/rest.rs`, `tests/slack/provider.rs`; no `src/` file, no
`docs/` except a `docs/verification-debt.md` row if the tester classes a survivor no seam, no `AGENTS.md`, no `Cargo.toml`. Test-only
change: no test is added, removed, renamed or loosened, and no assertion changes meaning. Not a public-interface change. First
spec chosen by the owner's rule "group findings by file or type, several per spec" (19 findings in two files, one design).

## 1. Why

`target/scratch/base-3j59/findings.tsv` lists 17 findings in `tests/slack/rest.rs` (10 Code Duplication, 6 Large Assertion Blocks,
1 Low Cohesion) and 2 Code Duplication in `tests/slack/provider.rs`. Reading the files, the duplication has two roots:

- Seven rate-limit tests (`rest.rs:444-609`: five with a `Retry-After` header at 444, 469, 493, 518, 586 and two with
  `HttpReply::text(429, "")` at 544, 563) each spell out a 429 `HttpReply` literal and an eight-line `SlackConfig::new` /
  `api_base` / `max_retry_wait` / `Slack::new` block that differs only in the wait. A reader has to diff them to find the one number
  that differs.
- About a dozen tests spell out the same `conversations.list` JSON (`channels: [{id, name, is_archived, is_member}]`, sometimes with a
  `response_metadata` cursor) in `rest.rs:127-290` and `provider.rs:176-215`; the only differing data are id, name and two flags.

The shape a senior would write without the finding: name the fixtures. `channel_entry(id, name, archived, member)` and
`channels_reply(entries, next_cursor)` for the list replies; `rate_limited(retry_after)` for the 429 reply and
`slack_config(fake)` for the shared config, so a test that needs one knob sets it in one line. This is an `engineering` change; a finding that
stays (the header assertions in `auth_test_returns_team_and_bot_user`, the form-field list in `send_posts_escaped_text_...`, the
`rest.rs` file's cohesion) is left and named in the review record, not chased. Rejected: a table-driven test over all
`ensure_channel` cases (AGENTS.md: add a named test per behavior, not a row); moving `rest.rs` tests into new modules to clear Low
Cohesion (a metric move, not a clearer file); touching `watch.rs` or `bots.rs`, which hold 9 and 1 of the same `SlackConfig::new`
blocks and need their own read (a follow-up).

## 2. Target shape

All in the test crate `tests/slack`, no `src/` change.

- `tests/slack/main.rs`, next to `slack_for_http` (add `use serde_json::Value;` beside the existing `json` import):
  - `fn channel_entry(id: &str, name: &str, archived: bool, member: bool) -> serde_json::Value`: the object
    `{"id", "name", "is_archived", "is_member"}`.
  - `fn channels_reply(entries: Vec<Value>, next_cursor: Option<&str>) -> HttpReply`: `HttpReply::json(200, {"ok": true, "channels":
    entries})` plus `"response_metadata": {"next_cursor": c}` only when `next_cursor` is `Some`.
  - `fn rate_limited(retry_after: Option<&str>) -> HttpReply`: status 429, empty body, a `Retry-After` header only when given
    (`rate_limited(None)` equals `HttpReply::text(429, "")`, which sets no headers; `tests/common/fake_discord.rs:34-41`).
  - `fn slack_config(fake: &HttpFake) -> SlackConfig`: the body of today's `slack_for_http` without `Slack::new` (token, app
    token, workspace, `api_base`, `request_timeout = 1 s`); `slack_for_http` becomes `Slack::new(slack_config(fake))`. This extends the
    existing function instead of adding a second constructor. The rate-limit, trailing-slash and timeout tests call it and set their
    one differing knob (`max_retry_wait`, `api_base`, `request_timeout`) on the returned config before `Slack::new`.
  - One deliberate timing change: the seven rate-limit tests run today with the default `request_timeout` of 30 s
    (`src/slack.rs:37`) and now run with 1 s. This is safe: the timeout is per call (`ureq timeout_global`,
    `src/chat_http.rs:41`) and the retry sleep sits between calls (`src/chat_http.rs:63-65`), so the 1 s and 2 s waits
    asserted at `rest.rs:464`, `:513` and `:607` are not cut short. Section 7's ban on timing changes does not apply to it.
- `tests/slack/rest.rs` and `tests/slack/provider.rs`: every literal that a builder replaces calls the builder; test names, order,
  assertions and fake reply order stay unchanged. Tests with a unique reply (a 429 with a body, `silent`, `302`, the oversize body)
  keep their own literal.
- A builder is added only if at least two tests use it; a single-use shape stays inline.

## 3. Order of effects

Test-only: no request order, no state, nothing left behind. The fake server's reply order and each test's request count are
unchanged.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `tests/slack/rest.rs` has 17 findings (10 duplication, 6 large assertion, 1 cohesion), `provider.rs` 2 duplication | read, `target/scratch/base-3j59/findings.tsv` |
| five tests in `rest.rs` build a 429 `HttpReply` with a `Retry-After` header and a `SlackConfig::new` block; two build `HttpReply::text(429, "")` | read, `tests/slack/rest.rs:444-609` |
| `SlackConfig::new` appears 10 times in `rest.rs`, 9 in `watch.rs`, 1 in `bots.rs`, 1 in `main.rs`; the `watch.rs` and `bots.rs` blocks have another shape (an xoxb token, an `api_base` string, reconnect and ping knobs) | probed, `grep -c` over `tests/slack` (architect), read (consultant) |
| the channel-list JSON is written out in `rest.rs` at 127, 152-173, 187-196, 217, 221-249, 230, 258-266, 278-288, 298-300, 312-324 (the page-bound loop with a `format!` cursor), 352-360 and in `provider.rs` at 100, 122, 164, 176-215, 226, 231; the list is a pointer, section 2's rule is every literal a builder replaces | read (consultant) |
| `slack_for_http` has 44 call sites (rest 25, provider 16, bots 3, main 1 definition aside) | probed, `grep -c` (consultant) |
| `slack_for_http` sets `request_timeout` to 1 s; `SlackConfig` defaults to 30 s; the timeout is per call and the retry sleep is between calls | read (consultant), `tests/slack/main.rs:28`, `src/slack.rs:37`, `src/chat_http.rs:41,63-65` |
| the 429 wait, cap and retry count live in `src/chat_http.rs` (`request`, `MAX_RETRIES` 56-66, `retry_wait` 127-146); Slack supplies only the body hint `|_| None` (`src/slack.rs:115`); the channel rules are `src/slack.rs:201-246` and `:443-446` | read (consultant) |
| `HttpReply` has public fields `status`, `body`, `headers`, `silent` and constructors `json`, `text` | read, `tests/common/fake_discord.rs:17-40` |
| existing tests are the pins: the whole `tests/slack` suite passes before and after | to run (developer: `cargo test --test slack`) |

## 5. Pins and mutation

No new tests: the existing `tests/slack` tests are the contract and must pass unchanged in meaning. Behavior preservation is checked
by the tester: before the change and after it, run the same bounded set of mutants and compare the kill sets, in `src/chat_http.rs`
(`request` retry loop and `MAX_RETRIES`, `retry_wait` cap, the `inf` fallback, header value versus the cap) and in `src/slack.rs`
(the `|_| None` body hint at 115, `ensure_channel` match rules at 201-246, `MAX_LIST_PAGES`, the archived and non-member errors at
443-446, the name-taken relist). Every run is `cargo test --test slack` and a mutant killed before and not after is a defect of the refactor. Mutation only in a scratch snapshot, bounded as
`AGENTS.md` says; none touches `exe`, `current_exe` or `foreground`.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `tests/slack/main.rs`, `tests/slack/rest.rs`, `tests/slack/provider.rs`, this spec and, if the
   tester finds a no-seam survivor, `docs/verification-debt.md`.
3. `cargo test --test slack -- --list` names the same tests before and after (diff of the two lists is empty); each test keeps the
   same number of `assert*` calls except where an assert moves into a builder (the developer lists any such change).
4. CodeScene compare against `target/scratch/base-3j59` (a scan of the base commit): the `tests/slack/rest.rs` and
   `tests/slack/provider.rs` findings never rise, none is added anywhere, total at most the base. Hand estimate (not a scan): 4 to 8 of the 12
   duplication findings in the two files go. The rest are near-twins of separate named behaviors (`rest.rs:238`/`257`, `provider.rs:176`/`199`,
   the two cap tests at `469`/`544`); they are left and named in the review record as accepted, and no further helper is added to clear
   them. Scan form:
   `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add` of the changed files, then
   `compare target/scratch/base-3j59 DIR`; the developer runs `git restore --staged .` afterwards and the architect repeats the scan.
5. Mutation pass as in section 5.
6. The a2amx binary of a working session is not rebuilt from this tree.

## 7. Out of scope

`src/`, `tests/slack/watch.rs`, `tests/slack/bots.rs`, `tests/slack/watch_envelopes.rs`, the fake server in `tests/common`, any
rename or reordering of tests, any change to a timing value other than the one stated in section 2, and the header and form-field assertion blocks.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness. BLOCKED/amend cycles: 0. Change tag: `engineering` (the channel-list and 429 replies and the `SlackConfig` block are written once each; no assert moved into a builder). CodeScene 787 to 784: only `tests/slack/rest.rs` Code Duplication 10 to 7, nothing added. That is below the spec's honest estimate of 4 to 8 findings in the two files (actual: 3). The remaining 9 duplication findings are near-twins of separately named behaviors (archived versus non-member, the five rate-limit tests, `provider.rs:164`/`181`) and are accepted; the 6 Large Assertion Blocks and 1 Low Cohesion in `rest.rs` are left, as the spec's out-of-scope clause says.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft said the tests reuse `slack_for_http`'s config without noticing it changes the rate-limit tests' request timeout from 30 s to 1 s, which contradicted the draft's own out-of-scope clause | the one timing change is stated in section 2; the timeout is per call and the retry sleep sits between calls (`src/chat_http.rs:41,63-65`); tester reran the rate-limit tests 3 times, 7/7 each |
| draft review | consultant | the mutation plan named `src/slack.rs` for the 429 retry and wait logic; it lives in `src/chat_http.rs` (Slack supplies only the `\|_\| None` body hint) | plan names both files |
| draft review | consultant | the draft over-promised that most of the 12 duplication findings go | reworded to an honest hand estimate of 4 to 8; the real drop was 3 |
| tester pass | tester | builder mutant B3 (`rate_limited` drops the `Retry-After` header) survives: every caller passes `Some("1")`, equal to the one-second fallback | unobservable at the fixture: the product behavior (header value, cap, `inf` fallback, body hint) is pinned by C3 to C6 and S1, all killed before and after. No ledger row; a caller with another value would expose it |
| tester pass | tester | one aggregate `cargo test` of the tester timed out at 1200 s under load (`outbound_rate_refusal_does_not_push_a_timestamp` took 61 s alone) | not a regression: the same test passes alone, and my own full run passed |

Tester's 14 comparable mutants (retry count both ways, wait cap, `inf` fallback, header versus cap, 429 branch, body hint, archived and non-member rules, name-taken relist, page bound, cursor, name length) had identical kill sets before and after; 2 builder mutants killed after. Architect's own checks on the final tree: CodeScene `--index` scan repeated (787 to 784), `cargo test` 2080 passed, 0 failed, 3 ignored, clippy, fmt and `git diff --check` clean.
