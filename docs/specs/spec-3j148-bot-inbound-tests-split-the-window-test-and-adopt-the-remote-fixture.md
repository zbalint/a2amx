# Spec 3j148: the bot-inbound tests split the two-window test and adopt the remote fixture and a bot_inbound helper

## 0. Status

LOCKED. Context `a2amx-bot-inbound-3j148-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `f9a5604`. Scan baseline: `target/scratch/cand-3j147` (302 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/human_inbound/bot_inbound.rs` and `tests/human_inbound/main.rs` (one helper added; imports adjusted only if clippy `-D warnings` demands it). Does not touch: any other file, `bot_reply.rs` (its senders hold with another delivery mode; a later spec).

Public test seams, unchanged: the daemon over `Client` (`BotInbound`, `ListMessages`, the lease through `issue_and_redeem` or `RemoteFixture::pair`). Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j147/findings.tsv`: `tests/human_inbound/bot_inbound.rs:115` Large Method (121 lines, `bot_inbound_minute_and_hour_windows_refuse_independently_and_isolate_bots`). It runs two daemons in one test: a minute-window phase (limit 2 per minute; two accepted, third refused with `RATE_LIMITED`, a second bot accepted, three messages stored) and an hour-window phase (limit 2 per hour with a higher minute limit; two accepted, third refused, two messages stored). Each phase repeats the 8-line daemon, session, gateway and lease setup that `RemoteFixture` already holds, and the 9-line `BotInbound` request-and-match that spec 3j145 solved for `HumanInbound` with `human_inbound`.

Target shape:
- `main.rs`: `async fn bot_inbound(gateway: &mut Client, to: &str, bot: &str, body: &str) -> Response`, the sibling of `human_inbound` (`Request::BotInbound { to, bot, body }`, `.request(..).await.unwrap()`). Existing helpers `accepted_id`, `assert_refused`, `message_count` and `failed_code` are reused.
- The `:115` test becomes one test, `bot_inbound_minute_window_refuses_the_third_message_and_isolates_a_second_bot` (minute limit 2, hour limit 10; the old first phase: two accepted, the third refused with `RATE_LIMITED`, the second bot `helper` accepted, `message_count == 3`). The old second phase (hour limit 2 with minute 10: two accepted, third refused, count 2) is dropped, not moved: `bot_hour_window_isolates_bots` (`:245`) already runs the same limits, the same two accepted and the same refused third, and adds the second-bot step; its mutants are the same (the hour limit read from the minute field), and "a refused message is not stored" is pinned by the minute test's count (the refusal and the insert share one path, `src/daemon/admission.rs:217-230`). Every old step is named: minute phase steps stay in the new test; hour phase steps 1 to 3 are `bot_hour_window_isolates_bots` steps 1 to 3; the hour count of 2 is dropped as pinning nothing hour-specific. `--list` stays 54. The test starts `let Some(mut fx) = RemoteFixture::start(limits, "bot-minute-team").await else { return; };`, `fx.target("bot-minute-target", RemoteMode::Both)`, `fx.pair()`, binds `let to = "bot-minute-target@host-a";` so each helper call stays on one line, sends through `bot_inbound` (an accepted send is `accepted_id(bot_inbound(..).await)`), counts through `message_count(&mut fx.admin)` and ends `fx.shutdown().await`.
- Adopting the fixture and the helper, by name: `bot_inbound_rejects_invalid_bot_name_before_other_work` (the helper only; it keeps `start_confined_daemon` since it creates no session), `bot_inbound_requires_active_lease` (`RemoteFixture::start(Limits::default(), "no-lease-bot-team")`, `target`, the free `gateway(fx.dir.path(), fx.daemon.addrs()[0])` since no lease is issued; the helper), `bot_hour_window_isolates_bots` and `bot_budget_is_shared_across_sessions` (fixture `start` with the same limits, `target` once or twice, `pair`, the helper). `queued_bot_message_rechecks_recipient_eligibility_before_delivery` is untouched (`Deliver::Auto`, `limits_with`, a custom polling loop): it keeps its inline request.
- Order in each adopted test: `start`, every `target`, then `pair` (the lease snapshots members at redeem, `src/daemon/remote.rs:194-204`); the lease-less test never pairs.

Tag: `engineering` (the 3j145 helper pattern applied to the bot request, no pass-through methods; the redundant second phase is removed, each of its steps named above). The window tests (`bot_inbound_minute_window...`, `bot_hour_window_isolates_bots`, `bot_budget_is_shared_across_sessions`) will share the shape of `rate_limits.rs:125` and `:170`, which are already Code Duplication rows (candidate row 26); a new Code Duplication row among them is expected to be recorded as candidate row 28, not merged, and is not a BLOCKED.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| `:115` Large Method 121 lines; no other `bot_inbound.rs` row | `findings.tsv` | probed |
| `bot_inbound.rs` holds six tests (53 `#[tokio::test]` in `tests/human_inbound` plus one in `tests/common/fake_discord.rs` give the `--list` 54); `Request::BotInbound` appears 13 times there and 3 times in `gateway_capability.rs` (not touched) | `rg -c` | probed |
| `human_inbound`, `assert_refused`, `message_count` live at `main.rs:31-57` | read | read |
| `RemoteFixture::start/target/pair/shutdown` as above | `tests/common/remote_fixture.rs` | read |
| Nothing outside `bot_inbound.rs` names the four renamed or adopted tests (`rg`) | `rg` | probed |

