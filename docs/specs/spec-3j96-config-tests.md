# Spec 3j96: config tests split by policy file, and two long tests become focused tests

## 0. Status

LOCKED. Context `a2amx-config-tests-3j96-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0d49aee`.

Scope (may edit): `tests/config.rs` (moved with `git mv` to `tests/config/main.rs`), new `tests/config/daemon_file.rs`, `tests/config/gateway_file.rs`, `tests/config/client_file.rs`. Does not touch: any `src/` file, `Cargo.toml`, `tests/common`, `docs/` (the architect adds the review record and ledger rows).

## 1. Why

`tests/config.rs` is 1,339 lines (the code-health goal is no file over 1,000, tests included) with 41 tests for three different policy files (`daemon.toml`, `gateway.toml`, `client.toml`) in one flat module, one shared set of helpers, and CodeScene findings (`target/scratch/base-3j95/findings.tsv`): Low Cohesion at L1, Large Method at L181 (`invalid_values_name_key_and_file`, 73 lines) and L886 (`client_template_round_trip_mode_and_writer_safety`, 76 lines), and five Large Assertion Blocks (L51, L96, L318, L373 twice, L438).

Layout already used for the same cure in this series: a directory test target with `main.rs` holding the shared helpers and one child per responsibility (`tests/confine/`, `tests/broker/`). The `config` module of the product has the same three-way split (`daemon_file`, `gateway_file`, `client_file`), so the children mirror it.

Alternatives rejected: one child per test theme (templates, show, invalid values) mixes the three files in each child and would repeat the per-file fixtures; moving the helpers into `tests/common` (they are used by this target only); touching the five Large Assertion Blocks (each pins an exact settings or show text; splitting them hides what the exact-text test pins, the 3j70 precedent for `tests/picker/view.rs`).

## 2. Target shape (the consultant attacks this)

`tests/config/main.rs`: `#![allow(clippy::expect_used, clippy::unwrap_used)]`, the shared imports, `layout()`, `empty_overrides()`, `empty_client_overrides()`, `source_all()`, and `mod client_file; mod daemon_file; mod gateway_file;`. Children use `use super::*;`. Helpers are `pub(super)` only if the compiler needs it (private items of a parent are visible to children).

Test to child, by the base line anchors (L = line of `fn`):

- `daemon_file.rs` (`daemon.toml`, `config::load_daemon` and the daemon template): `defaults_without_file` L38, `full_file_overrides_every_key` L51, `overrides_beat_file` L96, `template_round_trip_and_mode` L124, `existing_file_is_unchanged` L170, `invalid_values_name_key_and_file` L181 (split below), `non_directory_config_parent_is_an_error` L256, `bounded_and_nonregular_files_are_rejected` L270, `duration_parser_and_formatter` L318, `daemon_rejects_subsecond_durations_except_owner_away_zero` L530, `show_daemon_reports_values_and_sources` L710, `key_table_drives_show_and_template` L739, `docs_template_is_consistent` L765, `daemon_bot_limits_validate_and_load_from_file` L1262.
- `gateway_file.rs` (`gateway.toml`, `config::load_gateway`, the gateway template): everything from `gateway_defaults_and_full_file` L373 to `gateway_empty_existing_file_is_preserved` L701 except L530; and `write_gateway_config` L1015, `assert_workspace_id_loads_from_file` L1020 and every test from `provider_defaults_to_discord` L1031 to the end except L1262.
- `client_file.rs` (`client.toml`): `client_defaults_file_zero_and_overrides` L772, `client_invalid_values_name_file_and_key` L835, `client_template_round_trip_mode_and_writer_safety` L886 (split below), `client_show_and_template_docs_are_exactly_scoped` L968.

Test names are kept (the module path prefix changes, e.g. `config::daemon_file::defaults_without_file`), except for the two splits:

