# Spec 3j8: the gateway core says each decision once (delivery, outbound tags, message splitting)

## 0. Status

ACCEPTED (implementation committed with this record). Locked, amended after the consultant's pre-lock review (7 findings, section 7). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at `8368cea`. Context: `a2amx-codescene-refactor-3j8-2026-12-06`. Plan file for the developer: `/tmp/a2amx-3j8-developer-plan.md`.
Developer: junior (behaviour-preserving moves inside one 507-line module with 14 dense tests; the design is fixed below).

**Scope (may be edited):**
- `src/gateway.rs` (the whole change);
- tests: named pins appended to `tests/gateway.rs` (section 4; it is a single-file test target, so a second file could not share its helpers, and copying them fails Sonar's duplication gate); no existing test edited or moved (a pin that proves a behaviour change is a BLOCKED, not an edit). The appended tests add no `warn:` line to `tests/gateway.rs` and keep it under 1,000 lines.

**Does not touch:** `src/relay.rs`, `src/slack/`, `src/discord/`, `src/gateway_*.rs`, `src/wire.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (no user-visible change), `docs/` (no responsibility moves), `.semgrep/`, `scripts/`, every other test.
Public test seams: `a2amx::gateway::{Gateway, split_message, ...}` with a real daemon, exactly as `tests/gateway.rs` and `tests/gateway_bots.rs` do. No private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/gateway.rs` has seven: Complex Conditional at `inbound` (`:135`), `control_line` (`:286`) and `split_message` (`:441`); Excess Number of Function Arguments (5) at `deliver_bot_line` (`:326`) and `resolve_outbound_tags` (`:348`); and Deep, Nested Complexity plus Complex Method (cc 12) at `split_message` (`:417`).

The numbers point at real duplication and mixed jobs:

- `deliver_line` and `deliver_bot_line` are the same function: send a request, read `Accepted` (no reply), `Failed` (a fixed refusal line chosen by the code) or anything else (the generic line). They differ in the request and the refusal table. Today each repeats the response match.
- `resolve_outbound_tags` takes five arguments that are all fields of `Gateway`; its only caller passes them one by one.
- `split_message` mixes three jobs in one loop: where to cut a window, the cut itself, and skipping the separators after it.
- `inbound` and `control_line` each pack several unrelated tests into one `if`.

A senior developer would name these. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `deliver_line` (`HumanInbound`) and `deliver_bot_line` (`BotInbound`) match the response identically except the refusal table (`refusal_line` versus `bot_refusal_line`). | `src/gateway.rs:~313-345` | read |
| `resolve_outbound_tags` has one caller, `Gateway::outbound`, passing `self` fields. | `:209`, `:348` | read |
| `inbound` returns `Ok(None)` before `record_id` is called when the event is from a bot or from another author; `record_id` persists the seen id before any delivery. | `:130-150` | read |
| A lease code is 12 characters of lowercase hex digits (the daemon issues it with `random_hex::<6>`, which writes `{byte:02x}`); `control_line` replies with a fixed line otherwise. | `src/gateway.rs:284-295`, `src/daemon/remote.rs:169`, `src/daemon.rs:289` | read |
| `split_message`: cut at the last `\n` in the window, else the last space, never at the window start, then skip leading `\n` and spaces; empty text or `max_chars == 0` gives no pieces. | `:417-449` | read |
| Existing tests: `split_message_uses_newline_then_space_and_never_splits_scalars` (`tests/gateway.rs:74`), `gateway_filters_author_and_deduplicates_before_delivery_across_restart` (`:228`), `gateway_posts_fixed_lines_for_unbound_and_control_channels` (`:390`), `gateway_maps_daemon_refusals_without_copying_daemon_text` (`:439`), `gateway_maps_rate_queue_and_exited_refusals` (`:512`), the `gateway_bots.rs` suite for the bot path. | `tests/gateway.rs` | read (names only; no claim of coverage: the split test does not pin newline over space, see section 4) |

## 3. Target shape

All in `src/gateway.rs`; names are the contract, bodies may differ in detail.

1. `async fn deliver(daemon: &mut Client, request: Request, refusal: fn(&str) -> &'static str) -> anyhow::Result<Option<String>>` (free function: it uses no `Gateway` state): `Accepted` gives `None`, `Failed { code, .. }` gives `Some(refusal(&code).into())`, any other response `Some("the message could not be delivered")`. `deliver_line` and `deliver_bot_line` are removed; `inbound` and `inbound_bot` build the `HumanInbound` or `BotInbound` request and call it with `refusal_line` or `bot_refusal_line`.
2. `resolve_outbound_tags` becomes a method `fn outbound_tags(&self, message: &HumanOutboundMessage) -> Option<Vec<String>>` with the same body reading `self.paired_author`, `self.allowed_bots`, `self.away_tag`, `self.away_tag_bots`. `outbound` calls `self.outbound_tags(message)` (shared borrows only).
3. `inbound`: the guard `event.bot.is_some() || event.author != self.paired_author || !self.record_id(..).await?` becomes two statements in the same order: first `if event.bot.is_some() || event.author != self.paired_author { return Ok(None); }`, then `if !self.record_id(&event.channel, event.message_id).await? { return Ok(None); }`. Order and short-circuit are unchanged (`record_id` runs only for a paired human author).
4. `fn is_lease_code(text: &str) -> bool` (free, pure): `text.len() == 12 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))`; `control_line` uses it. One caller, kept because it names the format of a daemon-issued code and keeps `control_line` about the protocol.
5. `split_message`: `fn cut_point(window: &[char]) -> usize` (free, pure) holds the cut rule for a window that does not end the text: `window.iter().rposition(|c| *c == '\n').or_else(|| window.iter().rposition(|c| *c == ' ')).filter(|&index| index > 0).unwrap_or(window.len())`. It must be exactly this shape: a newline found at index 0 is `Some(0)`, is filtered to the window end and does NOT fall through to a space search (today's code takes the newline branch and skips the space branch). Worked example that any faithful version keeps: `split_message("\nab cd", 4) == ["\nab ", "cd"]`; a "newline at index above 0, else space" version gives `["\nab", "cd"]` and is wrong. The loop calls `cut_point(&chars[start..end])` only `if end < chars.len()` (the final window is never searched), adds `start` to the result, pushes the piece and skips separators with `matches!(chars[start], '\n' | ' ')`. Keep the nesting flat (no `if index > 0` inside a match arm).
6. Everything else (`bind_channel`, `bot_notice`, `outbound_done`, `record_id`, `report_done`, `read_seen`, `persist_seen`, `refusal_line`, `bot_refusal_line`, `render_outbound`) is unchanged.

## 4. Behaviour preservation (pins)

The consultant showed the existing tests leave these unpinned today; add them to `tests/gateway.rs` as named tests before the change and show them green on the current tree (expected values are literals worked by hand):

- `split_message_prefers_a_newline_over_a_later_space`: `("a b\nc d", 5) == ["a b", "c d"]` (a space-first version gives `["a", ...]`).
- `split_message_does_not_cut_at_window_start`: `("\nab cd", 4) == ["\nab ", "cd"]`.
- `split_message_does_not_search_the_final_window`: `("ab cd", 5) == ["ab cd"]`.
- `gateway_ignores_a_bot_event_even_from_the_paired_author`: an event with `bot: Some(..)` and `author == paired author` returns no reply, is not recorded (no state file) and nothing reaches the daemon.
- `gateway_control_channel_rejects_near_miss_lease_codes`: `"0123456789abc"` (13 characters) and `"00000000000g"` each get the fixed `send the code that a2amx team up printed` line.

Each is shown failing under its mutant in the tester pass (priority swapped; `index > 0` to `>= 0` at the window start; `end < len` to `<=`; bot operand deleted; length check removed; `a..=f` widened to `a..=z`).

Mutation plan for the rest (each `?` and each early return is a mutant): `deliver` Accepted / Failed / other arms; the choice of the bot refusal table; `inbound` author guard, dedup guard and their order (a foreign author's id must not be recorded, already pinned at `tests/gateway.rs:253-262`); `outbound_tags` for each branch (human away or not, `sender_receives`, bot address unknown); the separator skip. Expected equivalent: none known. The spec does not say how an empty `text` or `max_chars == 0` is covered; the tester reports it.

## 5. Order of work, and acceptance

1. Add the five pins, run `cargo test --test gateway --test gateway_bots --test gateway_bot_reply --test gateway_away_tags` green before the change.
2. Make the change; no existing test edited.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, all clean.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/gateway.rs tests/gateway.rs`: no `warn:` line for `src/gateway.rs`, and no `warn:` line in `tests/gateway.rs` that the pins introduced (compare with the count before). If one remains, the developer reports the cs line and the reason; the architect judges (no contortion).
5. `git status --short` shows only the assigned files.

## 6. Out of scope

Behaviour changes of any kind, `tests/gateway.rs` (itself has cs findings; a later spec), moving the lease-code format into a shared module with the daemon (`src/daemon/remote.rs` issues the codes; a later spec if the owner wants one definition).

## 7. Review record (pre-lock)

Consultant findings, all accepted: (1) `cut_point` must take the window only and keep the index-0 newline rule (a trap that changes `"\nab cd"`); (2) three split mutants survive today (priority, `> start`, final window), now pins; (3) the `bot.is_some()` guard is unpinned on the delivery path, now a pin; (4) the lease code length and character-class upper bound are unpinned, now a pin; (5) `deliver` and `is_lease_code` are not needless wrappers, kept; (6) cs expectations; (7) the claims row for the existing tests no longer implies coverage.

## 8. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. Amendment during implementation (architect, after the developer's report): the `split_message` tests, old and new, moved to the new `tests/gateway_split.rs` (section 0 had allowed only appends to `tests/gateway.rs`).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | `cut_point(chars, start, end)` shape hid a trap: a newline at window index 0 blocks the space fallback; a "newline above 0, else space" version changes `"\nab cd"` | target shape changed to `cut_point(window)` with the exact rule and a worked example | engineering |
| Draft review | consultant | Three split mutants, the bot-guard operand, and the lease-code length and `a..=f` bound had no pin; the claims row implied coverage from test names | five pins added before the change; claims row reworded | engineering |
| Architect review | architect | The developer's appended pins added a Low Cohesion warn to `tests/gateway.rs` (verified in a scratch copy: absent without the three split pins) | split tests, old and new, moved to `tests/gateway_split.rs` (fix request 1); the file is a pure-function target | engineering |
| Tester pass | tester | Gap: `max_chars == 0` has no test (deleting the guard hangs for non-empty text) | pin `split_message_with_a_zero_limit_returns_no_pieces` (fix request 2) | engineering |
| Tester pass | tester | Gap: `outbound_tags` falls back to the raw address if `parse_bot_address` fails; the real daemon never sends such an address, so no test reached the branch | pin through a bounded fake daemon (`gateway_outbound_drops_a_non_human_address_that_is_not_a_bot_address`) (fix request 2) | engineering |
| Developer, tested by the architect | developer, architect | Whole `cargo test` failed 2 of 2 runs for the developer at `tests/discord/gateway_backlog.rs` `server_heartbeat_request_without_ack_ends_in_zombie_close`; the architect reproduced it in 2 of 6 isolated runs. It is a 3j6 pin the architect accepted after three green runs without analysing what the random first-heartbeat jitter does to it | not a 3j8 change; spec 3j9 adds a jitter seam. Architect miss | engineering |

Result: `src/gateway.rs` cs score 10.00 (7 findings cleared); `tests/gateway_split.rs` 10.00; `tests/gateway.rs` keeps its 7 baseline warns, no new one; `tests/gateway_bot_reply.rs` keeps its 1 baseline warn. Tester: 20 of 20 named mutants killed; the 2 survivors became pins and were killed by the developer (guard deletion by `timeout 60`, fallback mutant by the new pin). Fresh architect run: `cargo test` 1860 passed, 0 failed; clippy `-D warnings` and `fmt --check` clean. No verification-debt rows added.
