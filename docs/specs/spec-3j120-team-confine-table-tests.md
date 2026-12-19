# Spec 3j120: team confine-table tests split into named tests, with the exact-64 write limit pinned

## 0. Status

LOCKED. Context `a2amx-team-confine-table-3j120-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `6c76890` (spec 3j119).

Scope (may edit): `tests/team/team_config.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record and removes the ledger row), `Cargo.toml`, `tests/common/`, every other test file, and every test of `team_config.rs` other than the two named below.

Public test seam, unchanged: `team::parse(text, dir, is_global)`; the shared `parse_error(text, dir)` from `tests/team/main.rs` (local files only: it passes `is_global = false`). Behavior-preserving test refactor with one added pin (section 2.3). A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j119/findings.tsv` (381 findings): Large Method at `tests/team/team_config.rs:492` (73 lines) and `:590` (100 lines).

- `confine_auto_is_accepted_in_any_team_file_and_team_false_is_accepted` (492): five behaviors in one body: `auto = true` accepted in a global and a local file; a session's `[session.confine] auto` rejected for both values; `auto` defaulting to confinement and `auto = false` accepted (global and local); `auto` with `enabled = false` rejected; disabled team confinement leaves sessions unconfined and a per-session `enabled = false` opts one out.
- `confine_table_covers_disabled_and_merged_limit_rules` (590): five groups: a session `enabled = true` or own options override a disabled team and merge its lists; team options and defaults enable confinement (`no_default_hides` false, no table means none); a session `enabled = false` opts out and its own options are then rejected; an unknown key and an unknown grant are rejected (with the closest-match hint); the merged `write` list (40 + 30 entries) is over the 64-entry limit and a 4097-byte entry is over the byte limit.

The tester of spec 3j119 found a gap next to the second test: changing `>` to `>=` at `src/team/confine_table.rs:8` (`values.len() > MAX_LIST_ENTRIES`) survives, because no test parses a merged list of exactly 64 entries; 65 fails and the disabled shortcut returns before the limit. It is in `docs/verification-debt.md`; this spec closes it with one named test.

Alternatives rejected: splitting with a table over `(text, dir, global, expected)` (the five groups assert different things: a flag, `confine == None`, an error text, list contents); a `parse_ok` helper (each site has its own `expect` message and asserts a different field; a one-line wrapper over `team::parse(..).expect(..)` is the pass-through AGENTS.md forbids); a wider change of every `std::path::Path::new("/work/demo")` in the file (only the two tests are in scope).

## 2. Target shape

All new tests stay in `team_config.rs` in the place of the old ones, each with its own text constants and no shared state. Every input text, directory, `is_global` flag and expected value of the old tests is kept.

1. In place of test 492:
   - `auto_is_accepted_in_global_and_local_team_files`: the two-row loop (`/work/project` global, `/work/demo` local) asserting `sessions[0].auto`;
   - `session_confine_auto_is_rejected_for_either_value`: the `["true", "false"]` loop; the local error goes through `parse_error`, with the exact-equality assertion kept;
   - `team_auto_implies_confinement_and_rejects_enabled_false`: `missing_enabled`, `global_false`, `local_false`, `auto_disabled` (global, `team::parse(..).expect_err`), all team `[confine] auto` semantics;
   - `enabled_false_in_team_or_session_leaves_sessions_unconfined`: `disabled`, `mixed`.
2. In place of test 590:
   - `session_options_override_a_disabled_team_and_merge_its_lists`: `inherited`, `team_disabled`;
   - `team_options_and_defaults_enable_confinement_and_no_table_means_none`: `default_hides`, `enabled`, `no_table`;
   - `session_can_opt_out_but_not_with_options_set`: `disabled`, `own_option` (the error via `parse_error`, the `contains` kept);
   - `unknown_confine_key_and_grant_are_rejected`: `unknown_key` (`team::parse`, the `{:#}` format kept), `unknown_grant` (via `parse_error`, the `contains` kept);
   - `merged_write_lists_are_limited_by_entries_and_bytes`: `merged_limit` and `merged_bytes` (via `parse_error`, the `contains` kept; the 40 and 30 entry lists built as before).
3. One new test beside the previous one: `merged_write_list_of_exactly_sixty_four_entries_is_accepted`: a team `write` list `'team-0'` to `'team-39'` and a session `write` list `'session-0'` to `'session-23'` (disjoint, so deduplication does not shrink the merged list) parse, and `sessions[0].confine.as_ref().expect("confined").write.len() == 64`. Same text shape and directory as `merged_limit` (`/work/demo`, local).
4. At the five `parse_error` sites the old `expect_err` labels ("session auto", "disabled session options", "unknown session grant", "merged write limit", "merged write byte limit") go away; only inputs and expected strings are kept. No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at `team_config.rs:492` (73) and `:590` (100) | `findings.tsv` | probed |
| 2 | the limit check is `values.len() > crate::confine::MAX_LIST_ENTRIES` with `MAX_LIST_ENTRIES` 64 and applies to the merged list (the existing 40 + 30 test reaches it) | `src/team/confine_table.rs:8-11`, `team_config.rs:660-674` | read; the value 64 by the existing error text "at most 64 entries" |
| 3 | `parse_error(text, dir)` exists in `tests/team/main.rs` (spec 3j119) and passes `is_global = false` | `tests/team/main.rs:46` | read |
| 4 | no test or source depends on the old names; only history names them (`spec-3ex-team-tests-split.md:48` has `confine_table_covers_disabled_and_merged_limit_rules` in a range row) | `rg -n` over `docs tests src` | probed |
| 5 | `tests/team` runs 160 tests; `team_config.rs` has 16 | `cargo test --test team -- --list`, `rg -c` | probed |
| 6 | no test covers an exact-64 merged write list on the team parse path (other 64 pins are at the plan layer in `tests/confine`); the merge and dedup run before the limit check (`src/team.rs:271`, `confine_table.rs:120-125`), and relative entries pass syntax checks | `rg -n "64" tests`, read | probed, read |

## 4. Out of scope

The other tests of `team_config.rs` and its Low Cohesion row; other `tests/team` files (`dry_run.rs`, `lifecycle.rs`, `plan_and_status.rs`, `team_file_lookup.rs`); the `std::path::Path::new` spelling in other tests; `src/`.

## 5. Acceptance

- `cargo test --test team` passes twice (160 to 168: test 492 into four, +3; test 590 into five, +4; one new pin, +1; the count comes from `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn confine_auto_is_accepted_in_any_team_file_and_team_false_is_accepted|fn confine_table_covers_disabled_and_merged_limit_rules" tests` finds nothing.
- Every expected string and input text of the old tests is present in the new ones (architect compares from `git diff -U0`).
- Whole-tree scan against `target/scratch/cand-3j119`: both Large Method rows cleared, nothing added (the architect runs it).
- Tester mutation pass in a scratch snapshot: `src/team/confine_table.rs:8` `>` to `>=` must now be killed by the new pin (the required first mutant); plus `auto` accepted in a session table; `auto` defaulting to off; `auto` with `enabled = false` accepted; team `enabled = false` ignoring a session `enabled = true`; session options not overriding a disabled team; team options not enabling confinement; default hides off by default; unknown key accepted; the closest-match hint dropped; the merged limit counting only the session list; the byte limit dropped; and mutants the spec does not name. The tester names the killing test for each and classifies survivors.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0. Fix rounds after the first implementation: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft | architect | acceptance arithmetic written as 169 then corrected to 168 in the same draft | fixed before review |
| draft review | consultant | claim 5 said `team_config.rs` has 17 tests; it has 16 (the total 160 was right) | claim corrected |
| draft review | consultant | claim 4 ("names occur only here") was false as worded: `spec-3ex-team-tests-split.md:48` names one in a range row | reworded; history needs no edit |
| draft review | consultant | the third auto test name joined two unrelated behaviors ("auto ... and disabled sessions") | regrouped: `team_auto_implies_confinement_and_rejects_enabled_false` (four team-auto sites) and `enabled_false_in_team_or_session_leaves_sessions_unconfined` (two sites); `engineering` |
| draft review | consultant | the pin's entry shapes were left implicit; dropped `expect_err` labels not stated | shapes `team-0..39` and `session-0..23` and the dropped labels written into the spec |
| implementation | developer | scratch self-check failed to build first (`extension/` not copied for `include_str!`) | re-ran with `extension/` copied; tester used the same fix |

Times: consultant about 6 min, developer about 12 min over 1 round, tester about 25 min. Scan 381 to 379: Large Method -2 (`team_config.rs`), nothing added. Tests 160 to 168 in `tests/team` (the +1 is the new pin). Mutants: 22 production mutants, all killed, including the required exact-64 boundary (`>` to `>=` killed by the new pin; the old 40+30 test passes it) and a vacuity probe (overlapping lists fail the len assertion). The verification-debt row for the team write-list limit is removed: closed. Both splits `engineering`: each old test held four or five independent behaviors. Tester note: its helper did not set `ulimit -u` internally (the baseline and final commands did); the exact-name `a2amx` count stayed 1. Fresh architect checks: `cargo test --test team` 168 passed, clippy and fmt clean, no suppressions, every expected string present in the diff.