## 3. Out of scope

`bot_reply.rs`, `gateway_capability.rs`, `rate_limits.rs`, any request or expected-value change, a `RemoteFixture` change.

## 4. Acceptance

- `cargo test --test human_inbound -- --list | tail -1`: 54 (unchanged); the old name gone, the new name present; `cargo test --test human_inbound` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions.
- Whole-tree scan against `target/scratch/cand-3j147`: the `:115` row gone; no row added other than a Code Duplication row among the window tests (see §1), which the architect records.
- Mutation pass (tester, scratch snapshot, classify every survivor; product mutants isolated, none on a re-exec path): `src/daemon/admission.rs:262` and `:268`, the minute limit read from the hour field or the reverse (minute test; `bot_hour_window_isolates_bots`); the bot window keys at `:257` and `:258` (keyed by bot name only; there is no team or session key): appending the recipient `to` to the minute key (killed by `bot_budget_is_shared_across_sessions`), appending `to` to the hour key (expected to survive: a gap for `docs/verification-debt.md`); dropping the bot name from the minute key (killed by the second-bot step); inserting the message before the window check or storing a refused message in `insert_message_rate_limited` (`:217-230`; killed by `message_count == 3`); removing the shared remote-eligibility check `remote_ineligible(.., Direction::ToAgent)` in `remote_inbound` (killed by `bot_inbound_requires_active_lease` and by human tests); the bot-name validator at `src/messaging.rs:350-367` loosened by one class: empty, leading hyphen, colon, space, underscore and length 33 are killed by the invalid-name test; allowing uppercase letters is expected to survive (its only uppercase name also has a colon): a gap row. Test-side mutants (changing `3` to `2`) are not reported as kills.
- Developer evidence: formatted non-blank line counts of each new or changed test before and after, and the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The planned hour-window test duplicated `bot_hour_window_isolates_bots` (same limits, same steps) and killed no mutant the existing test does not; the draft's count-2 pin is the same insert path as the minute test's count | The hour phase is dropped, each old step named, `--list` stays 54 |
| Draft review | consultant | Mutation plan mispredicted: the bot windows are keyed only by bot name (`admission.rs:257-258`), so "keyed by session instead of team" has no site; "message_count 3 and 2 changed by one" are test mutants, not kills; a validator "one class" mutant for uppercase cannot be killed (its only uppercase sample also has a colon); the lease check is shared with the human path | Plan rewritten with the real sites, product mutants only, and the two expected survivors named |
| Draft review | consultant | "No row added" at risk: the window tests share the shape of the two `rate_limits.rs` duplication rows | §1 and §4 say a new Code Duplication row among them is recorded, not merged; none appeared |
| Draft review | consultant | Missing developer details (limits and gateway form of the lease-less test, one-line helper calls through a `to` binding) | Added to the spec |
| Tester pass | tester (gpt-5.6-luna) | Slips: a shell batch stopped by errexit, malformed char literals, a mutant with no delta and a compile-error attempt, a selector with no delta; none credited | Disclosed by the tester, corrected and rerun |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon guard never exceeded, checksum unchanged at start and end): 14 product mutants, 12 killed (minute and hour limits swapped, the minute key carrying the recipient, the bot name dropped from the minute key, a refused message stored, the shared remote-eligibility check removed, six validator classes), 2 survived. Gaps (`docs/verification-debt.md`): the same bot's hour budget across distinct recipients (the recipient appended to the hour key survives every test), and uppercase-only bot names (the validator allowing uppercase survives; the invalid-name test's only uppercase sample also has a colon). Test-side experiments: six killed, one survivor (the budget test's second recipient replaced by the first: a test-input change the product mutant M3 already pins; equivalent).

CodeScene: 302 to 301; the `:115` Large Method row cleared, none added, and no Code Duplication row appeared among the window tests. `engineering`: 227 lines of repeated daemon, session, lease and request setup replaced by the fixture and a `bot_inbound` helper with 12 call sites; the 123-line test is now 22 lines; the redundant phase is removed on evidence, not to pass the gate. Design read: the helper mirrors `human_inbound` and is not a pass-through of a wrapper method.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
