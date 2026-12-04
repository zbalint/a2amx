# Spec 3iw: a chat-provider seam under the gateway relay (spec A of the Slack provider)

## 0. Status

LOCKED after consultant review m_11043 (applied: pin 3 rewritten to a rejecting stub, the `pair` and `await_code` signatures, the stub mechanism, `pub mod chat`, adapter style, the argument-rewrite and import lines of section 4, the `discord` row of the module table, the deferrals of section 5; no rule of the target shape changed). Context `a2amx-slack-provider`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base the commit that carries this spec.

Scope (may edit): new `src/chat.rs` and its `pub mod chat;` line in `src/lib.rs` (public: `run` exposes the bound and the integration tests implement the trait); `src/relay.rs`; `src/discord.rs` (one trait impl for `Discord`) and `src/discord/watch.rs` (one trait impl for `Watch`); `src/commands/gateway.rs` (build `Discord` from the config and pass it to the relay); `tests/relay/` (mechanical argument rewrite at the call sites of section 4, one new module `tests/relay/provider_seam.rs` registered in `tests/relay/main.rs`); `docs/architecture.md` and the `relay`, `discord` and new `chat` rows of the module table in `AGENTS.md` (same commit as the responsibility move).
Does not touch: `src/gateway.rs` (including `Event`, `MAX_CHAT_CHARS`, `split_message`), `src/relay_files.rs`, `src/config/`, `src/layout.rs`, `src/gateway_launch.rs`, `src/gateway_proc.rs`, `src/cli.rs`, the inherent API of `Discord` and `Watch` (every existing `pub` item keeps its signature and behavior), `tests/discord/`, `tests/common/fake_discord.rs`, every file format, every user-visible text for a Discord setup.

## 1. Why

The owner wants a second remote messaging provider, Slack, one provider active at a time (decided 2026-12-04, with the slicing "seam first, then Slack"). `src/gateway.rs` is already chat-independent, but `src/relay.rs` is not: it imports `Discord`, `DiscordConfig` and `Watch`, builds the client inside `run` and `pair_only`, and words its pairing lines and fatal errors with the literal "Discord". Slack cannot be added without either copying the relay (rejected: it duplicates pairing, sync, outbound and reconnect logic) or giving the relay a seam. This spec adds the seam and changes no behavior: Discord is the only implementation, and the existing relay tests are the pins.

Rejected: one spec for the seam and Slack (a Discord regression would be hard to tell from new code); a `dyn` trait object (the relay owns one provider for its whole life, so a generic costs nothing and avoids boxing futures); an `async_trait` dependency (native `impl Future` in traits is available at the pinned toolchain); a trait over `DiscordConfig` (config shapes differ per provider and belong to the provider's own constructor); moving `Event` or the length limit out of `gateway` (spec B decides what Slack needs there, with Slack's real limits).

Prior lesson: spec 3iu split `relay::run` and `relay::pair` and left them unchanged in signature; the tick tests there depend on timing, so this spec must not reorder any await in `run`, `serve` or `pump`.

## 2. Target shape

New module `src/chat.rs`, owning one decision: what the relay needs of a chat service. About 40 lines, no policy.

```rust
pub trait ChatWatch: Send {
    fn recv(&mut self) -> impl Future<Output = anyhow::Result<Event>> + Send;
}

pub trait ChatProvider: Send + Sync + 'static {
    type Watch: ChatWatch + 'static;
    fn name(&self) -> &'static str;
    fn valid_user_id(&self, id: &str) -> bool;
    fn member_count(&self) -> impl Future<Output = anyhow::Result<u64>> + Send;
    fn ensure_category(&self, name: &str) -> impl Future<Output = anyhow::Result<String>> + Send;
    fn ensure_text_channel(&self, category: &str, name: &str)
        -> impl Future<Output = anyhow::Result<String>> + Send;
    fn send(&self, channel: &str, text: &str) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn watch(&self) -> Self::Watch;
}
```

