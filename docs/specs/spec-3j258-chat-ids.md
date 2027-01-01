# Spec 3j258: typed channel and category ids at the chat seam

## 0. Status

LOCKED.

**Scope.** Edit `src/gateway.rs`, `src/chat.rs`, `src/relay.rs`, the `ChatProvider` impls in
`src/discord.rs` and `src/slack.rs`, the event construction in `src/discord/watch.rs` and
`src/slack/envelope.rs`, and in `tests/relay/`, `tests/slack/`, `tests/discord/` and
`tests/gateway*.rs` only what the new types force to compile. Does not touch: the inherent
methods of `Discord` and `Slack`, `relay_files`, `config`, `CHANGELOG.md`, `AGENTS.md`, any
other file. Main checkout, branch `develop`, context `a2amx-i33-e131`. Public test seams:
`ChatProvider`, `ChatWatch`, `Gateway`, `relay::run`.

## 1. Why

A channel id travels from `ensure_text_channel` through relay's maps and the gateway core back to
`send` as a plain string, next to channel names, addresses and message text of the same type.
`ChatProvider::send(channel, text)` and `ensure_text_channel(category, name)` accept their two
arguments swapped without a compile error. Two opaque types make those swaps fail to compile at the
trait, in relay and in the gateway core; inside a provider adapter the ids are strings again.

This does not clear the CodeScene "String Heavy Function Arguments" finding on `src/slack.rs`:
a probe that typed both ids left it, and only a third type for channel names cleared it. A name
type would exist for the metric only and is rejected. Typing the inherent `Discord` and `Slack`
id methods (`ensure_category`, `ensure_text_channel`, `send`, `send_tagged`) is rejected too: in
`src/` only the trait impls call them, and it would change about 30 test call sites.

## 2. `src/gateway.rs`

Add, beside `Event`:

```rust
/// A chat provider's channel id: opaque, not validated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelId(String);

/// A chat provider's category id: opaque, not validated. Slack has no categories and uses the name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CategoryId(String);
```

Each has `From<&str>`, `From<String>` and `pub fn as_str(&self) -> &str`, and nothing else (no
`Deref`, `Display`, `Default` or comparison with `str`).

Use `ChannelId` for: `Event::channel`, `Outbound::channel`, the `control_channel` field and the
`Gateway::new` parameter, the key of `channels`, the second half of the `bot_notices` key, the
parameter of `bind_channel`, `unbind_channel` (`&ChannelId`) and `record_id` (`&ChannelId`), the
return of `channel_for` (`Option<&ChannelId>`) and the parameter of `render_outbound`
(`&ChannelId`).

`seen`, `read_seen` and `write_seen` keep `String` keys, so the dedup file is unchanged;
`record_id` converts with `as_str()`.

## 3. `src/chat.rs`

`ensure_category` returns `CategoryId`; `ensure_text_channel` takes `category: &CategoryId` and
returns `ChannelId`; `send` and `send_tagged` take `channel: &ChannelId`. `name: &str` and
`text: &str` stay.

## 4. `src/relay.rs`

`category_ids: HashMap<String, CategoryId>`, `channel_ids: HashMap<String, ChannelId>`,
`ControlChannel::id: ChannelId`; `ensure_category`, `ensure_channel`, `post_line`, `post_tagged`
and `send_pieces` use the types. No control flow changes.

## 5. Providers and watchers

- `src/discord.rs` and `src/slack.rs`, `ChatProvider` impls only: pass `as_str()` to the inherent
  methods and convert their returned strings with `.into()`. Discord's unsupported `send_tagged`
  still takes `_channel: &ChannelId`. Slack's `ensure_category` validates and returns the name as
  now; its `ensure_text_channel` validates and joins `category.as_str()`, and its `map_err` stays.
- `src/discord/watch.rs` `parse_message_event` and `src/slack/envelope.rs`: build
  `Event::channel` from the same string as now.

## 6. Tests

Only conversions at construction, call and assertion sites (`.into()`, `.as_str()`), and the fake
provider's signatures in `tests/relay/provider_seam.rs`. No assertion is removed, weakened or
reordered; no expected literal changes (required imports, and a `category.as_str()` binding in the
fake before it formats the name, are part of this); no test is added or renamed. A new pin is not needed: the
change adds no runtime behaviour, and the swap it prevents is rejected by the compiler.

## 7. Out of scope

A channel-name type; validation inside the new types; the inherent provider methods; Slack's
`call` token and method strings; the other ledger rows (E162, E34, E56, E127).

## 8. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass. Test
   counts equal the baseline's (run `cargo test` before editing).
2. `rg -n '\b(channel|category|control_channel)\s*:\s*&?(str|String)\b' src/chat.rs src/gateway.rs src/relay.rs`
   matches nothing. On the old code it matches 15 lines. It does not see map types, return types,
   `ControlChannel::id` or `bot_notices`; those are read in item 4.
3. Architect, after staging: `scripts/codescene-count.sh` comparison of `HEAD` against `--index`
   shows nothing added. E131 remains. The developer does not run this.
4. Reader check (architect): every type listed in sections 2 to 4 is in place, and the diff under
   `tests/` is only what section 6 allows.

## Claims about existing code

| claim | file:line | how |
| --- | --- | --- |
| The seam passes ids as `&str`/`String` | `src/chat.rs:16-29` | read |
| `chat.rs` imports `Event` from `gateway`; `gateway.rs` imports nothing from `chat` | `src/chat.rs:5`, `src/gateway.rs:9-11` | read |
| The dedup file is a map of channel string to id string | `src/gateway.rs:428-470` | read |
| The inherent id methods are called from `src/` only by their trait impls | `src/discord.rs:370-400`, `src/slack.rs:428-470` | grep |
| Typing both ids leaves the `src/slack.rs` finding | signature-only probe with `cs check` | probed |

## Amendment 1: pin the posted channel

The tester's mutant that made the Slack trait `send` post to another channel survived: the existing
test checked only the request path, before this change too. `send_and_watch_forward_through_the_provider_trait`
in `tests/slack/provider.rs` now also asserts the posted `channel` field. This replaces section 6's
statement that no new pin is needed. Scope: that one assertion, made by the architect.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex GPT-6; developer Gemini Helium (Medium), one
model slot; tester opencode-go/deepseek-v4.1-flash (harness advisor attached, model not queried).
BLOCKED/amend cycles: 0. Change tag: engineering (the finding it started from stays).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Acceptance 3 named a comparison the script cannot run on unstaged work | Reworded to `--index`, assigned to the architect |
| Draft review | consultant | The "called only by trait impls" claim covered all inherent methods; `auth_test` and constructors are called elsewhere | Narrowed to the id methods |
| Draft review | consultant | Adapter details missing (Slack validation and `map_err`, Discord unsupported `send_tagged`, fake provider body) | Added to sections 5 and 6 |
| Architect review | architect | Provider impls spelled `crate::gateway::` paths in each signature | Replaced with one `use` per file |
| Tester pass | tester | A mutant posting to another channel through the Slack trait `send` survived; the gap predates this change | Amendment 1 assertion; the architect re-ran the mutant and it fails |

Mutants: 12 run by the tester, 11 killed, 1 survivor closed above. Relay changes are types only.
