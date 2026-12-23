# Spec 3j171: three mixed tests become readable

## 0. Status

LOCKED. Location: main checkout, branch `develop`, base 2858820. Developer scope:
`tests/wire/messaging.rs`, `tests/discord/rest.rs`, `tests/quota/daemon_limits.rs`.
No `src/` change, no `docs/` change, no other test file. `AGENTS.md` carries the owner's
uncommitted edit and stays untouched. Public test seams: the wire types' JSON, the `Discord`
REST methods against `http_fake`, the daemon's `SendMessage` reply.

## 1. Why

Two tests each check several unrelated contracts under one name, so a failure does not say which
contract broke and a reader must follow one long body. A third pair repeats the same send loop and
then reads results by tuple position (`accepted[0].1`). This is a readability change. Whether a
CodeScene row clears is not a goal and not an acceptance criterion; no code is shaped to clear one.

## 2. `tests/wire/messaging.rs`

`messaging_control_variants_round_trip` is replaced by four tests, in this order, at its place.
Every literal and every assertion moves unchanged; each test keeps only the `use` lines it needs.

| Test | Holds |
| --- | --- |
| `messaging_requests_have_exact_json_and_round_trip` | `requests`, `request_json` and their loop |
| `messaging_responses_have_exact_json_and_round_trip` | `message`, `responses`, `response_json` and their loop |
| `agents_reply_carries_the_agent_cwd` | `with_cwd`, `with_cwd_json` and both assertions |
| `agents_reply_from_an_older_daemon_still_decodes` | `old_agents`, the `let else` and the three assertions |

## 3. `tests/discord/rest.rs`

`rest_finds_and_creates_channels_and_parses_lists` is replaced by four tests, in this order, at
its place. One function, `agent_listing() -> HttpReply`, holds the listing with category `4` and
channel `5` (today's JSON), because three tests use it. The listing with category `6` and channel
`7` serves only the creation test, so it is a local `HttpReply` there, cloned (`HttpReply` is
`Clone`).

| Test | Scripted replies | Asserts (literals unchanged) |
| --- | --- | --- |
| `rest_reuses_an_existing_category_and_channel` | agent listing twice | ids `4` (`ensure_category("category")`) and `5` (`ensure_text_channel("4", "agent")`); both requests are `GET /guilds/123/channels`; exactly 2 requests |
| `rest_creates_a_missing_category_and_channel` | other listing, `{"id":"8"}`, other listing, `{"id":"9"}` | ids `8` (`ensure_category("missing")`) and `9` (`ensure_text_channel("6", "new-agent")`, parent `6`, not `8`); requests 1 and 3 are `POST`, with today's category and channel bodies |
| `rest_lists_channels` | agent listing | two channels, the first equal to today's `ChannelInfo` |
| `rest_counts_members` | `{"approximate_member_count":42}` | member count 42 |

New assertions, because the later request indexes that implied them are gone: in the reuse test the
method and path of both requests and their count (`http_fake` answers by position whatever the
verb, so the returned ids alone do not prove reuse), and in the creation test `POST` on request 3.

## 4. `tests/quota/daemon_limits.rs`

One helper, placed with the other helpers above the tests:

```rust
/// Sends one message and returns what the daemon's acceptance says about the recipient:
/// its hold reason and its quota notice.
async fn send_to(sender: &mut Client, to: &str) -> (Option<String>, Option<String>)
```

It holds today's `SendMessage` request (subject `s`, message `m`), the `Response::Accepted`
`let else` and its panic text. Both `send_message_reports_*` tests replace their loop with two
calls, exhausted recipient first, and bind each result by name instead of indexing
`accepted` (`let (exhausted_hold, exhausted_quota) = ..`). Each test keeps its four assertions with today's literals: the exhausted quota text,
the healthy `None`, equal hold reasons in the two replies, and equal `hold_reason` in the two
session summaries.

## 5. Out of scope

`tests/quota/agy_status.rs`, any other CodeScene row, any change to production code, to
`tests/common`, to CodeScene rules or gates, and any other cleanup in the three files.

## 6. Acceptance

Baseline at 2858820, run by the architect: `cargo test --test wire --test discord --test quota`
passes with wire 52, discord 43, quota 59 tests, none ignored.

1. The same command passes with wire 55, discord 46, quota 59.
2. `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
3. The tester reads old against new: every fixture value and literal of the four tests (two
   replaced, two edited) is preserved, and every check has an equivalent. Allowed differences:
   deduplicated listings, request indexes renumbered (3 and 5 become 1 and 3), `accepted[..]`
   indexes replaced by names, and the additions named in section 3.
4. Mutation pass by the tester on a scratch snapshot: for each of the ten new or edited tests, at least one
   production mutant that the test fails on, covering at least a request's JSON field name, a
   response's optional field, the old-daemon `harness` default, reuse of an existing category, the
   channel creation body, the listing parse, the member count field, and the quota notice on acceptance. All mutants
   are isolated (no process re-execution path).
5. The developer reports the CodeScene rows of the three files before and after
   (`cs review` per file is enough), as information only.

Neither of the two test names removed here is referenced by `docs/verification-debt.md` (grep, 2858820). Older
locked specs name them; they are history and stay.

## 7. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the four contracts of section 2 are independent: no later block reads an earlier block's value except `message` within the response block | `tests/wire/messaging.rs:4-150` | read |
| the five channel calls of the old test each issue their own listing `GET` (nothing is cached); `member_count` issues a separate guild `GET` | `src/discord.rs:181-262` | read |
| `recipient_hold` and `recipient_quota` are `Option<String>` | `src/wire.rs:358-360` | read |
| `http_fake` serves replies by position, whatever the verb | `tests/common/fake_discord/http.rs:116-133` | read |
| the two removed test names appear in no other test, in `docs/verification-debt.md` or in `docs/*.md` outside older specs | `rg` over the tree excluding `target` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant codex/GPT-6 (draft review); developer Gemini Helium (Medium) for planning
and working, no advisor; tester opencode-go/deepseek-v4.1-flash for planning and working, advisor not exposed to it.

BLOCKED/amend cycles: 0.

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | `http_fake` serves replies by position whatever the verb, so the returned ids alone did not prove "reuse" | method, path and request-count assertions added before lock |
| Draft review | consultant | the draft miscounted the tests | fixed before lock |
| Tester pass | tester, deepseek | section 3 says three tests use `agent_listing()`; two do (three replies) | the spec claim was wrong; no code change |
| Architect review | architect, Sonnet 5.6 | the spec added `send_to` without mentioning that candidate ledger row 34 records an earlier attempt that cleared nothing and added a String Heavy finding; it did so again (`daemon_limits.rs` 9.09 to 8.81) | kept: it names the two results instead of `accepted[0].1`; the file-level finding is listed as undecided |
| Architect review | architect | the two `send_message_reports_*` tests are still reported as Code Duplication | left; their fixtures and literals are the contracts |
| Architect review | architect (own mutant) | ignoring `parent_id` when looking up an existing Discord text channel survives (old test too): a same-named channel under another category would be reused | gap on a message-routing path; ledger entry, hardening spec next |
| Architect review | architect (own mutant) | an exhausted recipient that is not held could gain an acceptance `recipient_hold` unnoticed: both recipients in the quota tests are held | gap, pre-existing; ledger entry, same hardening spec |

The tester's ten mutants were all killed; the architect reran two of them (quota notice, channel creation body) and
three of its own, of which "category always created" was killed and the two above survived. Change tags, by the
architect (the consultant reviewed the draft, not these tags): the test splits, `agent_listing` and `send_to` are
`engineering`.
