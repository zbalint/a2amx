# Spec 3j26: `messaging.rs` splits into envelope and validation submodules

## 0. Status

DRAFT (awaiting consultant review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j26-2026-12-08`. Developer plan file: `target/scratch/3j26/plan.md`.
Developer: senior (a 856-line module whose public paths are used by 82 files; the risk is a wrong visibility or a missed re-export, not the code).

**Scope (may be edited):** `src/messaging.rs` (items removed, two `mod` lines and `pub use` lines added), the new `src/messaging/envelope.rs` and `src/messaging/validation.rs`, and the module table row in `AGENTS.md` and the matching text in `docs/architecture.md` if it names the module's contents.
**Does not touch:** any test file, any caller, any signature, any message text, `Cargo.toml`, `CHANGELOG.md` (no user-visible change). Every moved item keeps its name, signature, visibility, body and doc comment.
Test seams: `a2amx::messaging::*` through `tests/messaging/` and every other test; the four unit tests inside `messaging.rs` move with the code they test.

## 1. Why

Owner goal (standing): zero CodeScene findings, reached by a better design and never by satisfying the number. `src/messaging.rs` (856 lines, 7.55) holds eight responsibilities: identity and origin types, limits and presence, the message state and error type, name, host, interval and body validation, address helpers, envelope rendering, paste and channel parsing, and draft and typing helpers. cs flags Low Cohesion, String Heavy Function Arguments and one five-argument function. The envelope text format (render, paste wrap, channel view, id scan) and the validation rules (what a name, host, interval or body may contain) are two separate things a reader looks for by name, each about 190 lines, and neither needs the other. The split gives each a file named for it and leaves `messaging.rs` as the vocabulary: types, limits, presence, state, error and address.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `messaging.rs` has 856 lines; the unit tests are lines 783-856 (four tests: `heartbeat_interval_accepts_units_and_rejects_invalid_ranges`, `activity_interval_errors_include_direction_label`, `human_origin_and_envelope_are_exact`, `human_session_name_is_not_a_valid_agent_name`). | `src/messaging.rs` | read |
| 82 files name `messaging::` (src and tests); `render_envelope` has one non-test caller (`src/store.rs:57`), `input_is_typing` one (`src/session.rs:393`), `sanitize_draft` one (`src/daemon/reports.rs:212`). | grep | read |
| The only private helpers shared between the planned groups are `valid_dns_label` and `is_label_char` (used by `valid_bot_name` and `default_host_name` in the core, and by `validate_name` and `validate_host`), the `code` constants and `MessageError` (core, used by validation), and `is_disallowed_control` (used by `validate_body_content` and `sanitize_draft`, both going to validation). A child module reads its parent's private items, so none changes visibility. | grep of the helper names | read |
| The architect's probe of the target shape (stdin copies in scratch, nothing in the tree) scores the core 10.00, `validation.rs` 9.68 (String Heavy Function Arguments: the validators take the string they validate) and `envelope.rs` 9.38 (String Heavy Function Arguments and the five-argument `render_envelope`). | cs probe | probed |
| `src/commands.rs` already has `src/commands/*.rs` children declared with `mod`, so the `src/x.rs` plus `src/x/y.rs` layout is the house style. | `src/commands.rs` | read |

The architect re-checks every row at lock time.

## 3. Target shape

`src/messaging.rs` keeps, in their present order: the module docs, `use`s it still needs, the constants, `Origin`, `Direction`, `origin_of`, `is_remote_sender`, `RemoteMode`, `TeamScope`, `Party`, `display_duration`, `hold_explanation`, `Limits`, `Presence`, `PresenceCause`, `MessageState`, `MessageError` and its `code` constants, `is_label_char`, `valid_dns_label`, `valid_bot_name`, `parse_bot_address`, `team_visible`, `agent_visible`, `visible`, `default_host_name`, `address`, `local_part`, and `input_is_typing`. After the last item it declares `mod envelope;` and `mod validation;` and re-exports every moved public item with `pub use envelope::{...}; pub use validation::{...};`, so every `messaging::name` path used anywhere still resolves and no caller changes.

`src/messaging/validation.rs` (one module doc line: what a name, host, interval or message body may contain): `validate_role`, `validate_name`, `validate_reset_steps`, `validate_host`, `interval_error`, `parse_interval`, `interval_from_seconds`, `invalid`, `is_disallowed_control`, `validate_body_content`, `validate_message`, `sanitize_draft`, in that order, plus the unit tests `heartbeat_interval_accepts_units_and_rejects_invalid_ranges`, `activity_interval_errors_include_direction_label` and `human_session_name_is_not_a_valid_agent_name`.

`src/messaging/envelope.rs` (one module doc line: how a message becomes and is read back from its envelope): `push_escaped_attribute`, `render_envelope`, `paste_bytes`, `unwrap_channel`, `channel_view`, `parse_paste_candidate`, `unwrap_pastes`, `parse_envelope_id`, `envelope_ids`, in that order, plus the unit test `human_origin_and_envelope_are_exact`.

Each child starts with `use super::{...}` naming exactly what it needs. No new type, parameter object, trait, wrapper or rename; the five-argument `render_envelope` and the string-heavy validators are not changed here (section 7). `AGENTS.md`: the `messaging` module row says it owns the vocabulary (envelope types, limits, presence, states, addresses) and names `messaging/envelope.rs` (rendering and reading envelopes) and `messaging/validation.rs` (what names, hosts, intervals and bodies may contain). `docs/architecture.md` changes only if it describes the module contents.

## 4. Pins

None added: the change moves code and the 82 test files pin every public item through its unchanged path. The tester proves "nothing changed" mechanically (section 5), not with new tests.

## 5. Mutation plan (tester)

This is a move, so the plan is a differential check, not a mutant list. (1) From the diff, list every item removed from `messaging.rs` and show it in exactly one of the two new files with an identical body (a normalised textual diff per item, doc comments included); (2) `cargo doc --no-deps` or `rustc` public-item listing before and after: the set of `a2amx::messaging::*` public paths is identical (probe with a throwaway test file in the snapshot that names each path); (3) mutants: drop one name from each `pub use` (the build must fail in a caller), change one moved body (a unit test or `tests/messaging/` must fail: pick `valid_dns_label` use in `validate_name`, `push_escaped_attribute`, `is_disallowed_control`), swap the order of two `pub use` entries (equivalent). Snapshot `target/scratch/3j26-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, AGENTS.md "A mutant run is bounded"; `messaging` tests spawn no daemon but the full suite does, so run the mutants with `cargo test --test messaging` plus `cargo test --lib`.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test messaging` and `cargo test --lib`. Then the move.
2. `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/messaging.rs src/messaging/envelope.rs src/messaging/validation.rs`: `messaging.rs` no finding; the remaining findings are exactly the ones in section 2's probe row, none new.
4. `git status --short` shows only the three source files, `AGENTS.md` and, if changed, `docs/architecture.md`; scratch deleted. `git diff -M --stat` shows the moves as renames of text, not rewrites.

## 7. Out of scope

`render_envelope`'s five arguments and the validators' string arguments (the next spec decides a parameter object for the former; the latter is a false-positive candidate that needs the owner's approval), `Limits`, `Presence` and `MessageState` internals, moving `input_is_typing` (no finding), renaming any item, any change to a message text.
