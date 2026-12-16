# Spec 3j81: harness wiring tests split into argv, settings, settings errors and status line modules, repeated argv call and settings read get names

## 0. Status

LOCKED. Context `a2amx-harness-wiring-tests-3j81-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `74c5f6f`. Test-only.

Scope (may be edited): `tests/messaging/harness_wiring.rs` (becomes the parent); new `tests/messaging/harness_wiring/argv.rs`, `settings.rs`, `settings_errors.rs`, `status_line.rs`.
Does not touch: `src/`, `tests/messaging/main.rs` (it already has `mod harness_wiring;`), the other messaging modules, `tests/statusline.rs`, `tests/claude_channel.rs`, other specs.

## 1. Why

`tests/messaging/harness_wiring.rs` (796 lines, 12 tests) has 10 CodeScene findings at base `target/scratch/base-3j80` (586 total): Low Cohesion; Large Method on `harness_defaults_and_claude_argv_wiring_are_exact` (line 4, 194 lines), `claude_settings_characterize_exact_errors_precedence_and_separators` (486, 91) and `claude_status_line_precedence_and_command_metadata_are_preserved` (622, 114); Large Assertion Blocks at 4 (3 blocks), 226, 319, 486; Code Duplication at 399 and 582. The file mixes four concerns (the launch argv and its prompts, the user's `--settings` merge, the settings errors, the status line resolution) and writes `harness::wire_claude_argv(harness::ClaudeArgvOptions { .. }).expect(..)` 24 times with the same fields and reads the merged `--settings` JSON out of the result 12 times (`position` of `--settings` plus `from_str`).

Alternatives rejected: a builder or default struct for `ClaudeArgvOptions` (it is `src` API; test-only change); a table folding the exact-wiring asserts (each is a contract with a name); moving the status line tests into `tests/statusline.rs` (that binary tests the `a2amx statusline` command, not the wiring).

## 2. Target shape

`tests/messaging/harness_wiring.rs` is the parent: the module list (`argv`, `settings`, `settings_errors`, `status_line`), `use super::*;` and two fixtures the children share:
- `fn wire_plain(args: &[&str], cwd: &Path, config_dir: &Path) -> anyhow::Result<Vec<String>>`: `harness::wire_claude_argv` with `exe` `/usr/bin/a2amx`, `authorize_peers` false, `role` `None`, `channel` false and the given `cwd` and `config_dir`. The 15 base calls with exactly those fields use it (lines 229, 271, 299, 320, 370 (inside its loop, with `value.as_str()`), 400, 438, 494, 565, 642, 670, 694, 717, 753, 773); `args` includes the leading `"claude"` as every base argv does. A call that varies the exe, authorization, role or channel keeps its `ClaudeArgvOptions` literal: lines 12, 68, 94, 120, 135, 156, 175 (exe `/tmp/a2amx binary`, which the asserts at 31, 57, 64 and 193 quote), 205 (exe `/tmp/it's/a2amx`) and 583 (channel true). Callers `.expect` or `.expect_err` as today.
- `fn merged_settings(argv: &[String]) -> serde_json::Value`: the value after the `--settings` flag parsed as JSON (`position` then `from_str`, both `expect`ed). Replaces the 12 `position`-based reads (lines 286, 309, 334, 380, 421, 605, 656, 680, 704, 727, 763, 787); the direct-index reads at 49, 189-190, 218 and 254 stay as written, because they pin the position (`argv[n] == "--settings"`) together with the value.

`argv.rs` (the launch argv and its prompts; tests keep their base bodies except where stated):
- `claude_and_generic_default_delivery_modes` (the two `default_deliver` asserts of line 5-6).
- Setup: lines 8-11 (two temp dirs, `cwd`, `exe` = `Path::new("/tmp/a2amx binary")`) are repeated in each of the four launch tests below that need them (`exact`, `prompts`, `channel`, `separator`): the same four lines, because the asserts quote the exe and the tests are independent; this copy is expected to leave a Code Duplication finding (§3).
- `claude_argv_wiring_with_role_and_peers_is_exact` (lines 8-67: asserts on `argv[0..=10]`, the MCP config JSON, the allowed tools, the prompt and the settings JSON, kept as written).
- `append_system_prompt_is_peers_only_role_only_or_absent`: the three launches of lines 68-134 as one loop over `(authorize_peers, role, expected: Vec<String>)` with the three rows (peers only: `[PEER_AUTHORIZATION_PROMPT]`; role only: the consultant role sentence literal of line 110; none: empty), asserting `system_prompts(&argv) == expected`, where `fn system_prompts(argv: &[String]) -> Vec<String>` (private to `argv.rs`) returns the value after each `--append-system-prompt`: that one equality covers the base asserts (position + 1 value, count one, flag absent). The channel test keeps its asserts as written (the value after the flag), so no count check is added there.
- `channel_launch_gets_the_same_prompts_as_a_plain_launch`: the two launches of lines 135-173 (channel with peers and role, channel with role only), asserting the prompt value after the flag.
- `settings_come_before_the_separator_and_no_prompt_is_added` (lines 175-200).
- `claude_argv_shell_quotes_apostrophe_paths_exactly` (as it is).

