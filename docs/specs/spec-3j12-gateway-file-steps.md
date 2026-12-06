# Spec 3j12: the gateway settings loader names its steps (file read, millisecond durations, bot entries)

## 0. Status

ACCEPTED (implementation committed with this record). Locked after consultant review (section 8). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j12-2026-12-06`. Developer plan file: `target/scratch/3j12/plan.md`.
Developer: senior (the module validates the `allowed_bots` allowlist, which decides which Slack bots may message sessions, so a weakened check is a trust-boundary change).

**Scope (may be edited):** `src/config/gateway_file.rs`; new `tests/gateway_file_errors.rs` (pure, no daemon).
**Does not touch:** `src/config.rs` (its `load_daemon` and the file's Low Cohesion are the next spec), `src/config/client_file.rs`, `tests/config.rs` (no existing test is edited), every other source and test file, `CHANGELOG.md` (no user-visible change), `docs/` (no responsibility moves), `Cargo.toml`, `.semgrep/`, `scripts/`.
Public test seam: `config::load_gateway`, `config::show_gateway` and `config::gateway_template` over a temp `Layout`, as `tests/config.rs` uses them.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/config/gateway_file.rs` has four: Bumpy Road in `parse_away_tag_bots` (`:275`), Complex Method (cc 9) and Large Method (83 lines) in `parse_allowed_bots` (`:319`), Large Method (122 lines) in `load_gateway` (`:447`).

- `parse_allowed_bots` checks the provider and the entry count, then validates each entry (name syntax, duplicate name, user id syntax, duplicate user id) inside one loop; `parse_away_tag_bots` validates each name (duplicate, unknown) inside one loop with a nested conditional.
- `load_gateway` reads and parses the file, resolves the provider and workspace, checks two names, parses four millisecond durations with the same four-line chain, resolves twelve settings and assembles the twelve source labels.

A senior developer would give a bot entry its own check, the four durations one parse step, and the loader its three stages. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `load_gateway` checks in this order: not-UTF-8 / cannot-inspect, TOML parse (`deny_unknown_fields`), provider, workspace id (including the `guild_id` conflict), `control_category` then `control_channel` names, `max_members`, `sync`, `idle`, `member_check`, `reconnect`, `allowed_bots`, `away_tag`, `away_tag_bots`. The first failure wins. | `src/config/gateway_file.rs:447-` | read |
| The four durations use `DurationRule::Millis` with no override; `api_base` and `gateway_url` use `resolve(default, file, None)` and their source is dropped. | same | read |
| `read_secure` (owner-only mode check) is the only reader, so the stricter reader of `src/config.rs` (`read_config`) is not reused. | `src/relay_files.rs:208` | read |
| `bail!("{}", file_error(..))` yields the same `to_string()` as returning the `file_error` itself; no caller inspects the error chain. | callers: `src/commands/gateway.rs`, `src/gateway_launch.rs`, `tests/*` | read; the pins compare `to_string()` |
| Existing tests assert key names only (`contains`) for most gateway errors; no test asserts a full message for the `allowed_bots`, `away_tag`, `away_tag_bots` or control-name branches, the not-UTF-8 text, or any check order. | `tests/config.rs:480-520,1190-1245,1287-1339` | probed (grep) |
| `Provider`, `AllowedBot`, `GatewaySettings`, `LoadedGateway`, the key table, the template and `show_gateway` are public interface or table data and stay as they are. | `src/config.rs:21-24` | read |

## 3. Target shape

All in `src/config/gateway_file.rs`; names are the contract, bodies may differ in detail.

