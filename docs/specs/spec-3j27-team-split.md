# Spec 3j27: `team.rs` splits into file, confine_table and resolve submodules

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j27-2026-12-08`. Developer plan file: `target/scratch/3j27/plan.md`.
Developer: senior (a 784-line module whose public items are used by many files, with two cross-module visibility changes).

**Scope (may be edited):** `src/team.rs` (items removed, three `mod` lines and the `pub use` added), the new `src/team/file.rs`, `src/team/confine_table.rs` and `src/team/resolve.rs`, and the `team` row in the `AGENTS.md` module table.
**Does not touch:** any test file (including `src/team/tests.rs`), any caller, any signature of a public item, any error message, `Cargo.toml`, `CHANGELOG.md` (no user-visible change). Every moved item keeps its name, signature, body and doc comments; only the two visibility changes of section 3 are allowed.
Test seams: `a2amx::team::*` through the test files that name it (125 uses of `team::parse`, 24 of `check_global_allowed`, 18 of `Action`, ...) and `src/team/tests.rs`, which reaches the module through `use super::*`.

## 1. Why

Owner goal (standing): zero CodeScene findings, reached by a better design and never by satisfying the number. `src/team.rs` (784 lines, 8.54) is flagged Low Cohesion and String Heavy Function Arguments. It already holds three jobs that a reader looks for by name: the team's data and plan (the public types, `inspect`, `reset_targets`, `plan`, `flag_sessions`), reading a team file into sessions (TOML shapes, the `[confine]` tables with their validation and merge, scope, session tables), and resolving the names a session refers to (the team prefix, `allow_agents`, `watch` and `control_from` references). The crate already splits the module this way for `team/directory.rs` and `team/validate.rs`; the three jobs have no shared helper except `TeamSession` and two calls, so each gets a file named for it.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `team.rs` has 784 lines, `mod directory; mod validate;` at lines 12-13, `pub use directory::{check_global_allowed, team_name_for}; pub use validate::validate_session_confine; use validate::validate_sessions;` at 15-17, and `#[cfg(test)] mod tests;` at 783-784. | `src/team.rs` | read |
| Item groups by line (before the move): file reading: `TeamFile` 94-107, `parse` 282, `parse_raw_sessions` 311, `reject_renamed_allow` 361, `build_scope` 532, `session_from_table` 569; confine tables: `validate_confine_list` 392, `validate_confine_syntax` 410, `validate_team_grants` 424, `validate_confine_tables` 437, `own_has_options` 467, `merge_confine_list` 478, `merge_confine` 486; name resolution: `resolve_team_sessions` 334, `validate_allow_agent_part` 592, `resolve_agent_allow_entry` 598, `resolve_agent_allow` 619, `ReferenceContext` 646, `is_single_segment` 652, `resolve_explicit_reference` 656, `resolve_reference` 681, `resolve_references` 706. | `src/team.rs` | read |
| A scan over the groups (every top-level item, `pub(crate)` included) finds five cross-group uses: `ConfineTable` (core, used by file and confine_table), `TeamSession` (core, used by file and resolve), `deduplicated_values` (`pub(crate)`, line 382, used by `merge_confine_list` and `merge_confine`, and by `src/commands/launch.rs:130` as `crate::team::deduplicated_values`), `merge_confine` (confine_table, called by `parse_raw_sessions`) and `resolve_team_sessions` (resolve, called by `parse`). No other item of one group names an item of another. | scan plus grep | probed |
| `src/team/tests.rs` names none of the private items that move and takes only core items through `use super::*`. `team::parse` is also used by `tests/suggest.rs`, `tests/grant.rs`, `tests/docs_examples.rs` and `tests/confine/grants_links_and_env.rs`. | grep | read |
| The architect's probe of the target shape (stdin copies in scratch, nothing in the tree) scores the core 10.00, the file group 10.00, the confine group 9.68 and the resolve group 9.68; the two latter keep only String Heavy Function Arguments (the helpers take names and entries as strings). | cs probe | probed |
| A child module reads its parent's private items, including `use` imports and private struct fields; a sibling reads only what is `pub(super)`. | Rust privacy rules | recalled, to be confirmed by the compile |

The architect re-checks every row at lock time.

## 3. Target shape

`src/team.rs` keeps, in their present order: the module docs, its `use` lines (only those still needed), `mod directory; mod validate;`, the public types and `TeamSession` with its impl, `deduplicated_values` (stays here with its `pub(crate)` path, so `commands/launch.rs` is unchanged; the children call it as `super::deduplicated_values`), `ConfineTable` (kept here so file and confine_table share it; it stays private and its fields are readable from the children), `Action`, `new_auto_grants`, `escape_notices`, `ConflictReason`, `Conflict`, `Entry`, `EntryState`, `ResetTarget`, `ResetState`, `ResetOptions` with its impl, `reset_targets`, `inspect`, `flag_sessions`, `plan`, the `#[cfg(test)] mod tests;`. After `mod validate;` it declares `mod file; mod confine_table; mod resolve;` and `pub use file::parse;`, so `team::parse` is unchanged. `use validate::validate_sessions;` stays in the core (`flag_sessions` calls it); `file.rs` adds `use super::validate::validate_sessions;`. The core drops only the `validate_name` import if the compiler says it is unused.