- `invalid_values_name_key_and_file` (L181-254) becomes `invalid_values_name_key_and_file` (the case table and its loop only), `owner_away_zero_is_accepted_in_the_file` (the `owner_away = "0s"` write and the `away_secs == 0` assertion) and `owner_away_override_above_the_cap_is_rejected` (the `Overrides { owner_away_secs: Some(315_360_001), .. }` check). The base chains the second and third checks in one layout (the override check runs with `owner_away = "0s"` in the file); `owner_away_override_above_the_cap_is_rejected` uses a fresh `layout()` with no file, which is equivalent because the override is validated on its own (`src/config/daemon_file.rs` L407-419).
- `client_template_round_trip_mode_and_writer_safety` (L886-966) becomes `client_template_round_trip_and_mode` (L887-919: the generated file is 0600, loads the defaults with `Source::Default`, and loads again with every template line uncommented), `client_writer_leaves_existing_files_alone` (the empty file, the invalid-content file and the symlink: `ensure_client_file` changes none of them), and `client_file_limits_and_kinds_are_rejected` (the 64 KiB + 1 body, the non-UTF-8 body and the fifo, each through `load_client`). Each new test makes its own `layout()` and recreates the file state it needs with `fs::write`/`remove_file`; the base chained the states in one layout, so each test first sets up exactly the state the base left at that point.

No new helper beyond the two bodies' own setup. A fifo is made with `Command::new("mkfifo")` as in the base. Ordering the new tests must keep: in `client_file_limits_and_kinds_are_rejected`, `remove_file` after each regular-file write before the next kind (before `mkfifo`, which fails on an existing path, as base L944 and L951); in `client_writer_leaves_existing_files_alone`, `remove_file` after the empty-file step and before the symlink step. All imports (`Command`, `symlink`, `PermissionsExt`, `Duration`, `SocketAddr`, `Limits`, `Layout`, `tempdir`) stay in `main.rs`: each is used by a child, so no unused-import warning arises (the consultant probed `use super::*` with `deny(warnings)`); `self::layout()` in the gateway tests still resolves through the glob.

Behaviour preserved: every assertion and literal. Declared changes: the module path of every test; the two `include_str!("../docs/configuration.md")` literals (`docs_template_is_consistent`, `client_show_and_template_docs_are_exactly_scoped`) become `include_str!("../../docs/configuration.md")` because `include_str!` resolves relative to the file; the two splits (each part builds its own layout instead of continuing from the previous part's file state; the order of the base's checks inside the 76-line test is not kept across the new tests).

## 3. Out of scope