1. `fn read_gateway_file(path: &Path) -> anyhow::Result<GatewayFile>`: the existence check, `read_secure`, the UTF-8 check and the TOML parse; absent file gives `GatewayFile::default()`. Error texts unchanged (`cannot inspect PATH`, `PATH: gateway.toml is not UTF-8`, `PATH: <toml error>`).
2. `fn parse_millis(path: &Path, key: &'static str, raw: Option<&str>) -> anyhow::Result<Option<Duration>>`: `parse_limited_duration(.., DurationRule::Millis)` over an optional value (`file.sync.as_deref()`, like `parse_provider`). Four callers (`sync`, `idle`, `member_check`, `reconnect`).
3. `fn check_control_names(path: &Path, file: &GatewayFile) -> anyhow::Result<()>`: the two-name loop, `control_category` first.
4. `fn parse_allowed_bot(path: &Path, entry: FileAllowedBot, accepted: &[AllowedBot]) -> anyhow::Result<AllowedBot>`: one entry's four checks in today's order (name syntax, duplicate name, user id syntax, duplicate user id). `parse_allowed_bots` keeps the provider check, the count check and the loop.
5. `fn parse_away_tag_bot(path: &Path, allowed_bots: &[AllowedBot], accepted: &[String], name: String) -> anyhow::Result<String>`: duplicate then unknown (the known list is `none` when `allowed_bots` is empty). `parse_away_tag_bots` keeps the loop. Today's order is observable only as written: every accepted name is a known name, so a duplicate is always known.
6. `fn resolve_settings(path: &Path, provider: Provider, file: GatewayFile) -> anyhow::Result<(GatewaySettings, Vec<(&'static str, Source)>)>`: everything after the workspace id (control names through `away_tag_bots`), returning the settings and the ten source labels from `control_category` to `allowed_bots` in today's order. `load_gateway` reads the file (`let mut file`), resolves provider and workspace id (taking `workspace_id` and `guild_id` out of the file with `Option::take`, so the rest of the file can move into `resolve_settings`), calls this and builds `let mut sources = vec![provider, workspace_id]; sources.extend(rest)`. The check order of section 2 is preserved. `api_base` and `gateway_url` may become `unwrap_or_else` (the override is always `None`; same value).
7. Every `bail!("{}", file_error(..))` site in the module becomes `return Err(file_error(..))` in the same pass (one error style per module; the text is identical, section 2).

Nothing is added for its own sake: no parameter object, no trait. If after items 1 to 7 `cs check` still flags `resolve_settings` Large Method, the developer reports the number and stops. Decision now: if the only long parts are the `GatewaySettings` literal and the label list (data, no branches), the architect records it as accepted debt with that reason rather than splitting the data.

## 4. Pins (written first, shown passing on the unchanged tree)

All in `tests/gateway_file_errors.rs`; each compares the full `to_string()` (`PATH: key K: MESSAGE`, with `PATH` from `layout.gateway_config()`), not `contains`; the texts of pin 3 have their own shapes, stated there. Provider slack unless the case says otherwise. Files are written with mode 0600.

1. One test per refused branch, exact text: `allowed_bots` on discord; seventeen entries; bad name; duplicate name; bad user id; duplicate user id; `away_tag = true` on discord; `away_tag_bots` duplicate; unknown name with a known list (`majel, other`); unknown name with none; each of the two control names; `max_members = 0`.
2. `sync`, `idle`, `member_check` and `reconnect` each refuse `"0ms"` with `PATH: key K: duration must be between 1ms and 3650d`, and one file sets them to four different values (`1ms`, `1500ms`, `2s`, `3m`) and asserts each loaded field (so a swapped key or value, or a whole-second rule, fails).
3. Not-UTF-8: `PATH: gateway.toml is not UTF-8`. `cannot inspect PATH` when `config` is a file (remove the directory and write a file in its place; the text is the context line only). A TOML parse error (an unknown key beside a later bad value) starts with `PATH: ` and contains `unknown field`; the toml crate's own wording is not pinned. A wrong-mode file and a symlinked file still name the path (as `tests/config.rs:650` does for the mode; add the symlink case).
4. Check order, one test over adjacent pairs, each file holding both errors and the earlier key winning: provider before workspace id; workspace id before control category; category before channel; channel before `max_members`; `max_members` before `sync`; `sync` before `idle`; `idle` before `member_check`; `member_check` before `reconnect`; `reconnect` before `allowed_bots`; `allowed_bots` (discord) before `away_tag`; `away_tag` (discord) before `away_tag_bots`. Inside the entries, only the reachable pairs (a bad name can never equal an accepted name, nor a bad id an accepted id): name syntax before user id syntax (bad name and bad id in one entry); duplicate name before user id syntax (same name, bad id); duplicate name before duplicate user id (same name, same id); count before entries (seventeen entries with a bad first one); provider before count.
5. A fully set slack file (every key, two bots, `away_tag = true`, both away bots) loads with `sources` equal to the exact twelve-label vector, all `Source::File` (so a written `away_tag = false` is covered too), and `settings` compared field by field (`GatewaySettings` has no `PartialEq` and none is added); `api_base` and `gateway_url` are loaded but have no label.
6. A file whose only content is `allowed_bots` (slack) keeps entries in file order and the `Source::Default` labels elsewhere.

