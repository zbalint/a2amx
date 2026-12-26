# Spec 3j204: a default Slack envelope and named gateway test bots

## 0. Status

LOCKED.

Scope: `tests/slack/watch.rs`, the `message_envelope` call sites in `tests/slack/bots.rs`,
`tests/slack/provider.rs`, `tests/slack/watch/{credentials,events,reconnect}.rs`, and
`tests/gateway_bots.rs`. Tests only. Main checkout, branch `develop`, base `2128ad1`. Context:
`a2amx-codescene-triage-2026-12-22`. Reference: `target/scratch/3j204-trial/trial.diff`.

## 1. Why

`message_envelope` takes five strings; 25 of its 29 callers repeat the same sender and channel, so
the few that differ do not stand out, and the signature's order (user, channel) is the reverse of the
JSON's. `bot_event` takes an id and a name that always belong together, spelled at each of its 14
calls. Ledger E152, E153. Rejected: a four-field `MessageEvent` struct (about 130 more lines and a new
Low Cohesion finding in `reconnect.rs`); reusing `Actor` (it speaks Slack envelopes, has no name, and
`gateway_bots` is another test binary).

## 2. `message_envelope` (tests/slack/watch.rs)

```rust
/// Ordinary channel message from `U12345678` in `C12345678`.
pub(super) fn message_envelope(envelope_id: &str, text: &str, ts: &str) -> Value
```

The JSON is otherwise unchanged. The four callers that differ set the field on the returned value,
next to where the test builds it:

- `bots.rs` `Actor::say`: `["payload"]["event"]["user"]` = `self.user_id` (before the `bot_id` line).
- `provider.rs` `send_and_watch_forward_through_the_provider_trait`: user `U11111111`.
- `watch/events.rs` `watch_rejects_bad_ids_and_empty_text`: channel `D12345678` for `E1`, user `x`
  for `E2`.

`tests/slack/watch_envelopes.rs` has its own private function of the same name and is not touched.

## 3. `bot_event` (tests/gateway_bots.rs)

```rust
struct Bot { author: &'static str, name: &'static str }
const ASSISTANT: Bot  // "UASSIST99", "assistant"
const OTHER: Bot      // "UOTHER111", "other"
fn bot_event(channel: &str, message_id: u64, bot: Bot, text: &str) -> Event
```

A test that needs a mismatched id and name spells `Bot { author: .., name: .. }` at the call.
Assertions keep their literals.

## 4. Out of scope

Every other helper, `watch_envelopes.rs`, `src/`, fixtures, changelog. `tests/slack/watch.rs` and
`gateway_bots.rs` keep their file-level String Heavy finding (E189, E188). The architect updates the
ledger.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test slack -- --list` and `--test gateway_bots -- --list` are unchanged.
- Every envelope and `Event` a test builds equals the one at HEAD. No test would notice some slips
  (another rejected id, another `OTHER` name), so the developer and the tester compare the diff
  input by input, invalid values and `OTHER.name` included. `Actor::say` sets the user for humans
  too.
- CodeScene compare on formatted files: both Excess Number of Function Arguments findings are gone,
  no finding is added. Some Code Duplication findings in `watch/events.rs` also stop being reported
  because their partners got shorter; that is not claimed as a fix.
- Mutants, each isolated in a scratch copy: in the helper, another valid default user (`U22222222`) and
  another valid default channel (`C22222222`), separately (tests that pin author or channel fail); each of the four overrides removed, one at a time
  (the test that relies on it fails, or, if none does, say which and report it as a gap already
  present at HEAD); the two `name` values swapped with the authors fixed (a test pinning
  `bot:assistant` fails). A survivor is classified with evidence before it is called pre-existing.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| 29 call sites, 25 ordinary, 4 differing | `tests/slack` | probed by developer; counts by `rg -c` read by architect |
| `watch_forwards_a_channel_message_and_acknowledges_it` pins channel `C12345678` and author `U12345678` | `watch/events.rs:17` | read by developer |
| the dropped-input tests see `hi` before `ok` if either `E1`/`E2` override is removed | `watch/events.rs:128-143` | read by consultant |
| the trial passes slack (97), gateway_bots (8), fmt, clippy | scratch trial | probed by developer |
