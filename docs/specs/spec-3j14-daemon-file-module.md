# Spec 3j14: the daemon settings live in their own module, beside the gateway and client ones

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j14-2026-12-07`. Developer plan file: `target/scratch/3j14/plan.md`.
Developer: junior (a move with no behaviour change; every moved function keeps its body; the pins already exist).

**Scope (may be edited):** `src/config.rs` (loses the daemon part), new `src/config/daemon_file.rs`, the `config` row of the module table in `AGENTS.md`.
**Does not touch:** `src/config/gateway_file.rs`, `src/config/client_file.rs`, every test (none is edited or moved), `CHANGELOG.md` (no user-visible change), `Cargo.toml`, `.semgrep/`, `scripts/`, every caller outside `src/config*` (the public path `a2amx::config::...` does not change).
Public test seam: `config::load_daemon`, `config::show_daemon`, `config::daemon_template`, `config::ensure_daemon_file`, as `tests/config.rs`, `tests/daemon_config_errors.rs` and the other suites already use them.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/config.rs` still has Low Cohesion: it holds three loaders' shared rules (file read, value parsing, duration parsing, templates) and also all of the daemon's own settings (file shape, key table, display, load, show, template), while the gateway and the client settings already live in `config/gateway_file.rs` and `config/client_file.rs`. The daemon is the odd one out. A senior developer would give it the same module the other two have, and leave `config.rs` as the shared rules and the public path. The cs number is the acceptance check, not the instruction.