- `name` is the display name used in user-visible lines (`"Discord"`).
- `valid_user_id` replaces the relay's call to `relay_files::valid_id` on the pairing author in `pair`, so a provider with another id shape (Slack ids are letters and digits) decides what a user id is.
- The four async methods are exactly the calls `Relay` and `connect_control` make on `Discord` today: `member_count`, `ensure_category`, `ensure_text_channel`, `send`. `watch` is the existing `Discord::watch`.
- Errors are `anyhow::Error`: the relay never branches on a provider error, it logs it, adds context, or propagates it (read in section 6). A provider keeps its own typed error and converts at the trait impl.

`src/relay.rs`:

- `pub async fn run<P: ChatProvider>(loaded: Loaded, chat: P, mut io: Io) -> anyhow::Result<()>` and `pub async fn pair_only<P: ChatProvider>(loaded: Loaded, chat: P, mut io: PairIo) -> anyhow::Result<()>`: the second argument is now the provider instead of `DiscordConfig`; the body no longer calls `Discord::new`.
- `Relay<P: ChatProvider>` holds `chat: P` where it held `discord: Discord`; `serve` takes `P::Watch`; `connect_control`, `pair` and `await_code` are generic the same way, with these signatures: `connect_control<P: ChatProvider>(loaded: &Loaded, chat: &P) -> anyhow::Result<(String, P::Watch)>`, `pair<P: ChatProvider>(loaded: &Loaded, chat: &P, control_channel: &str, watch: &mut P::Watch, io: &mut PairIo) -> anyhow::Result<Pairing>` (it needs the provider for `valid_user_id` and `name`), and `await_code<W: ChatWatch>(name: &str, watch: &mut W, control_channel: &str, code: &str) -> anyhow::Result<String>` (it needs only the name for its `{} gateway stopped` text).
- Every `Discord` literal in a user-visible line becomes `chat.name()`: the two `paired with {} account {}; starting the gateway ...` announcements, the pairing warning `already paired with {} account {} in server {}`, the confirm prompts `replace {} account {} with {}? [y/N]` and `bind {} account {author}? [y/N]`, the pairing refusal `the message author is not a {} user ID`, and the two `{} gateway stopped: {error}` errors (the word "server" in two of these lines stays; spec B decides the per-provider noun). For Discord every one of these texts is byte-for-byte unchanged.
- The author-id check in `pair` is `chat.valid_user_id(&author)`; `relay_files::valid_id` stays in `relay_files` for the files' own use.
- The three `tracing::warn!` messages that say "Discord reply failed" and "Discord outbound post failed" become `chat reply failed` and `chat outbound post failed` with a `provider = name` field. This is the one log-text change; no test pins these strings (section 6, grep).
- No await moves: the order inside `run`, `serve`, `sync`, `pump` and the tick arms is unchanged.

