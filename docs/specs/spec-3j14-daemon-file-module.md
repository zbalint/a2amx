# Spec 3j14: the daemon settings live in their own module, beside the gateway and client ones

## 0. Status

DRAFT (awaiting consultant pre-lock review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j14-2026-12-07`. Developer plan file: `target/scratch/3j14/plan.md`.
Developer: junior (a move with no behaviour change; every moved function keeps its body; the pins already exist).

**Scope (may be edited):** `src/config.rs` (loses the daemon part), new `src/config/daemon_file.rs`, `docs/architecture.md` only if it names the moved items (read first), the `config` row of the module table in `AGENTS.md`.
**Does not touch:** `src/config/gateway_file.rs`, `src/config/client_file.rs`, every test (none is edited or moved), `CHANGELOG.md` (no user-visible change), `Cargo.toml`, `.semgrep/`, `scripts/`, every caller outside `src/config*` (the public path `a2amx::config::...` does not change).
Public test seam: `config::load_daemon`, `config::show_daemon`, `config::daemon_template`, `config::ensure_daemon_file`, as `tests/config.rs`, `tests/daemon_config_errors.rs` and the other suites already use them.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/config.rs` still has Low Cohesion: it holds three loaders' shared rules (file read, value parsing, duration parsing, templates) and also all of the daemon's own settings (file shape, key table, display, load, show, template), while the gateway and the client settings already live in `config/gateway_file.rs` and `config/client_file.rs`. The daemon is the odd one out. A senior developer would give it the same module the other two have, and leave `config.rs` as the shared rules and the public path. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `config.rs` has no unit tests (`#[cfg(test)]`), and no file outside `src/config*` calls anything private there; the only crate-internal user of a private-looking item is `relay_files.rs:90`, which calls `config::file_error` (already `pub(crate)`). | `src/config.rs`, grep | probed (grep) |
| `gateway_file.rs` and `client_file.rs` import the shared items from `super` (`DurationRule`, `Source`, `append_template_keys`, `ensure_file`, `file_error`, `format_duration`, `parse_counter`, `parse_limited_duration`, `read_config`, `resolve`, `source_label`). | `gateway_file.rs:8`, `client_file.rs:6` | read |
| The daemon part is: `Overrides`, `DaemonSettings`, `LoadedDaemon`, `FileConfig`, `FileLimits`, `Key`, `DefaultValue`, the fourteen `display_*` functions, `KEYS`, `parse_file`, `default_listen`, `parse_listen`, `validate_host`, `read_daemon_file`, `resolve_counter`, `resolve_seconds`, `resolve_limits`, `load_daemon`, `ensure_daemon_file`, `show_daemon`, `default_text`, `daemon_template`. | `src/config.rs` | read |
| The shared part is: `Source`, `MAX_FILE_BYTES`, `MAX_DURATION_SECS`, `resolve`, `file_error`, `read_config`, `parse_counter`, `DurationRule`, `validate_duration`, `parse_limited_duration`, `ensure_file`, `append_template_keys`, `source_label`, `parse_duration`, `format_duration`. | `src/config.rs` | read |
| `Source` is used by the daemon part and by both other loaders, so it stays in `config.rs`. | grep | probed |

The architect re-checks every row against the tree at lock time; the developer checks the list of moved items again before moving (an item not in either list is reported, not guessed).

## 3. Target shape

1. New `src/config/daemon_file.rs` holds every item of the daemon part listed in section 2, with bodies, comments and visibility unchanged except as item 3 says. It imports the shared items from `super` exactly as `gateway_file.rs` does, plus `crate::layout::Layout` and `crate::messaging::Limits`.
2. `src/config.rs` keeps the shared part, `mod daemon_file;` beside the other two, and the re-export `pub use daemon_file::{DaemonSettings, LoadedDaemon, Overrides, daemon_template, ensure_daemon_file, load_daemon, show_daemon};` next to the existing two (names sorted as rustfmt writes them). The public path of every moved name is unchanged.
3. Visibility: a shared item the daemon module now needs from `super` becomes `pub(super)` only where the existing sibling modules already reach it the same way (check the compiler); nothing becomes `pub`. `Key`, `DefaultValue` and the `display_*` functions stay private to the new module. If the compiler needs a visibility change not listed here, report it.
4. No function body, error text, order of checks or default changes. The moved code is byte-identical apart from `use` lines and the `super::` imports. `cargo fmt` runs afterwards; the diff of the moved items (ignoring the file they are in) is empty.
5. `docs/architecture.md`: if it names `src/config.rs` as the home of daemon items, the sentence is updated to name `config/daemon_file.rs`; `AGENTS.md`'s `config` row says in one clause that the three settings files each live in their own submodule and `config.rs` holds the shared file and value rules. No other prose changes.

No new type, trait, parameter object or wrapper is added. A shared item that ends up used by one module only is not moved (that is a later spec, if at all).

## 4. Pins

No new pins: the move changes no behaviour and the daemon loader already has pins (`tests/config.rs`, `tests/daemon_config_errors.rs`, 3j13). The developer shows `cargo test --test config --test daemon_config_errors --test gateway_file_errors` passing before and after, with the same counts. The mutation pass below is the check that the move changed nothing.

## 5. Mutation plan (tester)

A diff-only pass: the moved items are compared with `git diff --color-moved=dimmed-zebra` (or by extracting each item and comparing text) between HEAD and the new tree; any moved line that is not identical is a finding. Differential: a generated set of daemon files (single-key and pair mutations of a valid file, with and without overrides) through `config::load_daemon`, `show_daemon` and `daemon_template` in a HEAD copy under `target/scratch/3j14-old/` against the new tree: no difference in `Result` text, loaded value or template text. A mutation sample (five mutants: a default swapped, a key label swapped, a message text altered, the check order of two limits, a `display_*` swap) must be killed by the existing suite, to show the pins still reach the moved code.

## 6. Order of work and acceptance

1. Run `cargo test --test config --test daemon_config_errors --test gateway_file_errors` and record the counts. Then the move.
2. Same focused tests, then the whole `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite at the same time: a second team shares the machine).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/config.rs src/config/daemon_file.rs src/config/gateway_file.rs src/config/client_file.rs`: report every number. Expected: `config.rs` loses Low Cohesion or the report says why not; `daemon_file.rs` has no new kind of warn beyond the Large Method of `resolve_limits` (90 lines of data, accepted in 3j13).
4. `git status --short` shows only the assigned files; scratch under `target/scratch/3j14*` deleted.

## 7. Out of scope

Splitting the shared part further, renaming anything, changing any behaviour, the `resolve_limits` data shape, `Provider` and `AllowedBot` (they stay in `gateway_file.rs`), any test file.
