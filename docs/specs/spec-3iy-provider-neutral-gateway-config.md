# Spec 3iy: provider-neutral gateway config and pairing record (Discord stays the only provider)

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-slack-provider`.
Developer: senior (it changes two public file formats and moves a validation rule; the design is settled by the owner, the risk is compatibility).

**Scope (may be edited):** `src/config.rs` and `src/config/gateway_file.rs` (the `provider` key, the `workspace_id` key with the legacy `guild_id`, the `Provider` type), `src/relay_files.rs` (`Loaded`, `Pairing`, `write_pairing`, `validate_pairing`, the id rule), `src/discord.rs` (`valid_id` becomes the one copy of the Discord id rule), `src/relay.rs` and `src/commands/gateway.rs` (field renames only), the tests named in section 6, `docs/configuration.md`, `docs/remote-messaging.md`, `docs/architecture.md` (the config row names `guild_id` at lines 401 and 404, so it changes) and `AGENTS.md` (the `config` row of the module table: it owns the `Provider` type).
**Does not touch:** `src/gateway.rs`, `src/commands/gateway.rs` beyond the one field rename, `src/chat.rs`, `src/discord/watch.rs`, the Discord client behavior, `layout.rs` (`discord.token` stays), `gateway_launch.rs`, `gateway_proc.rs`, `docs/specs/` other than this file, `CHANGELOG.md` (the architect adds the line), `Cargo.toml`.
Public test seams: `a2amx::config::{load_gateway, show_gateway, Provider}`, `a2amx::relay_files::{load, write_pairing, Pairing, Loaded}` and the `a2amx gateway` commands.

## 1. Why

The owner is adding Slack as a second remote messaging provider, one provider at a time (decided 2026-12-04). Spec 3iw made the relay generic over a `ChatProvider`. The config and the files it reads are still Discord-shaped: `gateway.toml` has `guild_id`, `pairing.json` has `guild_id`, and the rule "an id is 1 to 20 digits" is written twice (`relay_files::valid_id` and `discord::valid_id`) and applied to every id. Slack ids are letters and digits (`T0CPCD2NKV1`), so Slack cannot load until these names and the rule are neutral. Doing that inside the Slack spec would mix a Discord regression risk with new code; this spec does it alone, with Discord behavior unchanged.

Owner decisions (2026-12-04): the neutral name is `workspace_id` in `gateway.toml` and `pairing.json`; the old `guild_id` keeps loading; writes use the new name; a `provider` key picks the provider, `discord` by default. Rejected: keep `guild_id` and add a `team_id` per provider, because every use of an id would then branch on the provider.

**This breaks the public interface in one direction.** The config format gains keys and still accepts every old file. `pairing.json` is written with `workspace_id`, so an older a2amx binary cannot read a pairing file written by this one (its `Pairing` has `deny_unknown_fields`). While the major version is 0 that is a minor-version change at the next release; the architect records it in the changelog.

What stays: `discord.token`, the Discord-specific keys (`control_category`, `control_channel` and their name rule, `api_base`, `gateway_url`), `DiscordConfig.guild_id` (Discord's own word for its own API), the words "server" and "Discord" in user-visible texts, `message_id: u64`. Spec 3iz (Slack) changes those that a second provider needs.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `GatewayFile` has `guild_id` and `deny_unknown_fields`; `LoadedGateway` has `guild_id: Option<String>` and `sources` | `src/config/gateway_file.rs:13-45` | read |
| the key table `GATEWAY_KEYS` starts with `guild_id`; `config show` prints each key as `name = value  (source)` | `gateway_file.rs:85-135, 270-296` | read |
| `guild_id` is validated with `relay_files::valid_id` and the error is `file_error(path, "guild_id", "must be 1 to 20 digits")` | `gateway_file.rs:156-163` | read |
| `Loaded` has `token`, `guild_id`, `config`, `pairing`; `load` reads `layout.discord_token()` and bails `not set; add guild_id = "<your Discord server id>"` | `src/relay_files.rs:13-80` | read |
| `Pairing { guild_id, user_id }` with `deny_unknown_fields`; `write_pairing` bails `pairing ids must be digit strings`; `validate_pairing` bails `invalid ids in <path>` and `pairing guild_id differs from config guild_id` | `relay_files.rs:21-107` | read |
| `relay_files::valid_id` and `discord::valid_id` are the same rule (1 to 20 ASCII digits) | `relay_files.rs:109`, `src/discord.rs:438` | read |
| `relay_files::valid_id` has callers only in `relay_files.rs` (`write_pairing:91` and `validate_pairing:100`) and `gateway_file.rs:157` | `rg -n "valid_id" src tests` | probed |
| `relay.rs` reads `loaded.guild_id` once (building the `Pairing`) and `old.guild_id` once (the already-paired warning, which prints the value); `commands/gateway.rs:112` passes `loaded.guild_id` to `DiscordConfig::new` | `src/relay.rs:360,382`, `src/commands/gateway.rs:112` | read |
| tests that write `guild_id = "..."` in `gateway.toml` or `{"guild_id":..}` in `pairing.json` as input are about 70 lines in `tests/relay/*` and `tests/config.rs`; they stay valid because `guild_id` still loads | `rg -n "guild_id" tests` | probed |
| tests that name the Rust field, the printed key, the template or the error text and so must change (consultant read, 2026-12-04): `tests/config.rs` 372, 406, 441, 443-455 (uncomments every template line and loads it), 454, 552, 573, 590, 603, 730 (`docs_template_is_consistent`: `docs/configuration.md` must contain `gateway_template()` byte for byte); `tests/daemon_cli/daemon_lifecycle.rs:412` (exact `a2amx config show` text); `tests/gateway_up.rs` 445, 456, 518, 523 (the template contains `# guild_id =`; the `gateway up` error contains `guild_id`); `tests/relay/config_loading.rs` 22, 43, 61 (uncomments the template line that starts `# guild_id = `; its name `gateway_template_with_guild_id_loads_through_relay` becomes untrue), 69; `tests/relay/pairing.rs` 52, 101, 151, 471, 637, 789 (read `pairing.guild_id`); `tests/relay/provider_seam.rs` three `Pairing { guild_id: .. }` literals | consultant read; the developer rechecks with `rg -n "guild_id" tests --glob '!tests/discord/*' --glob '!tests/common/fake_discord.rs'` | read |
| `tests/discord/*` and `tests/common/fake_discord.rs` use `guild_id` for Discord's own API and do not change | read of the fake | read |
| no test pins `pairing ids must be digit strings` or `invalid ids in` | `rg -n "pairing ids must\|invalid ids in\|differs from config" tests` | probed (no match) |
| a serde `alias` on a struct field with `deny_unknown_fields` accepts the old name and rejects a file that has both names (`duplicate field`) | serde behavior | consultant probe, 2026-12-04 (serde 1.0.229, serde_json 1.0.154, toml 1.2.2): both names load; both together give `duplicate field `workspace_id``; serialize writes `workspace_id`; the developer repeats it (section 4.6) |

## 3. `src/config/gateway_file.rs` and `src/config.rs`

1. `pub enum Provider { Discord }` (derive `Debug, Clone, Copy, PartialEq, Eq`), with `fn parse(&str) -> Option<Provider>` (exact lowercase match: `Discord` is rejected) and `fn valid_id(self, &str) -> bool` (Discord arm calls `crate::discord::valid_id`). Re-export it as `a2amx::config::Provider`. `Provider::valid_id` and `ChatProvider::valid_user_id` apply the same rule on purpose: the config is validated before any client exists, so it cannot ask an instance. No `name()` method: 3iz adds it when something calls it. `Provider` lives in `config` because it is the parsed value of a config key; 3iz adds the Slack arm.
2. `GatewayFile` gains `provider: Option<String>`, `workspace_id: Option<String>`; `guild_id` stays as the legacy key.
3. `LoadedGateway` gains `provider: Provider` and its `guild_id` field is renamed `workspace_id`.
4. Resolution: `provider` absent means `Discord` (source `default`), present means the parsed value (source `file`); an unknown value is `file_error(path, "provider", "must be one of: discord")`. `workspace_id` and `guild_id` both present is `file_error(path, "workspace_id", "guild_id is the old name of this key; set only one")`, even when the two values are equal (no same-value exception). Otherwise the id is whichever is present, validated with `provider.valid_id`; the validation error names the key as the file wrote it (`workspace_id` or `guild_id`) with the unchanged text `must be 1 to 20 digits`. The source of `workspace_id` is `file` when either key is present.
5. `GATEWAY_KEYS` becomes `provider` first (description `Chat provider the gateway talks to; only "discord" is supported.`, example `"discord"`: the template test uncomments every example and loads it, so the example must be valid), then `workspace_id` (description `ID of the chat workspace: the Discord server ID (required to run the gateway).`, example unchanged), then the rest unchanged. The block `docs/configuration.md` copies from `gateway_template()` changes the same way, byte for byte. `config show` prints `provider = "discord"  (default)` and `workspace_id = (unset)  (default)` or `workspace_id = "123"  (file)`. The written template contains `provider` and `workspace_id`, not `guild_id`. User-visible changes: the `config show` text, the written template and the `not set; add workspace_id = ...` error.
6. `sources` uses the names `provider` and `workspace_id`.

Order of effects: parse the TOML, parse the provider, then resolve the id in one place: both keys present is the both-keys error (so an unknown provider is reported before it), otherwise the id is validated with that provider's rule. `load_gateway` and `relay_files::load` write nothing, so a rejected file leaves nothing behind; `gateway up` writes the template (`ensure_gateway_file`, unchanged, out of scope) before it loads, so an old install keeps its file and a new one gets the new template.

## 4. `src/relay_files.rs`

1. `Loaded` gains `provider: Provider` (copied from the loaded config); `guild_id` is renamed `workspace_id`.
2. `Pairing` is `{ #[serde(alias = "guild_id")] workspace_id: String, user_id: String }`; `deny_unknown_fields` stays. A pairing file with the old key loads; the next `write_pairing` writes `workspace_id`. A file with both keys is refused through the existing `invalid pairing file <path>` error (not pinned).
3. `write_pairing` gains a `provider: Provider` argument and checks both ids with `provider.valid_id`; `validate_pairing` does the same for both ids (two call sites, both change), with the same texts as today except `pairing workspace_id differs from config workspace_id`. The callers are `relay::pair` (passes `loaded.provider`) and the tests that call `write_pairing` directly.
4. `load` bails `not set; add workspace_id = "<your Discord server id>"` (the key name is the only change).
5. Delete `relay_files::valid_id`; keep `valid_name` and the rest.
6. Throwaway probe before relying on the alias: a `Pairing` with `deny_unknown_fields` and the alias loads `{"guild_id":"1","user_id":"2"}` and `{"workspace_id":"1","user_id":"2"}` and rejects a file with both. If it does not behave so, stop and report BLOCKED.

## 5. `src/discord.rs`, `src/relay.rs`, `src/commands/gateway.rs`

`discord::valid_id` becomes `pub(crate)` and stays the one copy. `relay.rs:360,382` and `commands/gateway.rs:112` rename the field they read; the already-paired warning text and everything the relay prints stay byte-identical. `DiscordConfig.guild_id` keeps its name.

## 6. Tests

Tests are named for what they pin. Existing tests that write `guild_id` as input stay as they are and become the legacy-key coverage. Change only the ones listed in section 2: the field and key names, the added `provider` line or row in the exact show text and sources table, the template and error assertions, and the `Pairing` literals. `gateway_template_with_guild_id_loads_through_relay` is renamed to say `workspace_id`.

New pins (each fails on the old code first, or is named a contract test):
1. `provider_defaults_to_discord`: `load_gateway` gives `Provider::Discord`, `show_gateway` contains `provider = "discord"  (default)` (it must assert `(default)`).
2. `explicit_provider_discord_is_accepted`: `provider = "discord"` loads; source `file`.
3. `unknown_provider_is_rejected_naming_the_key`: `provider = "slack"` and `provider = "Discord"` fail with an error containing `provider` and `must be one of: discord`. Pins 3, 4, 6 and 7 assert the full new phrase, not only the key name (HEAD's `unknown field` error already contains the key name).
4. `workspace_id_loads_and_shows_as_workspace_id`.
5. `legacy_guild_id_loads_as_workspace_id`: value and source `file`.
6. `workspace_id_and_guild_id_together_are_rejected`: error names `workspace_id` and says `old name`.
7. `invalid_workspace_id_is_rejected_naming_the_key_as_written`: `workspace_id` with `abc`, empty and 21 digits; the existing `guild_id` variants keep passing.
8. `legacy_pairing_with_guild_id_loads`: `relay_files::load` returns `pairing.workspace_id == "123"` from `{"guild_id":"123","user_id":"456"}`.
9. `write_pairing_writes_workspace_id`: the file text equals `{"workspace_id":"123","user_id":"456"}` exactly, and a second `load` reads it back.
10. `write_pairing_rejects_ids_the_provider_rejects`: a non-digit user id is refused with `pairing ids must be digit strings`.
11. `pairing_workspace_id_must_match_config`: a pairing with another id is refused with `pairing workspace_id differs from config workspace_id`. The existing `load_rejects_pairing_for_another_guild` (`tests/relay/config_loading.rs:159`) asserts only `pairing`; keep it and add this one.

Pins 8 and 10 are contract tests (they pass on HEAD apart from the field name and the new argument); pins 1, 5 and 9 fail to compile on HEAD, 2, 3, 4, 6, 7 and 11 fail at run time.

Mutation check (developer, scratch copy only): drop the alias; accept both keys together; skip the provider parse; report the `provider` source as `file` when the key is absent; set the `workspace_id` source from only one key; apply the id rule to only one of the two ids in `write_pairing`, and separately in `validate_pairing`; drop the pairing-versus-config mismatch check; write `guild_id` again; ignore the key name in the error. Name the killing test for each. Pre-classified EQUIVALENT while `Provider` has one arm: any mutant that makes `write_pairing` or `validate_pairing` ignore the `provider` argument and call `discord::valid_id` directly; 3iz must pin it.

## 7. Docs

`docs/configuration.md` and `docs/remote-messaging.md`: the key `workspace_id` (with `guild_id` as the old name that still works), the `provider` key, and the pairing file's new field. `docs/configuration.md` also copies the template block byte for byte (test `docs_template_is_consistent`). `docs/architecture.md`: the config row (lines about 401 and 404) and the `relay_files` row, with the key rename, and the `config` row of the `AGENTS.md` module table in the same commit. No other doc edit.

## 8. Out of scope

Slack itself (spec 3iz); renaming `discord.token`, `DiscordConfig.guild_id` or the Discord-specific config keys; the `gateway token` command; `gateway_launch`; the word "server" in user texts; `message_id`; a `match` on the provider in `commands/gateway.rs` (a single-arm match is added by 3iz, with the second arm).

## 9. Acceptance

On the final tree:
1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass. Judge: the architect, fresh.
2. `cargo test --test config --test relay` pass; the new pins fail on HEAD (tester's check on a scratch copy of HEAD with the pins added) and pass after.
3. `rg -n "fn valid_id\(" src` shows exactly two matches: `fn valid_id(id` in `src/discord.rs` and the `Provider` method under `src/config`; `rg -n "fn valid_id" src/relay_files.rs` shows nothing.
4. `rg -n "guild_id" src --glob '!src/discord*'` shows only: the `GatewayFile.guild_id` field and its read, the `guild_id` key name in the validation error, the both-keys error text and the `alias` in `Pairing`; the developer lists each remaining match.
5. `git diff --stat` shows only scoped files. `cs check` on every changed or new file: zero new findings or a named false positive, plus the whole-tree count (`git ls-files '*.rs'` into `cs check --file-list`, count of lines starting `warn`; 769 at 3ix).
6. Compatibility: with a scratch home whose `gateway.toml` and `pairing.json` use the old key `guild_id` (and a `discord.token`), `relay_files::load` returns the same values as before and `a2amx config show` prints `workspace_id` with source `file`; the existing `tests/gateway_up.rs` pre-check cases pass. `a2amx gateway status` never loads these files and is not part of this check. Judge: the tester.
7. Mutation check of section 6, each mutant with its killing test (tester reruns the list and adds its own).

Known flaky tests: none known; a flaky relay test is rerun once and recorded.

## 10. Amendment 1 (architect review of the first diff)

The first diff checks both-keys before the provider parse and then reaches an `unreachable!` arm in `resolve_workspace_id`, whose contract relies on the caller's earlier check. Replace that with the both-keys error inside the match arm of `resolve_workspace_id` (one place decides what the two keys mean) and delete the early check in `load_gateway`; the only visible effect is the order in section 3, which this amendment states (an invalid provider is reported before the both-keys error). Section 3.4's text and every pin stay the same. Scope: `src/config/gateway_file.rs` only, plus one assertion in `tests/config.rs` that a file with both keys and `provider = "slack"` reports the provider error (so the order is pinned).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed); developer (senior) Gemini via agy (planning, working and advisor Gemini 4 Hydrogen, Medium); tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0; one amendment (section 10), from the architect's own review.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the test-change list missed about a dozen lines in four files (the exact `config show` text in `tests/daemon_cli/daemon_lifecycle.rs`, the template and `gateway up` error assertions in `tests/gateway_up.rs`, the template uncomment in `tests/relay/config_loading.rs`, six `pairing.guild_id` reads in `tests/relay/pairing.rs`) and the docs block pinned byte for byte by `docs_template_is_consistent` | applied before lock |
| draft review | consultant | the `provider` template entry had no description or example (the template test loads every example); acceptance 3's `rg` matched two lines; acceptance 6 checked nothing (`gateway status` never loads these files); `Provider::name` was unused; the `AGENTS.md` and `docs/architecture.md` rows were not in scope; two pins could pass on HEAD for the key name alone; the mutation list missed six mutants and one equivalent one | applied before lock |
| architect review | architect | `resolve_workspace_id` ended in `unreachable!` whose contract depended on an earlier check in the caller | amendment 1 (the both-keys error inside the match arm; the provider is parsed first); pinned by a both-keys-plus-bad-provider case |
| tester pass | tester | a mutant of `Provider::parse` using `trim()` survived (gap): `provider = " discord "` would load | whitespace and empty provider cases added to the unknown-provider pin; killed |
| tester pass | tester | the 20/21-digit boundary was not pinned for pairing files | a named boundary test; the `<= 21` mutant of `discord::valid_id` is killed by it |
| tester pass | tester | the spec's section 9 item 4 enumeration omits the parameter declaration and match pattern lines of `resolve_workspace_id` | wording only, no change |

Remaining: the mutant that makes `write_pairing` or `validate_pairing` ignore the `provider` argument is equivalent while `Provider` has one arm; spec 3iz must pin it. `config.rs` and `tests/config.rs` carry the findings they had at HEAD plus none new; whole-tree `cs check` count 769 (unchanged). Public interface: breaking in one direction (a newly written `pairing.json`), recorded in the changelog. All changes are tagged `engineering`.

Pre-push advisory after the commit: `src/config/gateway_file.rs: degraded Large Method: load_gateway decreases from 120 to 111 lines of code, threshold = 70`. The method was already a Large Method at the last release (120 lines); this spec shortened it by 9 and `cs delta` lists it because the function changed. It is a real finding, not a false positive, and stays open for the triage spec. `SeamFixture::start` grew from 72 to 73 lines (a `Pairing` literal gained its field line); candidate 9's row is updated.

