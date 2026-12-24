# Spec 3j189: name the shared tail of the Slack watch tests, split two two-subject tests

## 0. Status

LOCKED. Scope: `tests/slack/watch/reconnect.rs`, `tests/slack/bots.rs`,
`tests/messaging/limits_and_envelopes.rs`. Does not touch `src/`, other tests, or `AGENTS.md`.
Location: main checkout, branch `develop`. Context: `a2amx-test-helpers-3j189-2026-12-24`.

## 1. Why

CodeScene reports duplication in the two Slack files and large assertion blocks in the messaging
file. Read as code: three reconnect tests end in the same six lines, so the part that differs (how
the first connection fails) has to be picked out; several bot tests repeat "start the watch, take
the first event, check what was acked"; and two messaging tests each cover two subjects.

## 2. `tests/slack/watch/reconnect.rs`

Add `async fn assert_delivers_after_one_reconnect(ws_url: &str, expected_text: &str)`: the
`http_fake(vec![auth_ok(), open_ok(ws_url), open_ok(ws_url)])`, watch, `next_event`, text
assertion and `connections_opened == 2` assertion as written in the tests today. Use it in every
test whose tail is exactly that (`watch_reconnects_after_a_disconnect_envelope_with_a_new_url`,
`watch_reconnects_on_oversized_frame`,
`watch_reconnects_on_an_oversized_fragmented_message`). A test with another configuration,
connection count or extra assertion stays as it is. Server closures are not changed.

## 3. `tests/slack/bots.rs`

Add `async fn first_event_and_assert_acked(envelopes: Vec<Value>, allowed: &[(&str, &str)], acked:
&[&str]) -> Event`: `bot_watch`, `next_event`, `assert_acked` on `acked` while the fixture is
still alive, then return the event. Use it in exactly these four tests:

- `unlisted_bot_is_dropped_when_only_another_bot_is_allowed`
- `own_user_id_is_dropped_even_when_listed_in_allowed_bots`
- `human_escaped_mention_is_delivered_with_unescaped_text`
- `bot_raw_mention_of_other_user_is_dropped`

Today they assert on the event before the acks; after this the acks are checked first. That only
changes which failure is reported first and is allowed. The acked ids stay literals at the call
site. Every other test stays as it is.

## 4. `tests/messaging/limits_and_envelopes.rs`

Split, moving assertions unchanged, keeping their relative order within each resulting test:

- `limits_and_message_states_have_locked_values` into `limits_have_locked_values` (constants and
  `Limits::default()`) and `message_states_have_locked_names_and_openness` (the state table and
  the unknown state).
- `names_hosts_and_addresses_follow_reserved_namespace_rules` into
  `names_and_hosts_follow_reserved_namespace_rules` (every `validate_name` / `validate_host`
  assertion, the `default_host_name` one included) and
  `addresses_and_local_parts_follow_the_host` (`address` and `local_part`).

## 5. Out of scope

`rate_limits.rs`, `bot_reply.rs`, `slack/watch/credentials.rs`, the `send_tagged` tests, any
other finding, `src/`.

## 6. Acceptance

1. `cargo test --test slack --test messaging`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass. Full `cargo test` passes
   (architect).
2. Test count: unchanged in the Slack target, plus 2 in the messaging target; no test lost.
3. Every literal and assertion of the old tests is still asserted.
4. CodeScene: no added finding; record which clear (architect). A finding that stays is not a
   failure and gets no further change.

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| three reconnect tests share the tail | `reconnect.rs` lines 41-46, 464-469, 517-522 | probed with `rg` |
| `bot_watch` returns the watch and both fakes, which live until it is dropped | `slack/bots.rs:40-58` | read |
| acks can be awaited before the helper returns | `assert_acked` calls `wait_for_acks` | read |
