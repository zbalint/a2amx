# Spec 3j12: the gateway settings loader names its steps (file read, millisecond durations, bot entries)

## 0. Status

DRAFT (pre-lock consultant review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j12-2026-12-06`. Developer plan file: `target/scratch/3j12/plan.md`.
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
2. `fn parse_millis(path: &Path, key: &'static str, raw: Option<String>) -> anyhow::Result<Option<Duration>>`: `parse_limited_duration(.., DurationRule::Millis)` over an optional value. Four callers (`sync`, `idle`, `member_check`, `reconnect`).
3. `fn check_control_names(path: &Path, file: &GatewayFile) -> anyhow::Result<()>`: the two-name loop, `control_category` first.
4. `fn parse_allowed_bot(path: &Path, entry: FileAllowedBot, accepted: &[AllowedBot]) -> anyhow::Result<AllowedBot>`: one entry's four checks in today's order (name syntax, duplicate name, user id syntax, duplicate user id). `parse_allowed_bots` keeps the provider check, the count check and the loop.
5. `fn away_tag_bot(path: &Path, allowed_bots: &[AllowedBot], accepted: &[String], name: String) -> anyhow::Result<String>`: duplicate then unknown (the known list is `none` when `allowed_bots` is empty). `parse_away_tag_bots` keeps the loop.
6. `fn resolve_settings(path: &Path, provider: Provider, file: GatewayFile) -> anyhow::Result<(GatewaySettings, Vec<(&'static str, Source)>)>`: everything after the workspace id (control names through `away_tag_bots`), returning the settings and the ten source labels from `control_category` to `allowed_bots` in today's order. `load_gateway` reads the file, resolves provider and workspace id, calls this and puts `provider` and `workspace_id` in front of the labels. The check order of section 2 is preserved. `api_base` and `gateway_url` may become `unwrap_or_else` (the override is always `None`; same value).
7. `bail!("{}", file_error(..))` may become `return Err(file_error(..))` where a function is being rewritten anyway; not elsewhere.

Nothing is added for its own sake: no parameter object, no trait. If after items 1 to 6 `cs check` still flags `resolve_settings` Large Method, the developer reports the number and stops; the architect decides the last split.

## 4. Pins (written first, shown passing on the unchanged tree)

All in `tests/gateway_file_errors.rs`; each compares the full `to_string()` (`PATH: key K: MESSAGE`, with `PATH` from `layout.gateway_config()`), not `contains`. Provider slack unless the case says otherwise. Files are written with mode 0600.

1. One test per refused branch, exact text: `allowed_bots` on discord; seventeen entries; bad name; duplicate name; bad user id; duplicate user id; `away_tag = true` on discord; `away_tag_bots` duplicate; unknown name with a known list (`majel, other`); unknown name with none; each of the two control names; `max_members = 0`.
2. `sync`, `idle`, `member_check` and `reconnect` each refuse `"0ms"` and each accept `"1ms"` and `"1500ms"` with the exact key in the text (so a swapped key or a whole-second rule fails).
3. Not-UTF-8 file text; `cannot inspect` when `config` is a file (remove the directory and write a file in its place); a TOML parse error comes before every later error.
4. Check order, one test over adjacent pairs, each file holding both errors and the earlier key winning: provider before workspace id; workspace id before control category; category before channel; channel before `max_members`; `max_members` before `sync`; `sync` before `idle`; `idle` before `member_check`; `member_check` before `reconnect`; `reconnect` before `allowed_bots`; `allowed_bots` (discord) before `away_tag`; `away_tag` (discord) before `away_tag_bots`. Inside one `allowed_bots` entry: name syntax before duplicate name before user id syntax before duplicate user id (four cases); count before entries (seventeen entries with a bad first one); provider before count.
5. A fully set slack file (every key, two bots, `away_tag = true`, both away bots) loads with `sources` equal to the exact twelve-label vector, all `Source::File`, and `settings` equal to the written values; `api_base` and `gateway_url` are loaded but have no label.
6. A file whose only content is `allowed_bots` (slack) keeps entries in file order and the `Source::Default` labels elsewhere.

The architect checks each pin's expected literal by hand from the unchanged code before locking.

## 5. Mutation plan (tester)

Every message text altered; every branch of `parse_allowed_bot` and `away_tag_bot` dropped; each adjacent check pair of pin 4 swapped; the four durations' keys permuted and the rule changed to whole seconds; `check_control_names` order swapped; the count limit 16 to 17 and 15; the known-list `none` text; provider and workspace labels dropped from `sources` or reordered; `away_tag` source `Default` for a written `false`; the UTF-8 and inspect errors replaced. What the spec does not say: a duplicate user id across different names in one entry list, entry count equal to 16, and `away_tag_bots` empty with `allowed_bots` absent: pinned in 1 and 6 or reported as a gap. A differential over generated gateway files (single-key and pair mutations of a valid file, both providers) between the old module (scratch copy under `target/scratch/3j12-old/`) and the new one must show no difference in `Result` text or loaded value; the developer and the tester each run one.

## 6. Order of work and acceptance

1. Pins first, run on the unchanged tree and shown passing (with the literal check by hand); then the refactor.
2. `cargo test --test gateway_file_errors --test config`, then the whole `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/config/gateway_file.rs tests/gateway_file_errors.rs`: no warn on the test file, and `gateway_file.rs` strictly fewer warns than the base (four); report the remaining ones.
4. `git status --short` shows only the two assigned files; scratch under `target/scratch/3j12*` deleted.

## 7. Out of scope

`src/config.rs` (`load_daemon`, Low Cohesion), `client_file.rs`, the gateway key table, error wording, moving `Provider` or `AllowedBot` out of the file.