`src/team/file.rs` (module doc: reading a team file into sessions): `TeamFile`, `parse`, `parse_raw_sessions`, `reject_renamed_allow`, `build_scope`, `session_from_table`. `parse` stays `pub`.
`src/team/confine_table.rs` (module doc: the `[confine]` tables of a team file, their checks and the merge of the team table with a session's own): `validate_confine_list`, `validate_confine_syntax`, `validate_team_grants`, `validate_confine_tables`, `own_has_options`, `merge_confine_list`, `merge_confine`. `merge_confine` becomes `pub(super)`.
`src/team/resolve.rs` (module doc: resolving the names a session refers to): `resolve_team_sessions`, `validate_allow_agent_part`, `resolve_agent_allow_entry`, `resolve_agent_allow`, `ReferenceContext`, `is_single_segment`, `resolve_explicit_reference`, `resolve_reference`, `resolve_references`. `resolve_team_sessions` becomes `pub(super)`.

These two `pub(super)` are the only visibility changes. Each child states exactly the `use` lines it needs (external crates and `super::{...}`), and the core drops the `use` lines it no longer uses; no new public path appears. The children's `//!` docs, and the core's, carry no intra-doc links to the private modules (they warn). `docs/architecture.md` names no file of the team module and needs no edit. No new type, parameter object, trait, wrapper or rename. `AGENTS.md`: the `team` row (it says the team file and flag formats and the up-plan, pure) names `team/file.rs` (reading a team file), `team/confine_table.rs` (the confine tables), `team/resolve.rs` (name resolution) and the existing `directory.rs` and `validate.rs`.

## 4. Pins

None added: the change moves code and the test files that name `team::*` pin every public item through its unchanged path. The tester proves "nothing changed" mechanically (section 5).

## 5. Mutation plan (tester)

A move, so the plan is a differential check plus mutants. (1) Per-item differential: every item block of `git show HEAD:src/team.rs` (attributes, derives, doc and plain comments, body, inner items) appears exactly once in the four files with an identical body, right-stripped; the only differences are the two `pub(super)` and the `use`, `mod` and `pub use` lines. (2) Public-path check: the set of public items of `a2amx::team` before and after is identical, and a throwaway test in the snapshot names each public path. (3) Mutants in a scratch snapshot (`target/scratch/3j27-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, AGENTS.md "A mutant run is bounded"): drop `pub use file::parse` (the build must fail), drop the `pub(super)` of each of the two (the build must fail), change one body per child (a `team::parse` test must fail: pick `merge_confine_list`, `resolve_references`, `reject_renamed_allow`), drop `#[serde(deny_unknown_fields)]` from `TeamFile` (a test with an unknown top-level key must fail; if none does, report a gap for the ledger). Several `tests/team/*` files start a real daemon, so every run follows the bounded-run rules and the plan marks each mutant isolated or not; kill body mutants with a test filter (for example `cargo test --test team parse_sessions`) rather than the whole target. (4) `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps` stays clean (no intra-doc link to a private module).

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test team --test suggest --test grant --test docs_examples --test confine` and `cargo test --lib`. Then the move.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/team.rs src/team/file.rs src/team/confine_table.rs src/team/resolve.rs`: `team.rs` and `file.rs` no finding; `confine_table.rs` and `resolve.rs` only String Heavy Function Arguments; none new.
4. `git status --short` shows only the four source files and `AGENTS.md`; scratch deleted; `git diff --color-moved=plain` shows the moves.

## 7. Out of scope

The String Heavy Function Arguments of the two children (a false-positive candidate that needs the owner's approval), `src/team/validate.rs`, `src/team/directory.rs`, `src/team/tests.rs`, any rename, any change to a message text, the next spec's targets (`commands/team/dry_run.rs`).

## 8. Pre-lock review record

Consultant review (a2amx-consultant, one round) found: the scan missed `deduplicated_values` (`pub(crate)`, called by `commands/launch.rs`; it now stays in the core); `validate_sessions` stays in the core and `file.rs` imports it too; the claim that the test target spawns no daemon was false; `src/team/tests.rs` does not name `parse` and other test targets use `team::parse`; the `deny_unknown_fields` mutant was misnamed; a `team::confine` module would sit beside `crate::confine` and the `confine` field, so the child is `confine_table.rs`; docs must not link private children. All absorbed above. Privacy claims (children read the parent's private items; `pub(super)` without a private-interface warning) held by the consultant's reading and are confirmed by the compile.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed this session; pre-lock review only); developer (senior, agy) Antigravity CLI, Gemini 4 Hydrogen (Medium) as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The grouping scan skipped `pub(crate) deduplicated_values`, which `commands/launch.rs` calls; the spec had no home for it | it stays in the core, scan claim corrected to five cross-group uses | engineering |
| Draft review | consultant | `validate_sessions` import placement was either/or; it must stay in the core and be imported again by `file.rs` | spec text | engineering |
| Draft review | consultant | "the test target spawns no daemon" was false; `tests/team/*` start daemons | bounded-run rules applied, test filters named | engineering |
| Draft review | consultant | `tests/team/tests.rs` claim wrong, other test targets use `team::parse`, `deny_unknown_fields` mutant misnamed | spec text | engineering |
| Draft review | consultant | `team::confine` would sit beside `crate::confine` and the `confine` field | child named `confine_table.rs` | engineering |
| Tester pass | tester | F1 the spec said `mod` lines come after `mod validate;`, rustfmt orders them alphabetically; F2 `resolve_team_sessions` signature reflowed by rustfmt after `pub(super)` | accepted, no code change; the spec text over-specified order | engineering |

Tester pass: 54 item blocks matched, 17 public paths identical, seven mutants killed (three compile checks, four by named tests), no survivor. Architect: line multiset of the old file against the four new files differs only by `use`, `mod`, `pub use`, `pub(super)` and module doc lines; suite 1982 passed. Result: cs `team.rs` 8.54 to 10.00, `file.rs` 10.00; `confine_table.rs` and `resolve.rs` 9.68 keep only String Heavy Function Arguments (false-positive candidate, needs owner approval).
