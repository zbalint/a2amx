# Spec 3j23: `wire_agy_argv` adds its permission rule and trusted workspaces in named steps

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j23-2026-12-07`. Developer plan file: `target/scratch/3j23/plan.md`.
Developer: junior (three small extractions in one function; the settings JSON it writes is pinned byte-for-byte by `tests/agy_wiring.rs`).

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
| Pinned by `tests/agy_wiring.rs`: user permissions merged, non-array `allow` rejected (`:92-123`), non-array `trustedWorkspaces` rejected (`:205-233`), the cwd already listed is not duplicated (`:55-90`), symlink, canonical and dot paths and their order (`:237-275`), a missing directory falling back to the given path (`:21-52`, which assumes `/work/project` does not exist on the host). The consultant showed the rule's presence check was NOT pinned (no test starts with the rule already in `allow`; `default_settings_are_injected_once` counts `--settings` arguments); the architect added `an_existing_a2amx_rule_is_not_duplicated`, plus `non_object_permissions_are_rejected_with_the_allow_message` and `malformed_permissions_are_reported_before_malformed_trusted_workspaces`, all in the lock commit and passing on the unchanged code. | `tests/agy_wiring.rs` | read |
| The architect's probe of the target shape (scratchpad, nothing in the tree) takes `harness.rs` from 9.53 to 9.68 with the Bumpy Road gone; the first probe, which only moved the trusted-workspaces block into one function, still had the Bumpy Road (the `if` inside the `for`). The consultant (F2) pointed out that the push-unless-present logic exists twice, so `push_unique`, not a `workspace_paths` helper, is the design: it removes the duplication and the loop, and probes at the same 9.68. The three argument-count findings remain by design (section 7). | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`wire_agy_argv` keeps its signature and, after inserting `statusLine` and `queuedMessages`, calls `allow_agy_tool(object)?;` then `trust_workspace(object, cwd)?;` and finishes with the unchanged `insert_extras`. Three new private functions follow it (the first two real responsibilities, one settings key each; the third removes duplication):

1. `fn allow_agy_tool(settings: &mut serde_json::Map<String, serde_json::Value>) -> anyhow::Result<()>`: the `permissions` and `allow` navigation with their two identical error texts, then `push_unique(allow, crate::agy::tool_rule())`.
2. `fn trust_workspace(settings: &mut serde_json::Map<String, serde_json::Value>, cwd: &Path) -> anyhow::Result<()>`: the `trustedWorkspaces` array (error text unchanged), `push_unique` of the working directory as given, then (with the `shortcut:` comment, unchanged, on the `canonicalize` call) `push_unique` of the canonical path when `fs::canonicalize` succeeds.
3. `fn push_unique(list: &mut Vec<serde_json::Value>, item: String)`: pushes `item` as a string value unless an equal string is already in the list. It replaces the "push unless present" logic written twice today (the rule, and each workspace path); the `canonical != cwd` test goes, because `push_unique` already drops the equal string (mutant 7 is therefore equivalent).

The call order keeps the permissions error ahead of the trusted-workspaces error. No other type, parameter object or trait. One-line doc comments. No behaviour change, including the (odd) `permissions.allow` error text for a non-object `permissions`.

## 4. Pins

The two unpinned behaviours of section 2 are pinned by the architect before the lock, in `tests/agy_wiring.rs`, passing on the unchanged code (`non_object_permissions_are_rejected_with_the_allow_message`, `malformed_permissions_are_reported_before_malformed_trusted_workspaces`; the tester shows them failing under mutants 3 and 8 on the new code): a non-object `permissions` is rejected with the `permissions.allow` text, and with both `permissions` and `trustedWorkspaces` malformed the permissions error is the one returned. The developer lists, before editing, the test that reaches each branch of the three functions (already present, newly absent, `canonicalize` failing or equal) and reports a branch no test reaches. The developer does not edit tests.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j23-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". Every mutant is isolated: the module builds a JSON value and an argument vector and `cargo test --test agy_wiring` spawns no daemon; one test there runs the test binary itself (`agy_empty_gemini_dir_ignores_cwd_decoy`), which no mutant touches and which cannot recurse. Do not run `kill_and_down` for the mutants.

Mutants, each to be killed by a named test or classified: (1) `allow_agy_tool` skips the rule; (2) the rule appended without the presence check (killed by `an_existing_a2amx_rule_is_not_duplicated`); (3) a non-object `permissions` accepted silently (replaced); (4) the presence check removed from `push_unique` (killed by the cwd-already-listed test and the rule pin); (5) `trust_workspace` adds only the given path; (6) `trust_workspace` adds only the canonical path; (6b) the canonical path pushed before the given path (symlink test checks order); (6c) a failing `canonicalize` yields no workspace at all instead of the given path (killed only because `/work/project` does not exist on the host); (6d) a non-array `allow` replaced instead of rejected; (7) `push_unique` pushing the canonical path even when equal to the given one is the same as mutant 4 on that site: classify any survivor; (8) `trust_workspace` runs before `allow_agy_tool` (the double-malformed pin); (9) a non-array `trustedWorkspaces` replaced instead of rejected; (10) `queuedMessages` or `statusLine` dropped (outside the moved code; expected killed). What the spec does not say: `canonicalize` failing (a missing directory) falls back to the given path only; classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test agy_wiring` and the suites the developer lists. Then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/harness.rs`: no finding on `wire_agy_argv`, `allow_agy_tool`, `trust_workspace`; the three argument-count warns remain.
4. `git status --short` shows only `src/harness.rs`; scratch deleted.

## 7. Out of scope

The argument counts of `wire_claude_argv`, `wire_claude_channel_argv` and `wire_omp_argv` (about fifty test call sites; the next spec decides whether a wiring options type is the better design), `take_user_settings`, the file length of `harness.rs` (1,094 lines, over the goal; a split by harness is a separate spec), any rename.

## 8. Review record (pre-lock)

Consultant findings: F1 (high) the rule's presence check was unpinned and the claim "pinned" false: pin added (`an_existing_a2amx_rule_is_not_duplicated`), claims row corrected; F2 (medium) `workspace_paths` is a single-caller helper that exists to remove a bump, while the push-unless-present logic is duplicated: replaced by `push_unique` (probe 9.68, same score); allow_agy_tool and trust_workspace tagged `engineering`; F3 the `current_exe` test named in section 5; F4 mutants 6b, 6c, 6d added; F5 the pins are stated as being in the lock commit.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna (advisor model not exposed); tester (omp) opencode-go/deepseek-v4.1-flash (configured plan and advisor models not exercised). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft | architect | Probe of the first shape (trusted-workspaces block moved whole) still had the Bumpy Road | the `for`-with-`if` replaced by `push_unique` calls | engineering |
| Draft review | consultant | F1 (high): the claim that the rule's presence check is pinned was false; mutant 2 would survive | pin `an_existing_a2amx_rule_is_not_duplicated` added before the lock, shown failing under mutant 2 | engineering |
| Draft review | consultant | F2: `workspace_paths` was a single-caller helper that only removed a bump, while the push-unless-present logic existed twice | replaced by one `push_unique`; same score | engineering |
| Draft review | consultant | F3, F4, F5: `current_exe` test not named, mutants 6b to 6d missing, pins described as future | spec text corrected | engineering |
| Tester pass | tester | E1: `push_unique` that only compares the first element survived; every pin put the rule or cwd at index 0 | pin `an_existing_rule_or_workspace_behind_other_entries_is_not_duplicated` added by the architect, shown failing under E1 | engineering |
| Tester pass | tester (advisor, after the REPORT) | Static note: nothing pinned sibling keys under `permissions` or extra existing `trustedWorkspaces` entries (a `retain` on `permissions` or a `clear` of the list would survive) | the same pin extended (a `deny` key, an existing `/elsewhere` workspace); the `retain` mutant shown failing | engineering |
| Process | developer | the REPORT took over an hour of wall time with no command running for 17 minutes (a status query was needed) | none; recorded | none |

Tester pass: 14 mutants (the spec's 13 and E1), 13 killed at the time, 1 gap closed by the pin above; 13 old-versus-new cases (malformed permissions, allow, trustedWorkspaces, empty cwd, symlink loop) gave byte-identical output. The order of pushing the given path and canonicalizing changed (old code canonicalized first): unobservable, no seam. Result: cs `harness.rs` 9.53 to 9.68; the three argument-count warns remain for the next spec.