This reverses a recorded choice: spec 3fo kept the daemon half as the root, next to the shared machinery, and rejected a separate `common` child; 3j13 section 7 announced a values module as the next Low Cohesion step. The reason for cutting differently: today a reader who looks for the daemon file handling finds it in six ranges mixed with shared helpers; after the move the three policy files are peers with the same shape (settings, key table, load, show, template, ensure), and the shared rules stand alone. The architect probed the cut with `cs check` over the line ranges each side would keep (nothing written): the shared part scores 10.00 with no warn, the daemon part 9.50 with only Large Method in `resolve_limits`. Alternatives rejected: `Overrides`, `DaemonSettings` and `LoadedDaemon` staying in the root (breaks the symmetry with `GatewaySettings` and `LoadedGateway`), the key table and display functions in a file of their own (the gateway file keeps its table), a values module first (leaves daemon code in the root and is not needed).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `config.rs` has no unit tests (`#[cfg(test)]`), and no file outside `src/config*` calls anything private there; the only crate-internal user of a private-looking item is `relay_files.rs:90`, which calls `config::file_error` (already `pub(crate)`). | `src/config.rs`, grep | probed (grep) |
| `gateway_file.rs` and `client_file.rs` import the shared items from `super` (`DurationRule`, `Source`, `append_template_keys`, `ensure_file`, `file_error`, `format_duration`, `parse_counter`, `parse_limited_duration`, `read_config`, `resolve`, `source_label`). | `gateway_file.rs:8`, `client_file.rs:6` | read |
| The daemon part is: `Overrides`, `DaemonSettings`, `LoadedDaemon`, `FileConfig`, `FileLimits`, `Key`, `DefaultValue`, every `display_*` function (fifteen: thirteen per key, plus `display_counter` and `display_duration`), `KEYS`, `parse_file`, `default_listen`, `parse_listen`, `validate_host`, `read_daemon_file`, `resolve_counter`, `resolve_seconds`, `resolve_limits`, `load_daemon`, `ensure_daemon_file`, `show_daemon`, `default_text`, `daemon_template`. | `src/config.rs` | read |
| The shared part is: `Source`, `MAX_FILE_BYTES`, `MAX_DURATION_SECS`, `resolve`, `file_error`, `read_config`, `parse_counter`, `DurationRule`, `validate_duration`, `parse_limited_duration`, `ensure_file`, `append_template_keys`, `source_label`, `parse_duration`, `format_duration`. | `src/config.rs` | read |
| `docs/architecture.md:400` says the `config` module owns `config/daemon.toml`: it names the module, not the file, so it stays true and is not edited. `docs/backlog.md:129` (the root's Low Cohesion) is the architect's update in the accepting commit, not the developer's. | `docs/architecture.md`, `docs/backlog.md` | read |
| `Source` is used by the daemon part and by both other loaders, so it stays in `config.rs`. | grep | probed |

The architect re-checks every row against the tree at lock time; the developer checks the list of moved items again before moving (an item not in either list is reported, not guessed).

## 3. Target shape

1. New `src/config/daemon_file.rs` holds every item of the daemon part listed in section 2, with bodies, comments and visibility unchanged except as item 3 says. It holds the moved items in their current relative order (so the moved-block diff is whole blocks). Its imports are what the moved code names: from `super` `DurationRule`, `Source`, `ensure_file`, `file_error`, `format_duration`, `parse_counter`, `parse_limited_duration`, `read_config`, `resolve`, `validate_duration` (not `append_template_keys` or `source_label`, which `show_daemon` and the daemon template do not use); `std::net::SocketAddr`, `std::path::Path`, `std::time::Duration`, `anyhow::{anyhow, bail}`, `serde::Deserialize`, `crate::layout::Layout`, `crate::messaging::Limits`. `config.rs` drops the imports it no longer uses (`SocketAddr`, `Deserialize`, `Layout`, `Limits` among them); the compiler and clippy settle the exact set.
2. `src/config.rs` keeps the shared part, `mod daemon_file;` beside the other two, and the re-export `pub use daemon_file::{DaemonSettings, LoadedDaemon, Overrides, daemon_template, ensure_daemon_file, load_daemon, show_daemon};` next to the existing two (names sorted as rustfmt writes them). The public path of every moved name is unchanged.
3. No visibility changes: a child module reads its parent's private items (`client_file.rs` already imports the private `read_config`), and the moved `pub` items keep `pub` for the re-export. `Key`, `DefaultValue` and the `display_*` functions stay private to the new module. Any visibility change the compiler seems to need is a finding to report, not an edit.
4. No function body, error text, order of checks or default changes. The moved code is byte-identical apart from `use` lines and the `super::` imports. `cargo fmt` runs afterwards; the diff of the moved items (ignoring the file they are in) is empty.
5. `docs/architecture.md` is not edited (section 2). `AGENTS.md`'s `config` row says in one clause that the three settings files each live in their own submodule and `config.rs` holds the shared file and value rules. No other prose changes.

No new type, trait, parameter object or wrapper is added. A shared item that ends up used by one module only is not moved (that is a later spec, if at all).

## 4. Pins

No new pins: the move changes no behaviour and the daemon loader already has pins (`tests/config.rs`, `tests/daemon_config_errors.rs`, 3j13). The developer shows `cargo test --test config --test daemon_config_errors --test gateway_file_errors` passing before and after, with the same counts. The mutation pass below is the check that the move changed nothing.

## 5. Mutation plan (tester)

A text pass: every moved item is extracted from HEAD `config.rs` and from the new `daemon_file.rs` and compared (`git diff --color-moved=dimmed-zebra` or a script); any moved line that is not identical, and any blank-line or comment change inside an item, is a finding. The pass counts the moved items on each side (the section 2 list: the daemon item count must be equal and no item left behind or duplicated). No HEAD differential build and no generated differential: the code is byte-identical, no glob import or `module_path!` exists in `config.rs`, so a compile plus the text diff shows every name resolves to the same item (this saves a second full build on the WSL disk, AGENTS.md scratch rule). A mutation sample of five mutants, run in a scratch snapshot under `target/scratch/3j14-tester/` with `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target` (amendment 1: the tester skill forbids mutating the shared checkout, and the shared target directory avoids a second full build), must be killed by the existing suite to show the pins still reach the moved code: a default swapped for one that differs (`max_stored_messages` with `retention_secs`, not `rate_per_minute` with `human_inbound_per_minute`, which are both 20), a key label swapped, a message text altered, the check order of two limits, a `display_*` swap.

## 6. Order of work and acceptance

1. Run `cargo test --test config --test daemon_config_errors --test gateway_file_errors` and record the counts. Then the move.
2. Same focused tests, then the whole `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite at the same time: a second team shares the machine).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/config.rs src/config/daemon_file.rs src/config/gateway_file.rs src/config/client_file.rs`: report every number. Expected (probed by the architect over the line ranges): `config.rs` 10.00 with no warn; `daemon_file.rs` 9.50 with only the Large Method of `resolve_limits` (90 lines of data, accepted in 3j13).
4. `git status --short` shows only the assigned files; scratch under `target/scratch/3j14*` deleted.

## 7. Out of scope

Splitting the shared part further, renaming anything, changing any behaviour, the `resolve_limits` data shape, `Provider` and `AllowedBot` (they stay in `gateway_file.rs`), any test file.

## 8. Review record (pre-lock)

Consultant findings, all accepted: (F1) fifteen `display_*` functions, not fourteen; (F2) no visibility change is needed, a child module reads its parent's private items; (F3) the import set is listed (`validate_duration` is new to the daemon module; `append_template_keys` and `source_label` are not used); (F4) the moved items keep their relative order; (F5) the reversal of the 3fo and 3j13 plans is stated with the reason and the probe numbers (config.rs 8.38 to 10.00, the shared part probed through `cs check --file-name` on stdin); (F6) a differing default pair, no HEAD build or generated differential for a byte-identical move, mutants run (amendment 1: in a scratch snapshot, per the tester skill, not in the checkout), and the item counts compared; (F7) `docs/architecture.md` is not edited, `docs/backlog.md` is the architect's; (F8) the commands work, step 3 expectation tightened. The consultant also falsified the riskiest claim (that the shared part alone would look like a grab-bag) by probing: it scores 10.00.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 (the tester's BLOCKED on mutating the checkout, resolved by amendment 1).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Eight findings: fifteen not fourteen `display_*` functions, no visibility change needed, import set misstated, item order unstated, the reversal of the 3fo and 3j13 plans unstated, mutation plan (equivalent default pair, a second HEAD build for a byte-identical move), docs claims | all absorbed before the lock (section 8); the consultant's probe showed the shared part alone scores 10.00 | engineering |
| Tester pass | tester | BLOCKED: the spec said to run the mutants in the checkout, the tester skill forbids it | amendment 1: scratch snapshot with the shared target directory | engineering |
| Architect review | architect | The developer's `AGENTS.md` module-table row said the shared file put `Provider` and the key tables in `config.rs`; both live in the submodules | architect rewrote the row | engineering |
| Developer report | developer | Process: the first REPORT was sent before the final-sequence evidence (fmt, cs, scratch deletion); an amended report followed | none needed, no code changed | engineering |

Result: text pass clean (36 daemon items byte-identical and in order, 16 shared items unchanged, `config.rs` diff only deletions plus `mod daemon_file;` and the re-export); five mutants run, five killed (default swap, key label swap, message text, check order, `display_rate`); no survivor. Fresh checks by the architect: `cargo test --no-fail-fast` 1915 passed, 3 ignored, clippy and fmt clean. cs: `config.rs` 8.38 to 10.00 (Low Cohesion gone), `daemon_file.rs` 9.50 with only the Large Method of `resolve_limits` (90 lines of data, accepted in 3j13); whole tree 821 to 820. No verification-debt row. The change is `engineering`: the three policy files now have the same shape.
