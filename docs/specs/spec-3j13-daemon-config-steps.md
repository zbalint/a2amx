# Spec 3j13: the daemon settings loader parses optional values once and resolves its limits in their own step

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendment 1 and review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j13-2026-12-06`. Developer plan file: `target/scratch/3j13/plan.md`.
Developer: junior (behaviour-preserving moves; the design and every pin are fixed below; the module is settings parsing, not a trust boundary: the limits are rate and size caps the operator sets).

**Scope (may be edited):** `src/config.rs` (`load_daemon`, `KeySources`, `parse_counter`, `parse_limited_duration`); `src/config/gateway_file.rs` (the `parse_millis` function, its four callers and the `max_members` line only); `src/config/client_file.rs` (the one `viewer_after` parse call); new `tests/daemon_config_errors.rs` (pure, no daemon).
**Does not touch:** the other parts of `src/config.rs` (templates, `show_daemon`, the key table, `read_config`, `parse_duration` and `format_duration`: the file's Low Cohesion is its own spec), `tests/config.rs` (no existing test is edited), every other file, `CHANGELOG.md`, `docs/`, `Cargo.toml`, `.semgrep/`, `scripts/`.
Public test seam: `config::load_daemon` over a temp `Layout`, as `tests/config.rs` uses it.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/config.rs` has two: Large Method (169 lines) in `load_daemon` (`:438`) and Low Cohesion (a later spec). `load_daemon` repeats one four-line chain ten times (an optional counter, or an optional duration converted to whole seconds), then resolves thirteen settings into thirteen local variables that a `KeySources` struct and its `as_array` copy again.

