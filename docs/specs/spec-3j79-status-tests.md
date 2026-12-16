# Spec 3j79: status bar tests split by what they pin, repeated render and assert shapes get names

## 0. Status

LOCKED. Context `a2amx-status-tests-3j79-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `3570554`. Test-only.

Scope (may be edited): `tests/status.rs` (deleted: the binary moves to `tests/status/main.rs`); new `tests/status/main.rs`, `tests/status/remote.rs`, `tests/status/bar_details.rs`, `tests/status/hold.rs`, `tests/status/styling_and_edges.rs`, `tests/status/team_line.rs`.
Does not touch: `src/`, `tests/common/` (including `status_layout.rs`), `tests/status_layout.rs` (the other binary that includes the same helper file), every other test file, `docs/specs/*` of earlier specs (they name `tests/status.rs` as history).

## 1. Why

`tests/status.rs` (644 lines, 25 tests) has 11 CodeScene findings at base `target/scratch/base-3j78` (604 total): Low Cohesion and Duplicated Assertion Blocks (file), 9 Large Assertion Blocks (lines 17, 83, 109 (2 blocks), 338 (3), 397 (2), 532, 548, 561, 634). It mixes five concerns: the remote cell, the bar's details and their drop order, holds, exact bytes and robustness, and the team line. `status::render(&status::StatusBar::new(name, Some(&info), 2), cols, 24)` is written 25 times (14 with `Some(&info)` or `Some(&status)` and prefix 2, 2 with a variable prefix at lines 469 and 477, 9 with no info); `String::from_utf8(..).expect("utf8 status")` 4 times; `remote_status_drops_pending_before_remote_cell` (line 129) repeats lines 120–125 of the test above it (width 64, `remote on` present, `1 pending` absent).

Lessons carried from 3j74 to 3j78: a split cannot clear a finding that comes from a fixture the parent keeps; exact-byte worked examples are contracts and may legitimately stay Large Assertion Blocks, recorded and not contorted; do not grow a test by adding a row, do split one that pins several contracts into named tests.

Alternatives rejected: move the new helpers into `tests/common/status_layout.rs` (also compiled into `tests/status_layout.rs`, which has no use for them, and it is out of scope); fold the exact-byte worked examples into a table (each is a distinct contract with its own name).

## 2. Target shape

`tests/status/main.rs` (Cargo auto-discovers `tests/<name>/main.rs` as the `status` target, as `tests/slack/main.rs` does; `tests/status.rs` must be deleted first or Cargo reports an ambiguous target). It holds: `#[path = "../common/status_layout.rs"] mod status_layout_helpers;`, the imports the children share, `PRE`, `BAR`, `POST`, `styled_bar`, `mod bar_details; mod styling_and_edges; mod hold; mod remote; mod team_line;` and one shared helper:
- `fn bar_bytes(name: &str, info: &StatusInfo, cols: u16) -> Vec<u8>` = `status::render(&status::StatusBar::new(name, Some(info), 2), cols, 24)`. Replaces the 14 copies with prefix 2 and an info (the 9 `None` calls keep `StatusBar::new(name, None, ..)`; the two with a variable prefix at lines 469 and 477 stay as they are).

| Module | Tests (base `#[test]` lines) | Count |
| --- | --- | --- |
| `remote.rs` | remote cell and its priority: 16, 34, 82, 108 | 4 |
| `bar_details.rs` | details of the bar: 137, 149, 163, 180, 293, 337 | 6 |
| `hold.rs` | holds and the release hint: 230, 260, 282, 459 | 4 |
| `styling_and_edges.rs` | escape bytes of the bar and layout edge cases: 396 (split in three, below), 488, 496, 515, 531 | 7 |
| `team_line.rs` | team rule and team line: 360, 547, 560, `team_line_text` (589), 600, 633 | 5 |

Test 128 `remote_status_drops_pending_before_remote_cell` is removed: its two asserts are in the `minus_one` block of the test at 108 (width 64: `remote on` present, `1 pending` absent, plus more), so no observable behavior leaves the suite (checked, §5). Test count: 25 to 26 (128 goes, the 396 test is replaced by three). `cargo test --test status -- --list` prints each test with its module path after the move, so the comparison strips the `<module>::` prefix: the lists differ by exactly two removed names (`remote_status_drops_pending_before_remote_cell`, `styled_bar_bytes_restore_cursor_and_foreground`) and three added names (below).

Rewrites (each pins the same behavior, stated once):
- `remote_status_exact_fit_drops_pending_at_width_minus_one`: the 11 asserts become two inline loops over the part lists (`for part in [..] { assert!(text.contains(part), "{part:?} missing: {text:?}") }`): width 65 six parts present (`a@h`, `[confined]`, `remote on`, `1 pending`, `HELD human_draft`, `· ^B r`); width 64 four present (`[confined]`, `remote on`, `HELD human_draft`, `· ^B r`) and `1 pending` absent as its own assert. Exactly the base asserts, `a@h` at width 64 is not added.
- `remote_status_renders_active_gateway_cell`, `remote_status_cells_have_locked_text_colors_and_priority`, `confined_status_shows_dim_confined_tag`, `auto_confined_status_shows_mode_tag`: render through `bar_bytes`. The first keeps its JSON payload.
- `remote_status_shrinks_before_confined_after_hint_and_pending`: the three `(2..=120).any(..)` asserts go through one closure local to the test, `let some_width = |why: &str, matches: &dyn Fn(&str) -> bool| assert!((2..=120).any(|cols| matches(&bar_text("agent-plan", &status, cols))), "{why}")` (three callers, no module-level helper).
- `activity_dot_states_cover_starting_resetting_and_precedence` (337): the first two cases (starting, resetting) become a table of `(starting, color, visible prefix)` driven through `bar_bytes` and `visible` (`contains(color)` and `starts_with(prefix)` as at base); the waiting case keeps its own `contains` and its exact `assert_eq!` on the padded string after the loop, not weakened to `starts_with`.
- `styled_bar_bytes_restore_cursor_and_foreground` (396) becomes three named tests in `styling_and_edges.rs`: `a_bar_with_no_info_is_the_bold_name_and_padding` (B1), `a_working_session_and_a_held_one_are_exact_bytes` (B2, B3), `activity_dot_and_quota_spans_restore_the_foreground` (B4: the two loops).
- The exact-byte worked examples keep their asserts as written, not folded into tables (each pins its own contract): `separator_reserves_a_row_only_above_three_rows` (531), `team_rule_draws_clears_and_skips_narrow_terminals` (547), `team_line_matches_the_locked_worked_example`, `team_line_clears_empty_members_and_rejects_narrow_columns`, `confined_status_shows_dim_confined_tag` and its auto twin.

No assert is removed or loosened except the duplicate test above; the `.expect("utf8 status")` calls stay where a test needs a `String`.

## 3. Out of scope and expected stays

`src/`; `tests/common/*`; `tests/status_layout.rs`; renaming any other test; adding behaviors.

CodeScene findings the architect expects to stay, recorded as accepted: Large Assertion Blocks on the exact-byte contracts when the probe still reports them: `remote_status_renders_active_gateway_cell` (line 17, two long-literal asserts untouched by the move), `separator_reserves_a_row_only_above_three_rows`, `team_rule_draws_clears_and_skips_narrow_terminals`, `team_line_matches_the_locked_worked_example`, `team_line_clears_empty_members_and_rejects_narrow_columns`, and any remaining B1 to B3 assert group: they are byte-exact worked examples, not code that gets clearer when split. Duplicated Assertion Blocks likely moves to `bar_details.rs` with the pair `confined_status_shows_dim_confined_tag` and `auto_confined_status_shows_mode_tag` (same shape apart from one field, two named tag contracts); not merged into a table. The developer runs `CS_DISABLE_VERSION_CHECK=1 cs check --file-name <path> < <path>` for every new file, reports every finding left, and adds no helper to clear one.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test status`: 26 passed, 0 failed. Full `cargo test --no-fail-fast` passes with the tester idle; save its log.
3. `--list` comparison as in §2 (module prefix stripped; two names removed, three added). `tests/status.rs` is gone; `cargo test --test status_layout` still runs (its tests unchanged).
4. `wc -l` of every new file under 1,000.
5. The architect stages everything (new files and the deletion), then runs `scripts/codescene-count.sh scan --index` and `compare` against `target/scratch/base-3j78`: `tests/status.rs` findings cleared except §3, each new file's findings listed, none added beyond §3.
6. Every `assert*` of the base appears in the result, in its test, in a table row or in a part loop, except the two of the removed duplicate; no assert is added.
7. Tester mutation pass in a scratch snapshot (AGENTS.md bounds, no ulimit command), on `src/status.rs`: the remote cell texts and colors and their priority, shrink order, exact fit at width 65 versus 64, confined tags, sanitized role and team, detail drop order, quota boundary 15 versus 16 and `limit`, activity dots and precedence, starting, held hides activity, release hint prefix range and each releasable reason, name clipping at character boundaries, control character replacement, tiny terminals, separator rows, team rule, team line dots, worked example bytes and regions, name truncation at 16 and 17 characters, overflow keeps the current member and shows `+2`.

## 5. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `tests/status.rs` has 25 tests | `cargo test --test status -- --list` | probed |
| the render call is written 25 times: 14 with `Some(&info)` or `Some(&status)` and prefix 2, 2 with a variable prefix (469, 477), 9 with `None`; `.expect("utf8 status")` 4 times | `rg -c "status::render\(" tests/status.rs` (25), a count of the `Some(&info), 2` and `Some(&status), 2` calls (14), `rg -n expect` (4) | probed (consultant and architect) |
| tests 108 and 128 overlap: the 128 asserts (width 64, `remote on` present, `1 pending` absent) are lines 122 and 125 of the `minus_one` block, which has 4 present asserts and 1 absent | `tests/status.rs:120–125, 129–135` | read (consultant and architect) |
| `docs/cs-false-positive-candidates.md:20` names `tests/status` as a directory-or-file prefix; nothing in scripts or CI names `tests/status.rs` | `rg` over the repo minus docs/specs | probed (consultant) |
| `tests/status_layout.rs` also includes `common/status_layout.rs`; nothing else does | `rg status_layout tests src Cargo.toml` | probed |
| only earlier spec documents name `tests/status.rs`; no script or workflow names `--test status` | `rg -- "--test status\b"` found nothing | probed |
| Cargo auto-discovers `tests/<dir>/main.rs` as target `<dir>`; the repo already does this (`tests/slack/main.rs`) | `tests/slack/main.rs`; `cargo test --test slack` | read |
| the helper file's signatures `info`, `visible`, `team_member`, `bar_text`, `full_remote_status`, `region` | `tests/common/status_layout.rs` | read (81 lines) |
| findings of the file at base | `target/scratch/base-3j78/findings.tsv` | read (11 rows) |

## 6. Order of operations

Test-only; no file system or authorization effect. The developer deletes `tests/status.rs` and creates `tests/status/` before building (Cargo cannot hold both). Changes stay unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant Claude (a2amx-consultant, harness `claude`; its report does not state the model id); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/status.rs` (644 lines, 25 tests) became `tests/status/main.rs` (25 lines) plus `remote`, `bar_details`, `hold`, `styling_and_edges`, `team_line` (105, 152, 90, 129, 136 lines); 26 tests (the duplicate `remote_status_drops_pending_before_remote_cell` removed, the 396 test split in three). CodeScene 604 to 595: all 9 Large Assertion Blocks, the Low Cohesion and the file's Duplicated Assertion Blocks of `tests/status.rs` cleared; the Duplicated Assertion Blocks moved to two files (`styling_and_edges.rs` and `team_line.rs`, score 9.68 each), where the repeated shape is two `assert_eq!` of exact `styled_bar` bytes: recorded as accepted, each is a distinct worked example (§3 expected the move to `bar_details.rs`; it went to these two). Full suite 2133 passed, 0 failed, 3 ignored.

Time: developer round about 23 min, tester round about 15 min.

Mutants: tester 49 expressions, 39 killed at once, 5 no-effect edits rerun and killed, 5 provisional survivors of which 3 killed after correct targeting, 2 gaps (weekly quota boundary 15, `fit_members` suffix estimate), both present in the base and entered in `docs/verification-debt.md`; developer 4 mutants killed; architect 3 (team name limit 16 to 17, release hint text, ellipsis character) killed by `team_line` and `hold` tests, `src/status/team_line.rs` and `src/status/bar.rs` restored by checksum.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | `--list` after the move shows module-prefixed names, and the 396 split removes a name too, so the stated comparison could not pass | comparison strips the prefix and names two removed, three added |
| Draft review | consultant | the spec said the render call is written 18 times and `.expect("utf8 status")` 5 times; probed 25 (14 helper-shaped, 2 variable-prefix, 9 `None`) and 4 (architect miss: claim from recall) | claims table corrected, 14 replaced |
| Draft review | consultant | width 64 "five present" would have added an `a@h` assert the base does not have (architect miss) | "four present" |
| Draft review | consultant | `assert_parts` had one caller and two byte-example tables were cs-driven, against the Engineering standard (architect miss) | helper dropped, tables dropped, a local closure kept for the three-caller test, more expected stays listed |
| Draft review | consultant | the activity table could not express the waiting case's exact `assert_eq!` | table covers two cases, the waiting case keeps its exact assert |
| Draft review | consultant | `exact_bytes.rs` named for a technique | `styling_and_edges.rs` |
| Lock | architect | my global replace of `exact_bytes` also rewrote a test name, so the locked spec named `a_working_session_and_a_held_one_are_styling_and_edges` (architect miss) | developer built the spec's name; the architect restored `..._are_exact_bytes` in the test and the spec in this commit |
| Tester pass | tester | two gaps, both in the base tests (above) | entered in `docs/verification-debt.md` |

Change tags: the six-module split, `bar_bytes` (14 copies), the local closure, the activity table, the 396 split: `engineering`. No `cs-driven` change.