The architect checks each pin's expected literal by hand from the unchanged code before locking.

## 5. Mutation plan (tester)

Every message text altered; every branch of `parse_allowed_bot` and `away_tag_bot` dropped; each adjacent check pair of pin 4 swapped; the four durations' keys permuted and the rule changed to whole seconds; `check_control_names` order swapped; the count limit 16 to 17 and 15; the known-list `none` text; provider and workspace labels dropped from `sources` or reordered;  the UTF-8 and inspect errors replaced. Equivalent by construction, record as such: swapping name syntax with duplicate name, user id syntax with duplicate user id, and duplicate with unknown in `parse_away_tag_bot`; the provider/workspace-id swap is close to unconstructible (the workspace check needs the provider). What the spec does not say: a duplicate user id across different names in one entry list, entry count equal to 16, and `away_tag_bots` empty with `allowed_bots` absent: pinned in 1 and 6 or reported as a gap. A differential over generated gateway files (single-key and pair mutations of a valid file, both providers) between the old module (scratch copy under `target/scratch/3j12-old/`) and the new one must show no difference in `Result` text or loaded value; the developer and the tester each run one.

## 6. Order of work and acceptance

1. Pins first, run on the unchanged tree and shown passing (with the literal check by hand); then the refactor.
2. `cargo test --test gateway_file_errors --test config`, then the whole `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/config/gateway_file.rs tests/gateway_file_errors.rs`: no warn on the test file, and `gateway_file.rs` strictly fewer warns than the base (four); report the remaining ones.
4. `git status --short` shows only the two assigned files; scratch under `target/scratch/3j12*` deleted.

## 7. Out of scope

`src/config.rs` (`load_daemon`, Low Cohesion), `client_file.rs`, the gateway key table, error wording, moving `Provider` or `AllowedBot` out of the file.

## 8. Review record (pre-lock)

Consultant findings, all accepted: (F1) two of the in-entry order pairs and the away-bot duplicate/unknown order are equivalent mutants (an invalid value can never equal an accepted one), the pin keeps only reachable pairs; (F2) the settings types have no `PartialEq`, so pin 5 compares field by field; (F3) the accept cases assert each loaded value with a different value per key; (F4) the toml crate's message is not pinned, and pin 3's texts have their own shapes; (F5) the provider/workspace swap is nearly unconstructible; (F6) read_secure's refusals still name the path (`tests/config.rs:650`), symlink case added; (F7) item 6 as drafted did not compile (partial move), `Option::take` for the two workspace keys; (F8) `parse_away_tag_bot`, `Option<&str>`; (F9) sources are built with `vec![..]` then `extend`, and data-only length is accepted debt; (F10) one error style: every `bail!("{}", file_error(..))` becomes `return Err(..)`. The architect also dropped the section 5 mutant "away_tag source Default for a written false" (already killed by `tests/config.rs:423-433`).

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (senior, agy) Gemini 4 Hydrogen (Medium); tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Ten findings: equivalent order pins promised, item 6 did not compile (partial move), no `PartialEq` for pin 5, toml wording pinned, accept cases without values, naming and error style | all absorbed before the lock (section 8) | engineering |
| Tester pass | tester | Gap: the provider error text was pinned by `contains` only (mutant appending `!` survived); not on the allowlist path | architect added `refused_provider_exact_message`, shown killing the mutant | engineering |
| Architect review | architect | Pin tests are few large multi-branch tests (`refused_allowed_bots_branches_exact_messages` 74 lines), against "add a named test per behavior" | accepted: each asserts one error family, cs 10.00; noted, not split | engineering |

Result: 67 mutants (62 killed, 4 equivalent, 1 gap closed by the provider pin); equivalents: name syntax vs duplicate name, user id syntax vs duplicate user id, away bot duplicate vs unknown, `Option::take` vs clone. Differentials (developer 180 cases, tester 329) found no difference. `src/config/gateway_file.rs` and `tests/gateway_file_errors.rs` cs 10.00, no warn. No verification-debt row.