`settings.rs` (merge of the user's `--settings`; bodies as in base, using `wire_plain` and `merged_settings` where their fields match): `claude_settings_inline_preserves_user_settings_and_prompt`, `claude_settings_equal_form_and_whitespace_are_inline`, `claude_settings_existing_hooks_are_preserved_and_extended`, `claude_settings_file_forms_resolve_against_session_cwd`, `claude_settings_last_occurrence_wins`, `claude_channel_settings_merge_matches_plain_launch`.

`settings_errors.rs`: `claude_settings_errors_fail_with_settings_context` (as it is, with `wire_plain`), and `claude_settings_characterize_exact_errors_precedence_and_separators` split in two: `claude_settings_error_messages_are_exact` (the ten `(args, expected message)` pairs of lines 507-563 as one loop over a table of `(&[&str], &str)`, same arguments and messages; the temp directory and its two files stay as they are) and `claude_settings_after_the_separator_are_untouched` (lines 565-578; it calls `wire_plain` with `Path::new(".")` as `cwd`, no files are read, and asserts the last two arguments as in base). The temp directory with `invalid.json` (`{`) and `array.json` (`[1]`) of lines 432-436 and 487-491 is one fixture `fn invalid_settings_files() -> TempDir`, used by the context test and the message test (the `invalid.json` file is written as in base although the message table does not read it).

`status_line.rs`: one fixture, `fn status_line_sources() -> (TempDir, TempDir)` (cwd and config dir with the local, project and global `settings` files of lines 623-640 written), used by all of its tests; the long test of line 622 becomes four tests with their base asserts:
- `inline_status_line_wins_with_its_padding_and_refresh_interval` (lines 642-668),
- `local_settings_status_line_wins_over_project_and_global` (670-692),
- `project_settings_status_line_wins_when_local_is_absent` (693-714, removing the local file first),
- `global_settings_status_line_is_used_when_only_it_remains` (716-737, removing local and project).
The fail-open test (741) becomes two: `invalid_status_line_sources_leave_the_project_status_line_untouched` (lines 742-771) and `a_control_character_in_an_inline_status_line_command_is_kept_as_given` (773-795). The invalid sources of lines 742-751 (invalid local, other-type project, array global) are one fixture `fn invalid_status_line_sources() -> (TempDir, TempDir)`, used by both tests (the control character test uses the same sources as in base).

Test count: 12 to 21 (4 removed, 13 added). No assert is removed or loosened; the three loops (prompts table, error messages table, existing file forms loop) are the only tables; the expected values stay literals.

## 3. Out of scope and expected stays

`src/`; renaming a base test that this spec does not split; changing any literal.

CodeScene findings the architect expects may stay, recorded as accepted if the design is the honest one: Large Assertion Blocks on the exact-wiring contract (`claude_argv_wiring_with_role_and_peers_is_exact`: the MCP config and the settings JSON literals) and on the merged settings literals (`settings.rs` inline and hooks tests); Code Duplication between `claude_settings_last_occurrence_wins` and the channel merge test, and in `argv.rs` from the repeated four-line launch setup, if the probe still reports them. The developer reports every finding left per file and adds no helper to clear one.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test messaging` passes. The `--list` of the binary taken before the first edit (12 `harness_wiring` tests) is compared with the one after, with the `harness_wiring::<module>::` prefix stripped: removed exactly `harness_defaults_and_claude_argv_wiring_are_exact`, `claude_settings_characterize_exact_errors_precedence_and_separators`, `claude_status_line_precedence_and_command_metadata_are_preserved`, `claude_status_line_invalid_files_and_shapes_are_fail_open`; added exactly the names §2 gives: `claude_and_generic_default_delivery_modes`, `claude_argv_wiring_with_role_and_peers_is_exact`, `append_system_prompt_is_peers_only_role_only_or_absent`, `channel_launch_gets_the_same_prompts_as_a_plain_launch`, `settings_come_before_the_separator_and_no_prompt_is_added`, `claude_settings_error_messages_are_exact`, `claude_settings_after_the_separator_are_untouched`, the four status line names and the two fail-open names, so five names in `argv.rs`, two in `settings_errors.rs` and six in `status_line.rs` (13 added, 4 removed: 12 - 4 + 13 = 21 tests). Full `cargo test --no-fail-fast` passes; log saved.
3. `git diff --stat` lists only the five scoped files; `tests/messaging/main.rs` unchanged.
4. `wc -l` of every file under 1,000.
5. The developer runs `CS_DISABLE_VERSION_CHECK=1 cs check --file-name <path> < <path>` on the parent and each child and reports every finding left; leaves changes unstaged. The architect stages (new files included), runs `scripts/codescene-count.sh scan --out target/scratch/cand-3j81 --index` and `compare` against `target/scratch/base-3j80`: the 10 findings of the file cleared except §3, none added elsewhere.
6. Every `assert*` of the base appears in the result, in its test or its loop; none added or loosened.
7. Tester mutation pass in a scratch snapshot (AGENTS.md bounds, no ulimit command) on `src/harness.rs` wiring: flags and their order, the allowed tools list, MCP config, prompts (peer, role, both, neither, channel), the settings merge (inline, `=` form, whitespace, file forms and their cwd, last wins, hooks extension and preservation, error messages and their precedence, `--` separator), the shell quoting, the status line precedence (inline, local, project, global), its padding and refresh interval, the type check, the fail-open paths and the control character. A survivor is classified; one present in the base is a gap entry.

## 5. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| the file has 796 lines, 12 tests, 10 findings | `wc -l`, `rg "^fn "`, `target/scratch/base-3j80/findings.tsv` | read |
| `wire_claude_argv` is written 24 times; the `--settings` position read 12 times | `rg -c` | probed |
| `wire_claude_argv` returns `anyhow::Result<Vec<String>>` and `ClaudeArgvOptions` has the 7 fields shown | `src/harness.rs:502-512` | read |
| other test files that call it are `tests/statusline.rs` and `tests/claude_channel.rs`; neither depends on this file | `rg wire_claude_argv tests` | probed |
| `tests/messaging/main.rs` has `mod harness_wiring;` and the imports `Path`, `TempDir`, `harness` | `tests/messaging/main.rs:1-14` | read |
| the 15 calls that fit `wire_plain` and the 9 that do not | lines listed in §2 | probed (consultant), the developer confirms before editing |
| the 12 `--settings` position reads and the 4 direct-index reads | lines listed in §2 | probed (consultant) |

## 6. Order of operations

Test-only; temp directories only. The developer creates `tests/messaging/harness_wiring/` and edits the parent in one step; changes stay unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5` (a2amx-consultant, harness `claude`); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/messaging/harness_wiring.rs` 796 lines to a 28-line parent plus `harness_wiring/argv.rs` (221), `settings.rs` (187), `settings_errors.rs` (110) and `status_line.rs` (136); 12 tests to 21 (4 removed, 13 added, as §4.2 names them); 75 assert occurrences to 62 (the prompt and error-message loops). `cargo fmt`, clippy and `git diff --cached --check` clean; `cargo test --test messaging` 62 passed. The full suite had one failure, `discord::gateway_backlog::backlog_drains_in_arrival_order` (`gateway close 4004`, `tests/discord/gateway_backlog.rs:417`), in a run that overlapped the tester's cleanup; it passed 15 of 15 alone and 10 of 10 as the whole `discord` binary, and it touches no file of this spec (a timing race in the test, which is pre-existing). CodeScene 586 to 578: the 10 findings of the file cleared; 2 Code Duplication findings added in `status_line.rs` (lines 79 and 93), accepted (the two `wire_plain` + `merged_settings` + one `contains` assert sequences of the project and global tests; a helper for them would be a single-purpose pass-through).

Time: developer round about 24 min; tester round not reported by the tester.

Mutants: tester 20 valid mutants of `src/harness.rs`, 19 killed, 1 survivor (the `--channel` argument of the MCP config dropped), also surviving on the base within this file; it is pinned by `tests/claude_channel.rs` (lines 578 and 663), so no ledger entry. Architect 3 mutants (hook timeout, `--channel` args, `--allowedTools` flag): 2 killed, the `--channel` one survives here as above; source restored by checksum.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the added-test count said 12 and 20 while the list named 13 (architect miss: total not counted) | 13 and 21 |
| Draft review | consultant | `wire_plain` fit 15 base calls, not 11; the calls with the exe literal quote it in asserts (architect miss: count from recall) | 15 listed by line, 9 kept as literals |
| Draft review | consultant | the launch setup of lines 8-11 was assigned to one test but three others depend on it; the separator test had no `cwd`; the invalid-source setup appeared twice | setup copies stated, `Path::new(".")`, two named fixtures, prompt table replaced by `system_prompts` |
| Implementation | developer | `#![allow(clippy::expect_used, clippy::unwrap_used)]` needed on the parent because the fixtures are not tests | accepted; the spec scope names the parent |
| Tester pass | tester | the first report credited `merged_settings` with part of the assert-count drop; corrected by the tester | the loops account for all 13 |
| Architect review | architect | one full-suite failure in an unrelated Discord test | classified as a load flake, see Result |

Change tags: the four-way split, `wire_plain`, `merged_settings`, the prompt and error tables and the status line fixtures: `engineering`. No `cs-driven` change.
