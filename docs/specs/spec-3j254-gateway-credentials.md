# Spec 3j254: typed gateway credentials

## 0. Status

LOCKED

Scope: may edit `src/relay_files.rs`, `src/discord.rs`, `src/discord/watch.rs`, `src/slack.rs`,
`src/slack/watch.rs`, `src/commands/gateway.rs`, `src/gateway_launch.rs`, `src/relay.rs`, and files under
`tests/` that build a `Loaded`, `DiscordConfig` or `SlackConfig` or read their token fields. Does not touch
`src/chat.rs`, `src/gateway.rs`, `src/config/`, docs or `AGENTS.md`. Main checkout, `develop`; context
`a2amx-i33-e130`. Test seams: the public `relay::load` / `Loaded`, the two config constructors and the fake
Discord and Slack servers.

## 1. Why

`DiscordConfig::new(token: String, guild_id: String)` and `SlackConfig::new(bot_token, app_token,
workspace_id)` take secrets and ids that the compiler cannot tell apart, `Loaded` carries an
`app_token: Option<String>` that forces an "internal error: missing Slack app token" branch in
`commands/gateway.rs`, and `Loaded` derives `Debug` over the raw tokens, unlike the two config types, which
redact them. No logging of `Loaded` was found (not an exhaustive audit); it stays printable, so its `Debug`
must not expose values.

Rejected: blanket `From<String>` conversions (the swap moves to `.into()`); a channel-id type through
`ChatProvider`, relay and the gateway core (a large change whose only new protection is channel against
message text); typing only Discord (leaves the two Slack tokens swappable).

## 2. Token types

`src/discord.rs` gets `pub struct Token` and `src/slack.rs` gets `pub struct BotToken` and
`pub struct AppToken`. Each has a private `String`, derives `Clone, PartialEq, Eq`, has
`pub fn new(value: String) -> Self` and `pub fn expose(&self) -> &str`, and a hand-written `Debug` that prints
exactly the type name (`Token`, `BotToken`, `AppToken`). No `Display`, `From`, `Into`, `Deref` or `AsRef`. `new` does not
validate: the prefix checks stay where the files are read.

`DiscordConfig.token` is `discord::Token`; `SlackConfig.bot_token` is `BotToken` and `.app_token` is
`AppToken`; the constructors take those types and `String` ids. Every use of a token value goes through
`expose()`: in `slack.rs` the calls at lines 185, 227, 253 and 286 pass the bot token and the one at 302 the
app token; `slack/watch.rs` reads no token. `Slack::call` keeps `token: &str`.

## 3. `relay_files`

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Credentials {
    Discord(crate::discord::Token),
    Slack { bot: crate::slack::BotToken, app: crate::slack::AppToken },
}
```

`Loaded` replaces `provider`, `token` and `app_token` with `pub credentials: Credentials` and gains
`pub fn provider(&self) -> Provider`, derived from the variant. `load` builds the variant at the existing
reads, in the same order (config, bot file, app file, then workspace id and pairing), so every error stays.

`commands/gateway.rs` matches on `loaded.credentials.clone()`; the "missing Slack app token" branch goes.
`gateway_launch.rs` and `relay.rs` call `loaded.provider()`.

## 4. Tests

Existing tests change only in how they build or read these values; no expected value or assertion meaning
changes. The test constructors are in `tests/common/fake_discord/` (`guild.rs`, `http.rs`, `ws.rs`),
`tests/discord/`, `tests/slack/`, and `tests/relay/sync_and_members.rs:101-103` assigns the token of a `Loaded`.
In `tests/relay/config_loading.rs`, `slack_load_reads_bot_and_app_token` pins the whole `Credentials::Slack`
value (bot and app differ) and `provider()`, and the Discord load test pins `provider()` as well. New named
tests there: the `Debug` output of a `Loaded`, for each provider, contains no token value (fails on the old
code); and the `Debug` of each token type is exactly its type name.

## 5. CodeScene

`src/discord.rs` loses "String Heavy Function Arguments". `src/slack.rs` keeps it: the remaining strings are
channel ids, names, message text and `call`'s token and method, accepted as ledger debt (the architect records
it). The compare groups by file and rule, so also check that no finding replaced another in a changed file.
No finding is added anywhere, tests included: measure with `scripts/codescene-count.sh`, `origin/develop`
against `--index`, then unstage.

## 6. Out of scope

Channel, workspace and guild id types; token validation; `Display`; zeroizing memory; any change to file
reading, error text, config keys or the wire.

## 7. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. `rg -n '(bot_|app_)?token: (Option<)?String' src/relay_files.rs src/discord.rs src/slack.rs` matches nothing.
3. §5 holds by the compare output.
4. Tester mutants, each isolated to the `relay` test binary and killed by a named test there: each new `Debug`
   prints its value; `provider()` returns the other provider for each variant; `load` wraps the bot file's string
   as the app token and the app file's as the bot token (paths and prefix checks unchanged).

## 8. Claims

| claim | file:line or test | how |
| --- | --- | --- |
| `Loaded` derives `Debug` with `token`, `app_token` | `src/relay_files.rs:21-30` | read |
| reads and order: config, tokens, workspace id, pairing | `src/relay_files.rs:75-104`; the test at `config_loading.rs:518-539` covers config and the two tokens | read |
| only producer of the missing-app-token branch | `src/commands/gateway.rs:131-135` | read |
| provider users of `Loaded` | `gateway_launch.rs:150`, `relay.rs:458`, `commands/gateway.rs:124` | read (rg) |
| discord token uses | `discord.rs:263`, `discord/watch.rs:266,283` | read (rg) |
| typing the token alone clears discord's finding; slack's stays | scratch copy, `cs check` | probed |
| the value test can tell bot from app; the prefix test cannot see a swap after the reads | `tests/relay/config_loading.rs:280-318` | read (consultant) |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Design consult | consultant | typing only the constructors, or `From<String>` conversions, would leave the swap; `Loaded` derived `Debug` over raw tokens | types built where the files are read, no conversions, redacted `Debug` (engineering) |
| Draft review | consultant | the acceptance grep missed both Slack fields; the mutants were not isolated and a field swap after wrapping would not compile; a full-value absence check alone would pass a partial leak | §2, §4 and §7 amended before lock |

Implementation, tester pass and architect review: no problem found. Six mutants killed, no survivor.
CodeScene from `origin/develop`: no added finding (91 to 90); `src/slack.rs` keeps its file-level finding.