`src/discord.rs` and `src/discord/watch.rs`: `impl ChatProvider for Discord { type Watch = Watch; ... }` and `impl ChatWatch for Watch`. Each method is written as an `async fn` in the impl (allowed against the trait's `-> impl Future + Send`; a hand-written `fn ... -> impl Future { async move {..} }` would trip `clippy::manual_async_fn`), calls the inherent method of the same name and converts the error with plain `From` (`?`), never `.context(...)`: the relay prints `{error}` and two tests pin the text that follows `gateway stopped:`. `name` returns `"Discord"`; `valid_user_id` calls the existing private `valid_id`. The inherent methods stay `pub` and unchanged (tests/discord uses them). These impls are adapters, not pass-through helpers: they carry the provider's typed error across the seam.

`src/commands/gateway.rs` (`run_gateway`): build the `Discord` from the loaded config exactly as the `DiscordConfig` is built now (`api_base`, `gateway_url`), call `Discord::new(config)`, and pass it to `relay::pair_only` and `relay::run`. Provider selection by config is spec B; this spec has one provider and no `match`.

## 3. Pins

The existing 46 relay tests and 31 discord tests are the behavior pins; none of their assertions changes. One new module, `tests/relay/provider_seam.rs`, pins what the seam promises, using a stub provider defined in that module (no network; it records calls and replays scripted events). Each pin is a named test:

1. `relay_uses_the_providers_name_in_pairing_lines`: a stub named `"Stubchat"` whose `valid_user_id` accepts digit ids pairs through `pair_only` with a digit author; the announce lines contain `Stubchat account` and never `Discord`.
2. `relay_uses_the_providers_name_in_a_fatal_watch_error`: a `pairing.json` with digit ids is written with `relay_files::write_pairing`, the stub's watch fails, and `run` (with `pair: None`) returns an error that contains `Stubchat gateway stopped:`.
3. `pairing_asks_the_provider_whether_the_author_is_a_user_id`: the stub's `valid_user_id` rejects every id; the author in the code message is `789`, a digits-only id that `relay_files::valid_id` accepts; `pair_only` fails with `not a Stubchat user ID` and `pairing.json` is not written. A digits check left in the relay would accept `789` and fail this pin. (An accepting stub with a non-digit author cannot be pinned: `write_pairing` and `validate_pairing` still require digit ids; that is spec B.)
4. `relay_syncs_channels_and_sends_through_the_provider`: with an agent listed by the daemon, after the control-channel calls the stub records `ensure_category` with the agent's team, `ensure_text_channel` with the category id it returned and the agent's name, and, for an outbound message, `send` with the channel id and each piece; the assertions name the arguments of the category and channel calls and the channel and the piece count of the sends (not the piece texts), so swapped arguments or a skipped piece fail.

Stub mechanism (the pins need it stated): the stub is `Sync`, records its calls in a `Mutex`, and keeps the receiver of a `tokio::sync::mpsc` channel in a `Mutex<Option<_>>` that `watch(&self)` takes once; the test feeds events through the sender. `pair` generates its code at run time and reveals it only through the `announce` line `post this code in the control channel: {code}`, so the test's `announce` closure parses the code and sends an event whose channel is the id the stub's `ensure_text_channel` returned for the control channel and whose text is the code. `Loaded` comes from `relay_files::load` after the existing gateway-file helper of `tests/relay`; the daemon comes from `tests/common`; `a2amx::gateway::Event` is public.

Pins 1-4 (and the pins 5-8 of amendment 1) cannot compile before the change (the stub needs `ChatProvider`); they are written first as compile-red and turn green with section 2, which the spec states instead of pretending a runtime red phase.

## 4. Test call sites

`relay::run` and `relay::pair_only` change their second parameter from `DiscordConfig` to the provider. The 24 direct calls under `tests/relay/` (`pairing.rs` 11, `outbound_and_reconnect.rs` 5, `sync_and_members.rs` 5, `main.rs` 2 in `spawn_relay` and `spawn_relay_on_thread`, `pairing_guards.rs` 1; `rg` counts at base) and the tests that go through those helpers pass `Discord::new(<the same config expression>)`; the helper's parameter stays a `DiscordConfig` and builds the `Discord` inside. Not every call passes the expression inline (`pairing.rs` around lines 420 and 425 passes a `config` variable; `startup_failures.rs` mutates `config.gateway_url` and goes through `spawn_relay_on_thread`), so the rewrite is of the second argument of `run` and `pair_only` whatever it is (`ast-grep` on the call, then review), plus a `use a2amx::discord::Discord;` line in each edited file. No assertion, name or timing changes; the diff of those files shows only the argument rewrites and the import lines.

## 5. Out of scope

- A Slack client, Slack config keys, a provider selector in `gateway.toml`, a `slack.token` file, per-provider secrets and pairing fields (`guild_id`, `discord.token`, the pairing record shape): spec B. This spec keeps every file format and config key.
- The pairing record's id validation (`relay_files::write_pairing`, `validate_pairing`, and `Loaded.guild_id` / `Pairing.guild_id`) still requires digit ids, so `valid_user_id` is half a seam until spec B moves that validation with it; `Event.message_id: u64` and the dedup file (Slack timestamps map to `u64` in the provider, decided in spec B); `MAX_CHAT_CHARS`, `split_message` and `Discord::send`'s own length rejection (Slack's limit forces a provider-level maximum or a `gateway` change); channel-name rules; the word "server" in the pairing line `in server {}` and in both `server has {} members` lines (`relay.rs` lines 93 and 331): spec B.
- `gateway_launch` secret names, the sandbox argument vector, `gateway_proc`, the daemon's `gateway` role and `Origin::Human`: unchanged.
- Any CodeScene-driven restructuring of `src/gateway.rs` (it scores 8.41, with findings this spec does not touch).
- Any new behavior, including provider-specific rate limiting.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `relay.rs` uses `Discord` only through `member_count`, `ensure_category`, `ensure_text_channel`, `send`, `watch`, `Watch::recv` and `Discord::new` | `src/relay.rs:11,31,79,90-106,233,265,280,316,325` | read |
| the relay never branches on a Discord error type: errors are `?`-propagated, `.context(...)`, logged with `%error`, or interpolated with `{error}` | `src/relay.rs:100-105,151,234,317,392` | read |
| `Discord` and `Watch` are `Send + Sync + 'static`-compatible: `run` is already spawned with `tokio::spawn` in tests | `tests/relay/main.rs:94` | read (the compiler confirms in implementation) |
| `relay_files::valid_id` and `discord::valid_id` accept the same set (1 to 20 ASCII digits) | `src/relay_files.rs:109`, `src/discord.rs:438` | read |
| two tests pin the text `Discord gateway stopped:` | `tests/relay/pairing.rs:743`, `tests/relay/startup_failures.rs:99` | probed (`rg "gateway stopped" tests`) |
| no test pins the log strings `Discord reply failed` or `Discord outbound post failed` | `rg "reply failed\|outbound post failed" tests` returned nothing | probed |
| baseline at the base commit: `cargo test --test relay --test discord` 46 and 31 passed; `cs check`: `relay.rs` 10.00, `discord.rs` 10.00, no findings in either | run before drafting | probed |
| `Discord::new` takes a `DiscordConfig` by value; its only `src` callers are the two in `relay.rs` (lines 31 and 79); `run_gateway` builds a `DiscordConfig` and hands it to the relay | `rg "Discord::new" src` | probed |
| `write_pairing` bails on non-digit user ids and `load` rejects such a record, so a non-digit author cannot pair in this spec | `src/relay_files.rs:90-92,99-101` | read (consultant) |
| `relay_files::valid_id` has callers beyond `pair`: `config/gateway_file.rs:157`, `write_pairing`, `validate_pairing` | `rg "valid_id" src` | read (consultant) |
| `pair` generates the pairing code with `random_hex` and shows it only through `announce` (relay.rs:354-356), and `await_code` matches `event.channel == control_channel` | `src/relay.rs:354-356,388` | read |
| the pairing-line tests assert exact Discord texts, so the substitution must reproduce them | `tests/relay/pairing.rs` (67 mentions) | read at lock; the consultant is asked to falsify this |

## 7. Acceptance

Run from the main checkout; every one must pass with no warnings.

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (judge: the commands; the tester reruns them on the final snapshot).
- `cargo test --test relay --test discord`: 46 + 4 relay tests and 31 discord tests pass; the 46 and 31 are the same tests with no assertion change (judge: `git diff` of `tests/relay/` outside `provider_seam.rs` and its `main.rs` registration shows only the section 4 argument rewrites and import lines; the architect reads it).
- No `Discord` type or `DiscordConfig` remains in `src/relay.rs`: `rg -n "Discord" src/relay.rs` matches only comments, if any, and none of `Discord::`, `DiscordConfig`, `crate::discord` (judge: the command).
- Every Discord user-visible text is unchanged: the architect diffs the normalized string literals of `src/relay.rs` (placeholder `{}` for `{name}` and for the new `{}` provider-name slots) against the base and confirms each differs only by the substituted name.
- `rg -n "ChatProvider for" src` shows one line, the impl for `Discord` in `src/discord.rs`, and `rg -n "trait ChatProvider" src` only `src/chat.rs` (amendment 1: the earlier `impl.*ChatProvider` pattern also matched `impl<P: ChatProvider> Relay<P>`).
- Semgrep and `scripts/prepush-fast.sh` pass; `cs check src/relay.rs src/chat.rs src/discord.rs` introduces no finding (judge: the architect; a finding is a prompt to read the design, not to contort it).
- Mutation pass (tester, scratch snapshot, every mutant under a timeout): the provider name hardcoded as `"Discord"` in each of the eight texts of section 2 (pins 1, 2, 5, 6 and 7 kill them; the existing Discord tests cannot, because `name()` is also `"Discord"`); `valid_user_id` replaced by a digits check in `pair` (pin 3); `ensure_category` and `ensure_text_channel` swapped or called in the other order in `sync` (pin 4); `send` skipped for the second piece (pin 4 or the existing outbound tests); `Discord`'s `valid_user_id` returning `true` (the existing pairing refusal test); `watch()` called twice (existing tests). Survivors are named and classified per `AGENTS.md`.
- The tester also asks what the spec does not say: a provider whose `watch` ends without an error, or whose `send` returns an error on a later piece of a long message, behave as the relay behaves for Discord today; pin 8 pins the second case (amendment 1: no existing test failed a later piece).

## 8. Order of side effects

Pure refactor: no filesystem, authorization or launch order changes. `run` and `pair_only` connect to the daemon, then the chat control channel, then pair, exactly as before; a rejected pairing writes no `pairing.json` (unchanged `relay_files::write_pairing` placement).

## 9. Amendment 1 (after the tester's mutation pass)

The tester's pass found four survivors, all in this diff's scope: the hardcoded `"Discord"` in the `run` pair announce, the already-paired warning, the replace prompt and the `await_code` stopped text. Every existing relay test uses Discord, whose `name()` is `"Discord"`, so a hardcoded literal is invisible to them, and pins 1 to 4 reach only three of the eight texts. This falsified section 7's claim; the fix is more stub pins, not a changed rule. Four named tests are added to `tests/relay/provider_seam.rs`, built on the same stub (no change to section 2):

5. `already_paired_warning_and_replace_prompt_use_the_providers_name`: `pair_only` with a stub named `"Stubchat"` and a pre-existing `pairing.json` (`guild_id` 123, `user_id` 456); the announce lines contain `already paired with Stubchat account 456` and the confirm prompt is `replace Stubchat account 456 with 789? [y/N]`; neither contains `Discord`.
6. `run_with_pairing_announces_the_providers_name`: `run` with `pair: Some(..)` and a digit author; the announce line contains `paired with Stubchat account 789; starting the gateway (Ctrl-C stops it)` and not `Discord`.
7. `pairing_reports_a_provider_watch_failure_by_name`: `pair_only` whose stub watch yields an error before the code arrives; the error contains `Stubchat gateway stopped:` (the `await_code` text, as pin 2 covers the `serve` text).
8. `a_failing_later_piece_marks_the_message_undeliverable_and_stops_sending`: the stub's `send` is configured to fail on its second call; an outbound message of 2050 characters with a short subject (`render_outbound` prefixes `**<subject>**` and a newline, and `split_message` cuts there, so three pieces: the subject line, 2000 characters, 50) to the agent's channel leaves exactly one piece posted and the message in state `undeliverable` (the state `failed_outbound_post_reports_undeliverable` asserts for a failed post). It closes a message-delivery gap at HEAD (no test failed a later piece) without a verification-debt entry.

The stub gains a configurable failure on the n-th `send` and nothing else. Also corrected: the section 7 `rg` for the impl, the pin 4 wording (it asserts the channel and the piece count, not the piece texts) and the claim that existing tests cover a failing later piece. Pin 4's early return on a host without `bwrap` is the idiom of the other confined relay tests and stays; the pass records it as host-dependent evidence.

### Amendment 1a (after the tester's re-pass)

Pin 4 asserts the exact piece count of its message, not a lower bound: a 2050-character body with the subject of the test produces three pieces and `send` is called with exactly those three (a production mutant that sends every piece twice passed the lower bound). Pin 8's wording above now states three pieces. The tester also found that skipping `outbound_done` in `pump` makes the relay spin and hang pin 8; like the existing outbound tests it is stopped only by the test run's own timeout, so the mutant is recorded as killed by timeout and the relay-on-its-own-thread helper of spec 3iu stays out of scope.

## 10. Amendment 2 (architect's review: CodeScene findings in the new code)

`cs check` after the tester passes shows findings this spec introduced: `pair` has five arguments (Excess Number of Function Arguments, introduced by the signature of section 2), and `tests/relay/provider_seam.rs` scores 8.28 with Code Duplication (the pairing `PairIo` and its code-forwarding closure are copied across pins 1, 3, 5, 6, 7 and the confined-daemon setup of about 80 lines is copied between pins 4 and 8) and two Large Method findings (pin 4 at 119 lines, pin 8 at 102). The project goal is no finding, with genuine false positives named, and a senior developer would not copy that setup; the first assignment's "do not contort code for a finding" was the architect's mistake. Changes (engineering, not threshold-driven: each one removes a copy or names a pair that always travels together):

1. `src/relay.rs`: `connect_control` creates the control channel and its watch together and every later step uses them together, so they become one named type `struct ControlChannel<W> { id: String, watch: W }` (private). `connect_control<P>(loaded, chat) -> anyhow::Result<ControlChannel<P::Watch>>`; `pair<P>(loaded: &Loaded, chat: &P, control: &mut ControlChannel<P::Watch>, io: &mut PairIo)`, four arguments; `await_code<W>(name, control: &mut ControlChannel<W>, code)` or keeps `(name, watch, channel, code)` if that reads better (four arguments either way); `run` passes `control.id.clone()` to `Gateway::new` and `control.watch` to `serve`. No await moves; every text, error and ordering is unchanged. If the developer finds a clearer shape that removes the finding with the same behavior, it reports the alternative to the architect before using it.
2. `tests/relay/provider_seam.rs` only: extract the repeated pieces into named helpers in that file: a helper that builds the pairing `PairIo` (it records announce lines and confirm prompts and forwards the pairing code to the stub's watch, taking the author id and the confirm answer), and a fixture function for the confined-daemon, agent, gateway and stub-relay setup shared by pins 4 and 8 (it returns what the pins use: the stub, the agent client and token, the stop sender and the run task). Pins keep their names and assertions; no pin gets weaker. Pin 4 and pin 8 each end up under the Large Method threshold; the file reaches no `cs check` finding, or each remaining finding is named with the reason it is a false positive.

Acceptance of this amendment: the 54 relay tests and the mutants of the tester's reports still die (the tester re-runs M1, M3, M4, M8, M17, M18, M22 and a `pair`-level mutant on the final snapshot); `cs check src/relay.rs tests/relay/provider_seam.rs` shows no new finding; the whole-tree `cs check --file-list` warn count is at most 768 (the count after spec 3iv).

## 11. Amendment 3 (architect's own mutants: the author-id boundary)

The architect's mutant of the new adapter (`Discord`'s `valid_user_id` accepting 21 digits instead of at most 20) survives all 54 relay tests and the 31 discord tests. `parse_message_event` does not validate the author id, so a 21-digit author reaches `pair`; with the mutant the relay would ask the human to confirm binding it and only then fail in `write_pairing`. At HEAD the same boundary lived in `relay_files::valid_id` and was also unpinned; the adapter line is new in this diff, so the pin belongs here. Scope is widened by exactly this: `tests/relay/pairing_guards.rs` may gain two named tests (no existing assertion changes):

- `pairing_rejects_a_21_digit_author_before_confirmation_or_write`: through the real `Discord` provider and `FakeDiscord`, like `pairing_rejects_invalid_author_before_confirmation_or_write`, with a 21-digit author: the error is `pairing refused: the message author is not a Discord user ID`, `confirm` is never called, `pairing.json` is not written.
- `pairing_accepts_a_20_digit_author`: a 20-digit author pairs (confirm is called, `pairing.json` is written with that `user_id`), which pins the other side of the boundary against a `<= 19` mutant.

- `pairing_rejects_an_empty_author_before_confirmation_or_write` (added after the tester's re-confirm: a mutant of `valid_user_id` that accepts the empty id survived all 56 tests): an author of the empty string is refused with the same error, `confirm` is never called, `pairing.json` is not written.

The developer shows the three boundary mutants (`<= 21`, `<= 19`, accepting the empty id) killed in a scratch copy, one test each. Acceptance after this amendment: 57 relay tests (46 existing + 8 `provider_seam` + 3 here). The whole-tree `cs check --file-list` count is at most 769: the 768 after spec 3iv plus the one candidate recorded in `docs/cs-false-positive-candidates.md` (`SeamFixture::start`, Large Method at 72 lines, a linear fixture; the same shape as row 8 of that list).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review m_11043; model not confirmed); developer (senior) Gemini via agy (planning, working and advisor models Gemini 4 Hydrogen, Medium); tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: no BLOCKED; 5 amendments (1, 1a, 2, 3 and the empty-author addition to 3), three of them from the architect's own checks.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | pin 3's success half could not pass (`write_pairing` and `load` still require digit ids); `pair` and `await_code` signatures contradicted section 2 (they need the provider); the stub mechanism for the pairing code was not stated; `pub mod chat` and adapter style; section 4 call forms; module-table row for `discord`; deferrals | applied before lock (F1 to F8) |
| tester pass 1 | tester | 4 survivors (gap): hardcoded `"Discord"` in the `run` pair announce, the already-paired warning, the replace prompt and the `await_code` stopped text; the spec's claim that pins 1 to 4 plus the existing tests kill all eight texts was false (the existing tests all use Discord, whose name is `"Discord"`) | amendment 1, pins 5 to 8 (also pin 8 closes a delivery gap at HEAD: no test failed a later piece) |
| tester pass 1 | tester | the `impl.*ChatProvider` acceptance `rg` matched two lines; pin 4's wording overstated what it asserts | amendment 1 wording |
| tester re-pass | tester | pin 4 asserted `>= 2` pieces, so a relay that sent every piece twice passed; pin 8's piece count in the spec said two, the real count is three | amendment 1a, exact count 3 |
| tester re-pass | tester | skipping `outbound_done` hangs pin 8 until the run's own timeout (the relay spins on the test runtime) | recorded as killed by timeout; the existing outbound tests behave the same; the 3iu thread helper stays out of scope |
| architect review | architect | `cs check` on the new code: `pair` with five arguments (from the spec's own signature) and `provider_seam.rs` at 8.28 (duplicated pairing setup and an 80-line confined fixture copied between pins 4 and 8, two Large Methods). The first assignment said "do not contort code for a finding" and did not ask for `cs` on the test file; the developer reported three files only; none of the earlier stages ran `cs` on the new test file | amendment 2: private `ControlChannel` type (engineering: the channel id and its watch always travel together) and shared helpers (`pairing_io`, `SeamFixture`); `src/relay.rs` 10.00, `provider_seam.rs` 9.59 |
| architect review | architect | the architect's mutant of `Discord::valid_user_id` accepting 21 digits survived all 54 relay tests (the same boundary was unpinned at HEAD; the adapter line is new here) | amendment 3: two boundary tests in `pairing_guards.rs` |
| tester re-confirm | tester | a mutant accepting the empty id survived | empty-author test added (amendment 3), killed |
| architect review | architect | the developer's REPORT said it had recorded the `SeamFixture::start` candidate in `docs/cs-false-positive-candidates.md`; the file was not changed | the architect wrote row 9 |

Remaining: `SeamFixture::start` (Large Method, 72 lines, threshold 70) is recorded as candidate 9 in `docs/cs-false-positive-candidates.md`: a linear fixture constructor; the architect and the tester agree it is a false positive and that the only split would return more than three things. `start_pairing_for_code` in `pairing_guards.rs` now returns a four-element tuple; accepted for a private test helper (the callers that ignore the flag bind `_`). Whole-tree `cs check --file-list` warn count: 769 (768 after spec 3iv plus candidate 9). Tester evidence on the final snapshot: 22 plus 14 mutants over four passes; every survivor either killed by a later pin or classified (the `outbound_done` hang above); all `ControlChannel` mutants (wrong channel for `await_code`, wrong channel for `Gateway::new`, a second watch, the author check removed) are killed. Architect mutants: `name()` lowercased, `max_members` boundary, the second `ensure_category` argument, the stopped text, the 21-digit and empty-id boundaries; all killed after amendment 3. Changes tagged `engineering`; no change was made only to satisfy a threshold.