`src/config*`, the five Large Assertion Blocks, `tests/common`, other test files that read config, Low Cohesion if it remains in a child (dispositioned on merit with numbers).

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test config -- --list` lists 40 base names (module-prefixed; `client_template_round_trip_mode_and_writer_safety` is gone) plus 5 new (`owner_away_zero_is_accepted_in_the_file`, `owner_away_override_above_the_cap_is_rejected`, `client_template_round_trip_and_mode`, `client_writer_leaves_existing_files_alone`, `client_file_limits_and_kinds_are_rejected`) = 45; the base count is `git show HEAD:tests/config.rs | rg -c '^#\[test\]'` (41).
- `cargo test --test config` passes (45 tests); full `cargo test` once.
- No file of `tests/config/` over 1,000 lines.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j95 CAND`: the two Large Methods cleared; any added finding dispositioned on merit.
- Tester mutation check (scratch snapshot, AGENTS.md bounds): `src/config*` validation, show and template behaviour per policy file; tests-only diff, so the tester also runs each moved test against a mutation of the production code it pins and records survivors against the base file.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 41 tests, 1,339 lines, one flat module | `tests/config.rs` | probed `rg -c '^#\[test\]'`, `wc -l` |
| helpers `layout` (50 uses), `empty_overrides` (19), `empty_client_overrides` (13), `source_all` (4), `write_gateway_config` (23), `assert_workspace_id_loads_from_file` (3) | `tests/config.rs` | probed `rg -c` (counts include the definition) |
| `daemon_bot_limits_validate_and_load_from_file` uses `load_daemon` | `tests/config.rs` L1262 | read |
| the tail of `invalid_values_name_key_and_file` builds its own `layout()` | `tests/config.rs` L246 | read |
| `tests/config.rs` is referenced by no `Cargo.toml` target entry, no script, no doc | repo | probed `rg 'tests/config'`; consultant probed `--test config` too |
| `include_str!` is file-relative: two uses (L766, L1012) need `../../docs/configuration.md` | `tests/config.rs` | read (consultant H1) |
| `use super::*` makes private helpers, `self::layout()` and trait imports resolve in children without unused-import warnings | rustc 2024 probe | probed by consultant |
| directory test targets with `main.rs` and children are the series precedent | `tests/confine/`, `tests/broker/` | read |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/config.rs` (1,339 lines, 41 tests) became `tests/config/` (`main.rs` 39, `daemon_file.rs` 466, `gateway_file.rs` 606, `client_file.rs` 252 lines; 45 tests). CodeScene 478 to 471, one finding added. Cleared: two Large Methods, Low Cohesion on the old file, and the five Large Assertion Blocks (all five flagged blocks stopped being flagged in the children; the bodies are unchanged, so this is CodeScene's per-file measure and not a design gain, noted as such). Added: Low Cohesion on `gateway_file.rs`.

Low Cohesion disposition, on merit: `gateway_file.rs` is 23 behaviour tests of one feature (`gateway.toml`: provider, workspace id, allowed bots, away tag, limits, template and show) plus two small fixtures that serve them; splitting it further would split one policy file's tests across modules or move the fixtures out of their only users. Same row-6 reasoning as 3j89 and 3j94 (`docs/cs-false-positive-candidates.md`), recorded for the owner's review, not cleared.

Time: developer about 8 min, no fix round; tester about 35 min.

Mutants: developer 4 scratch mutants, all killed. Tester 15 mutants: 13 killed (the 64 KiB bound, the non-regular guard, UTF-8, the 0644 mode, existing-file overwrite, zero counters, owner-away zero rejected, the duration cap, the error file name, the daemon template host, client default, dangling-symlink write, client zero duration), 2 survive and also survive on the base file (gaps): M14b (`src/config/daemon_file.rs` override validation `WholeSecondsOrZero` changed to `WholeSeconds`: no test passes an `owner_away_secs` override of 0) and M15 (`src/config/client_file.rs` viewer override `0 => None` made `Some(Duration::ZERO)`: no test passes a client viewer override of 0). Neither is on a security or message-delivery path; ledger rows. Architect mutant: `src/config.rs` L167 file mode `0o600` to `0o644`, killed by three template tests, restored by sha256.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: two `include_str!("../docs/configuration.md")` break when the tests move one directory down; the spec claimed every literal preserved | declared change to `../../docs/configuration.md` (architect miss) |
| Draft review | consultant | MED: client split anchor L887-912 dropped two assertions (should end L919) | corrected (architect miss) |
| Draft review | consultant | MED: "the three share no state" was false (two checks chain one layout); equivalence stated | corrected (architect miss) |
| Draft review | consultant | MED: acceptance count wrong (40 base names plus 5 new, not 41 plus 4); the `remove_file` ordering for `mkfifo` and the symlink step unstated | corrected |
| Tester pass | tester | spec sentence "remove_file after each regular-file write" is stricter than the base, which overwrote the oversized file with the non-UTF-8 bytes without removing it | spec wording slip (architect); diff matches the base, no fix |
| Tester pass | tester | M14b and M15 survive on the base and the new files | ledger rows (gaps) |
| Architect review | architect | my first CodeScene compare reused a stale candidate directory (`--out` of an earlier failed scan) and reported the old file's findings as added | removed the directory and rescanned; add a check that the `--out` directory is new |

Change tags: the three children and `main.rs`: engineering (the file was 1,339 lines over three policy files; the children mirror `src/config`). The two splits: engineering (each gives a named behaviour its own test). No cs-driven change.