A senior developer would give the "optional value, validated, with its key in the error" step one name shared by the three settings loaders (daemon, gateway, client all repeat it), and the limits their own function. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `load_daemon` checks in this order: read and TOML parse, `listen`, file `host_name`, file `owner_away`, override `host_name`, the ten file limits (`max_pending_per_recipient`, `rate_per_minute`, `human_inbound_per_minute`, `human_outbound_per_minute`, `bot_inbound_per_minute`, `bot_inbound_per_hour`, `max_stored_messages`, `retention`, `lease`, `code_ttl`), and last the override `owner_away` (it is validated inside the argument of the `owner_away` resolve, after every file error). The first failure wins. | `src/config.rs:438-540` | read |
| `parse_counter` has eight callers (seven here, `max_members` in `gateway_file.rs:484`), all shaped `option.map(\|v\| parse_counter(path, key, v)).transpose()`. `parse_limited_duration` has six direct call sites of the same shape (`owner_away`, three limits here, the one inside `parse_millis` at `gateway_file.rs:454`, `viewer_after` at `client_file.rs:95`); its callers after the change are nine (`parse_millis`'s four callers call it directly). | `src/config.rs`, `src/config/gateway_file.rs:449-489`, `src/config/client_file.rs:92-100` | read, probed (grep) |
| `owner_away` is parsed with `WholeSecondsOrZero`, the three duration limits with `WholeSeconds`, and all four are stored as whole seconds (`as_secs`). | same | read |
| `Limits.away_secs` is the resolved `owner_away` value. `KeySources::as_array` is in `KEYS` order (listen, host_name, owner_away, the ten limits), and `sources` zips it with `KEYS`. | `src/config.rs:402-436,572-585` | read |
| No existing test asserts a full message for the daemon branches, the `bot_inbound_per_minute` / `bot_inbound_per_hour` zero cases, any check order, or the sources vector of the all-override case; `tests/config.rs:181-255` uses `contains`. | `tests/config.rs` | probed (grep and read) |

## 3. Target shape

1. `parse_counter<T>(path, key, value: Option<T>) -> anyhow::Result<Option<T>>` (extend the existing signature, same `T` bounds): `None` stays `None`; `0` is the same error. Callers: seven in `config.rs`, one in `gateway_file.rs`.
2. `parse_limited_duration(path, key, text: Option<&str>, rule) -> anyhow::Result<Option<Duration>>` (extend the existing signature): `None` stays `None`. Callers: `owner_away` and the three limits, the four millisecond settings in `gateway_file.rs` (the private `parse_millis` is deleted: it becomes a pass-through), and `viewer_after` in `client_file.rs`. Seconds callers convert with `.map(|duration| duration.as_secs())`.
3. `fn read_daemon_file(path: &Path) -> anyhow::Result<FileConfig>`: `read_config` then `parse_file`; absent file gives `FileConfig::default()`. Error texts unchanged.
4. `fn resolve_limits(path: &Path, file: FileLimits) -> anyhow::Result<(Limits, [Source; 10])>`: parses the ten file limits in the order of section 2, resolves each against `Limits::default()` (no override exists for any of them), and returns the limits (with the default `away_secs`) and their ten sources in `KEYS` order. Each limit is parsed and resolved in one statement (`resolve` cannot fail, so the error order is the order of the statements). `load_daemon` then assembles `Limits { away_secs, ..limits }` from the resolved `owner_away` (no mutable overwrite), and `resolve_limits` carries a one-line comment saying why `away_secs` stays at the default there. This keeps the override `owner_away` error after every file error, which is today's order; a reorder would change which of two simultaneous errors is shown and is not made here.
5. `KeySources` and `as_array` are deleted. `load_daemon` builds the thirteen labels as `KEYS.iter().zip([listen_source, host_source, away_source].into_iter().chain(limit_sources))` in `KEYS` order, pinned by the sources pin of section 4.
6. `load_daemon` keeps: the path, `read_daemon_file`, the destructure, `listen`, `host_name` (file then override), `owner_away` (file, then override validated last), the `resolve_limits` call and the assembly. The check order of section 2 is preserved exactly.

No parameter object and no trait is added. If after items 1 to 6 `cs check` still flags `load_daemon` or `resolve_limits` Large Method, the developer reports the number and stops; if the only long parts are the `Limits` literal and the resolve list (data, no branches) the architect records them as accepted debt with that reason.

## 4. Pins (written first, shown passing on the unchanged tree)

All in `tests/daemon_config_errors.rs`; each compares the full `to_string()` (`PATH: key K: MESSAGE` with `PATH` from `layout.daemon_config()`), not `contains`; the toml crate's own wording is not pinned (prefix `PATH: ` and a stable fragment). Files are written with the default mode the existing daemon tests use.

1. Counters: each of the seven limits set to `0` gives `PATH: key limits.K: 0 is not allowed; use 1 or more`, one case per key (two of these, `bot_inbound_per_minute` and `bot_inbound_per_hour`, have no test today).
2. Durations: `owner_away` `"3651d"`; each of `limits.retention`, `limits.lease`, `limits.code_ttl` at `"0s"` (`duration must be between 1s and 3650d`) and at `"1500ms"` (`duration must be a whole number of seconds`); `owner_away = "0s"` accepted (0) and `"1500ms"` refused as whole seconds; `retention = "60"` refused with the parser's text (read from the unchanged tree).
3. `listen = []` (`must contain at least one address`), `listen = ["bad"]` (key `listen`, parser text), `host_name = ""` (`PATH: key host_name: must not be empty`), the override `host_name` empty (same text), the override `owner_away_secs = 315_360_001` (`duration must be between 0s and 3650d`).
4. Order, one test of pairs (the first pair, TOML parse before `listen`, is structural: no mutant can swap it), each file or override set holding both errors and the earlier winning: TOML parse before `listen`; `listen` before file `host_name`; file `host_name` before file `owner_away`; file `owner_away` before override `host_name`; override `host_name` before the first limit; the ten limits in their order (each against the next; counter vs duration across the `max_stored_messages`/`retention` boundary); the last file limit before the override `owner_away`.
5. A file with every key set loads with `sources` equal to the exact thirteen-label vector (`Source::File`), the settings compared field by field (`DaemonSettings` has no `PartialEq` and none is added). One-hot sources, one named test over a table of the thirteen keys: a file holding only key K gives `Source::File` at exactly K's position in `KEYS` order and `Source::Default` everywhere else; and for `listen`, `host_name`, `owner_away` an override alone (no file) gives `Source::Override` at exactly that position. (An all-same-source pin cannot catch a permutation of the sources; the one-hot table fixes the zip order and the three-plus-ten chain.)
5b. Overrides never skip the file check: an invalid file `owner_away` with a valid override `owner_away` gives the file error; an invalid file `listen` with a non-empty `Overrides.listen` gives the file error; an invalid file `host_name` with a valid override gives the file error.
6. A file holding only `owner_away` and one limit leaves the other limits at `Limits::default()` with `Source::Default`; `Limits.away_secs` carries the file value, the override value, and the default (three cases).

The architect checks each pin's expected literal by hand from the unchanged code before locking.

## 5. Mutation plan (tester)

Every message text altered; each of the ten limits' key label swapped with a neighbour; each limit's default swapped with the next; the `WholeSeconds` / `WholeSecondsOrZero` rules swapped; `as_secs` replaced by `as_millis` for one limit; adjacent check pairs of pin 4 swapped (reachable ones; equivalents are recorded); the override `owner_away` validation moved before the limits; `limits.away_secs` left at the default; the zip chain order changed (listen/host/owner_away permuted); `parse_counter` returning `Some(0)`; the parse of `viewer_after` and `max_members` and the four millisecond settings (the shared helper's other callers) with the wrong rule or key. What the spec does not say: the override `host_name` equal to a valid value with an invalid file value (the file error wins); `Overrides.listen` empty (falls back to the file). A differential over generated daemon files (single-key and pair mutations of a valid file, with and without overrides) between the old module (scratch copy under `target/scratch/3j13-old/`) and the new one must show no difference in `Result` text or loaded value; the developer and the tester each run one, and each also runs it over the gateway and client loaders (their call sites change).

## 6. Order of work and acceptance

1. Pins first, run on the unchanged tree and shown passing (with the literal check by hand); then the refactor.
2. `cargo test --test daemon_config_errors --test config --test gateway_file_errors`, then the whole `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite at the same time: a second team shares the machine).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/config.rs src/config/gateway_file.rs src/config/client_file.rs tests/daemon_config_errors.rs`: no warn on the test file, `gateway_file.rs` and `client_file.rs` no new warn, `config.rs` loses Large Method (Low Cohesion stays); report the numbers.
4. `git status --short` shows only the assigned files; scratch under `target/scratch/3j13*` deleted.

## 7. Out of scope

Low Cohesion of `src/config.rs` (moving the duration and counter rules to their own module is the next spec), templates and `show_daemon`, error wording, any reorder of checks, `Overrides` and `DaemonSettings` shapes.

## 8. Review record (pre-lock)

Consultant findings, all accepted: (F1) the check order and the override `owner_away` being last are real and user-visible (`A2AMX_OWNER_AWAY_SECS`); (F2) the `parse_limited_duration` caller count is six today, nine after the change; (F3) the scope omitted the four `parse_millis` callers that deleting it forces to change; (F4) pin literals checked and correct; (F5) every pair of pin 4 is reachable except the structural parse-before-listen; (F6) an all-same-source pin cannot catch a permutation of the sources: one-hot table (pin 5); (F7) overrides must not short-circuit the file errors: pin 5b; (F8) item 4 kept, written as `Limits { away_secs, ..limits }` with a comment; (F9) parse and resolve each limit in one statement; (F10/F11) the signature changes and the removal of `KeySources` are sound given pin 5.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0 BLOCKED; 1 architect amendment (amendment 1, below).

Amendment 1 (architect, after the tester pass): `resolve_counter(path, key, default, value)` and `resolve_seconds(path, key, default, text)` name the repeated "parse, then resolve against the default" step (seven and three callers), so `resolve_limits` is ten one-call statements, not thirty lines of repeated chains. Behaviour, order, keys, messages and sources are unchanged; the tester's differential and mutation pass ran on the shape before the amendment, and the pins are behaviour pins, so the amendment is covered by the same suite (1915 passed).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Eleven findings: check order and override `owner_away` last are user-visible, caller counts wrong (six, not eight), `parse_millis` callers missing from scope, an all-same-source pin cannot catch a permutation, overrides must not skip file errors, parse and resolve in one statement | all absorbed before the lock (section 8) | engineering |
| Implementation | developer | Process deviation: the production edit began after the first eight-pin baseline and before the pin-oracle gaps (listen/host full-field, stable TOML assertions) were found; corrected and rerun | pins corrected, focused suite rerun, final acceptance green | engineering |
| Tester pass | tester | Gap P04: no pin held an empty override `host_name` with a failing first limit, although section 4 pin 4 names that precedence | architect added `override_host_name_precedes_the_first_limit`, shown failing when the validation is moved after `resolve_limits` | engineering |
| Architect review | architect | `resolve_limits` repeated one chain ten times and cs still flagged Large Method (118 lines): the spec's own target shape left the repetition | amendment 1, two typed helpers; Large Method now 90 lines | engineering |
| Architect review | architect | The architect's added P04 pin duplicated its neighbours (cs Code Duplication at four tests) | developer generates the four same-shaped named tests with one local `macro_rules!`; cs 10.00. Tag cs-driven: the macro is a few lines and keeps one named test per behaviour, accepted, not clearer than four plain tests | cs-driven |
| Architect review | architect | Claim in section 6 and 1 that `config.rs` loses Large Method was wrong: the repetition moved with the code into `resolve_limits` | accepted debt: the 90 remaining lines are ten helper calls plus the `Limits` literal and the sources array (data, no branches), as section 3 anticipated; Low Cohesion stays for its own spec | engineering |

Result: 61 mutants (59 killed, 1 equivalent: `rate_per_minute` default taken from `human_inbound_per_minute`, both 20; 1 gap closed by the P04 pin). Differentials (developer 33 cases, tester 83 over the daemon, gateway and client loaders) found no difference. cs: `gateway_file.rs`, `client_file.rs`, `tests/daemon_config_errors.rs` 10.00 with no warn; `src/config.rs` 8.38 (Low Cohesion, Large Method in `resolve_limits`). No verification-debt row.
