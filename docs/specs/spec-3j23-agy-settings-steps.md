# Spec 3j23: `wire_agy_argv` adds its permission rule and trusted workspaces in named steps

## 0. Status

DRAFT (pre-lock consultant review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j23-2026-12-07`. Developer plan file: `target/scratch/3j23/plan.md`.
Developer: junior (two extractions inside one function; the settings JSON it writes is pinned byte-for-byte by `tests/agy_wiring.rs`).

**Scope (may be edited):** `src/harness.rs` only, the body of `wire_agy_argv` and new private functions placed right after it.
**Does not touch:** any test, the public signature of `wire_agy_argv`, `wire_claude_argv`, `wire_claude_channel_argv` and `wire_omp_argv` (their argument counts are the next spec), `docs/` (except the review record the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seam: `wire_agy_argv` through `tests/agy_wiring.rs`, and a real Agy launch through `tests/daemon_cli/kill_and_down.rs`.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/harness.rs` has four findings; this spec takes the Bumpy Road in `wire_agy_argv` (two blocks with nested conditions). The function builds the Agy settings object in one pass: status line and queued-message mode, the `permissions.allow` rule, and the `trustedWorkspaces` list with the canonical path of the working directory. The last two are independent steps with their own validation error and one `shortcut:` comment. A senior developer would name them. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `wire_agy_argv` is called by `commands/launch.rs` (`wire_agy`) and `tests/agy_wiring.rs` only; its signature stays. | `src/harness.rs`, grep | read (the architect re-greps at lock) |
| Behaviour today, in this order: `take_user_settings`; resolve the user status line; `--settings JSON must be an object` when the settings are not an object; insert `statusLine` and `queuedMessages`; `permissions` (object, else error `--settings permissions.allow must be an array`) then `allow` (array, else the same error), append the a2amx tool rule unless present; `trustedWorkspaces` (array, else `--settings trustedWorkspaces must be an array`), then the working directory as given, then its canonical path when `canonicalize` succeeds and the string differs, each appended unless already present; finally insert the `--settings` argument. When both `permissions` and `trustedWorkspaces` are malformed the permissions error comes first. | `src/harness.rs:743-808` | read |
| Pinned by `tests/agy_wiring.rs`: the rule added and not duplicated, user permissions merged, non-array `allow` rejected (`:92-123`), non-array `trustedWorkspaces` rejected (`:205-233`), symlink and canonical and dot paths (`:237-275`). Not pinned (the architect's read): `permissions` that is not an object (the error text says `permissions.allow`), and both fields malformed at once (which error comes first). | `tests/agy_wiring.rs` | read |
| The architect's probe of the target shape (scratchpad, nothing in the tree) takes `harness.rs` from 9.53 to 9.68 with the Bumpy Road gone; the first probe, which only moved the trusted-workspaces block into one function, still had the Bumpy Road (the `if` inside the `for`), which is why `workspace_paths` is its own function. The three argument-count findings remain by design (section 7). | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`wire_agy_argv` keeps its signature and, after inserting `statusLine` and `queuedMessages`, calls `allow_agy_tool(object)?;` then `trust_workspace(object, cwd)?;` and finishes with the unchanged `insert_extras`. Three new private functions follow it:

1. `fn allow_agy_tool(settings: &mut serde_json::Map<String, serde_json::Value>) -> anyhow::Result<()>`: the `permissions` and `allow` navigation with their two identical error texts and the append of `crate::agy::tool_rule()` unless present. Moved unchanged.
2. `fn trust_workspace(settings: &mut serde_json::Map<String, serde_json::Value>, cwd: &Path) -> anyhow::Result<()>`: the `trustedWorkspaces` array (error text unchanged), then for each path of `workspace_paths(cwd)` push it unless present.
3. `fn workspace_paths(cwd: &Path) -> Vec<String>`: `cwd` as given, then its canonical path when `fs::canonicalize` succeeds and the string differs. The `shortcut:` comment moves with the `canonicalize` call, unchanged.

The call order keeps the permissions error ahead of the trusted-workspaces error. No other type, parameter object or trait. One-line doc comments. No behaviour change, including the (odd) `permissions.allow` error text for a non-object `permissions`.

## 4. Pins

The two unpinned behaviours of section 2 are pinned by the architect before the lock, in `tests/agy_wiring.rs`, passing on the unchanged code (`non_object_permissions_are_rejected_with_the_allow_message`, `malformed_permissions_are_reported_before_malformed_trusted_workspaces`; the tester shows them failing under mutants 3 and 8 on the new code): a non-object `permissions` is rejected with the `permissions.allow` text, and with both `permissions` and `trustedWorkspaces` malformed the permissions error is the one returned. The developer lists, before editing, the test that reaches each branch of the three functions (already present, newly absent, `canonicalize` failing or equal) and reports a branch no test reaches. The developer does not edit tests.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j23-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". Every mutant is isolated: the module builds a JSON value and an argument vector, re-executes nothing, and `cargo test --test agy_wiring` spawns no daemon. Do not run `kill_and_down` for the mutants.

Mutants, each to be killed by a named test or classified: (1) `allow_agy_tool` skips the rule; (2) the rule appended without the presence check (duplicates); (3) a non-object `permissions` accepted silently (replaced); (4) `trust_workspace` skips the presence check; (5) `workspace_paths` returns only the given path; (6) `workspace_paths` returns only the canonical path; (7) the canonical path pushed even when equal (a duplicate entry is deduplicated by the presence check: classify); (8) `trust_workspace` runs before `allow_agy_tool` (the double-malformed pin); (9) a non-array `trustedWorkspaces` replaced instead of rejected; (10) `queuedMessages` or `statusLine` dropped (outside the moved code; expected killed). What the spec does not say: `canonicalize` failing (a missing directory) falls back to the given path only; classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test agy_wiring` and the suites the developer lists. Then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/harness.rs`: no finding on `wire_agy_argv`, `allow_agy_tool`, `trust_workspace` or `workspace_paths`; the three argument-count warns remain.
4. `git status --short` shows only `src/harness.rs`; scratch deleted.

## 7. Out of scope

The argument counts of `wire_claude_argv`, `wire_claude_channel_argv` and `wire_omp_argv` (about fifty test call sites; the next spec decides whether a wiring options type is the better design), `take_user_settings`, the file length of `harness.rs` (1,094 lines, over the goal; a split by harness is a separate spec), any rename.
