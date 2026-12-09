# Spec 3j37: `tests/attach_model.rs` becomes a test target of topic modules

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j37-2026-12-09`. Location: main checkout, branch `develop`, from the
commit that holds this spec.

Scope (edit): delete `tests/attach_model.rs`; add `tests/attach_model/main.rs`, `geometry.rs`, `input.rs`,
`mouse.rs`, `scroll.rs`, `switching.rs`, `viewer_mode.rs`. Does not touch: `src/`, `Cargo.toml`, `CHANGELOG.md`, any other
test, any older spec, `docs/` (the architect updates `docs/cs-false-positive-candidates.md` row 4 and appends the
review record at acceptance). Pure move: no test changes name, body, order within its new module or assertion. The
public seam is unchanged: `cargo test --test attach_model`.

## 1. Why

`tests/attach_model.rs` is 1,570 lines, past the 1,000-line goal in `AGENTS.md`, and CodeScene scores it 3.93
(`cs check`, 2026-12-09: Low Cohesion, Duplicated Assertion Blocks, Excess Number of Function Arguments at `:22`,
Large Assertion Blocks, Large Method at `:371`, `:448`, `:571`, `:886`, `:1041`, `:1340`). It holds 27 tests for six
different responsibilities of `attach::model::Model`: geometry and status rows, input segmentation, scroll mode,
mouse handling, moving between sessions and the viewer. The repository already organises large test targets as a directory
(`tests/wire/`, `tests/daemon/`, `tests/attach_cli/`), one module per responsibility, with the shared imports and
helpers in `main.rs` and `use super::*;` in each module. This spec does the same, and only that: it is the
precondition for the next specs (3j38 and later), which rename the mutation-named tests (`survivor_*`,
`tester_survivor_*`) and break up the 70 to 212-line tests. Moving first keeps each later diff small, readable and
about one responsibility.

Alternatives rejected: (a) split and decompose in one spec: a 1,500-line move plus a rewrite of the six largest tests
cannot be reviewed as "nothing changed", and the owner and Majel asked for behaviour-preserving, one cohesive change
at a time; (b) leave the file whole and decompose only the large tests: the file stays past 1,000 lines and
cohesion stays low; (c) put the helpers in `tests/common/`: they are specific to the `Model` tests (`test_model`
builds a `ModelConfig`), and `tests/common` is the daemon and PTY fixtures.

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `tests/attach_model.rs` is 1,570 lines with 4 helper functions and 27 `#[test]` functions | `wc -l`, `rg -c 'fn '` gives 31 | read (2026-12-09) |
| No `[[test]]` table or `autotests` setting names the file: Cargo discovers `tests/attach_model.rs`, and would discover `tests/attach_model/main.rs` under the same target name | `Cargo.toml` (`rg -n -e test -e autotests Cargo.toml` shows only the `proptest` dependency) | read |
| Other multi-file targets use `use super::*;` per module and keep imports in `main.rs` | `tests/wire/main.rs`, `tests/wire/frames.rs:1` | read |
| Nothing outside docs refers to `tests/attach_model.rs` by path; the specs name it as history | `rg -n 'attach_model' --glob '!target' .` shows only `docs/` | probed |
| Each helper is used by more than one module after the split, so it stays in `main.rs` | section 3 table | read |

## 3. The split

`tests/attach_model/main.rs` keeps, in this order and with unchanged text: the `use` block of the old file
(lines 1 to 12), the four helpers `visible_viewport`, `test_model`, `summary`, `team_status` (old lines 14 to 103),
then `mod geometry; mod input; mod mouse; mod scroll; mod switching; mod viewer_mode;`. The viewer module is not
called `viewer`: `main.rs` imports `a2amx::viewer` (old line 11), and a `mod viewer;` beside it is E0255 (the name
is defined twice). No other module name collides with an import. Every other module starts with
`use super::*;` and a blank line, then its tests with their `#[test]` attribute, in the old file's relative order.
Test names stay as they are; the `survivor_*` names are the next spec's business.

Old line numbers are those of the commit that holds this spec.

| Module | Tests (old line) | Responsibility |
| --- | --- | --- |
| `geometry.rs` (5) | `viewport_pty_rows_subtracts_status_and_top_rows` (105), `viewport_desired_top_follows_rows_visibility_and_team` (160), `geometry_uses_the_granted_top_not_the_desired_one` (175), `resize_sends_pty_rows` (652), `status_toggle_with_and_without_team_rows` (665) | viewport rows, granted top rows, resize, status line toggling |
| `input.rs` (4) | `step_plain_bytes_forwards_verbatim` (198), `step_detach_command_alone_and_with_leading_bytes` (211), `step_open_picker_then_filter_key_in_same_read` (233), `step_guards_pass_through_segmentation_and_mode_dispatch` (886) | `step` segmentation and mode dispatch |
| `scroll.rs` (3) | `step_scroll_mode_wheel_down_and_quit` (256), `step_wheel_up_with_session_mouse_off_enters_scroll_mode` (295), `survivor_scroll_entry_keeps_parser_while_already_scrolling` (526) | scroll mode entry, wheel and exit |
| `mouse.rs` (6) | `step_session_mouse_pass_through_and_row_shifting` (313), `survivor_shift_uses_granted_top_not_desired_top` (337), `on_output_reemits_mouse_capture_only_after_disable` (697), `mouse_report_and_wheel_branches_are_exact` (1041), `scan_session_mouse_modes_and_picker_update` (1204), `tester_survivor_guards_and_mouse_edge_cases` (1340) | session mouse modes, report handling and row shifting |
| `switching.rs` (8) | `survivor_attached_resets_session_mouse_status_and_granted_top` (371), `survivor_team_regions_cleared_on_attached_and_picker_opened` (448), `next_member_skips_exited_members` (721), `prev_member_moves_backward_and_wraps_to_last` (740), `team_click_column_bounds_are_inclusive` (781), `switch_failed_preserves_team_regions` (814), `picker_footer_shows_on_switch_failed_and_clears_on_next_byte` (845), `select_member_clears_press_and_picker_attach_own_vs_other` (1264) | moving between sessions: team keys and clicks, member selection, picker attach, `switch_failed`, what `attached` resets |
| `viewer_mode.rs` (1) | `viewer_blocks_batches_and_ignores_focus_report_for_idle_clock` (571) | viewer mode |

Total 5 + 4 + 3 + 6 + 8 + 1 = 27. Three tests mix subjects (`step_guards_pass_through_segmentation_and_mode_dispatch`,
`tester_survivor_guards_and_mouse_edge_cases`, `select_member_clears_press_and_picker_attach_own_vs_other`: viewer idle
assertions, scroll, picker); they sit in the module of their dominant subject and 3j38 splits them, so a reviewer
should not flag them here. `main.rs` is the only file with helpers. If a `use` in `main.rs` becomes unused
(rustc `unused_imports`), the developer does not delete it silently: report it. Clippy and the compiler must
otherwise stay silent without any `#[allow]`.

Placement: each module is one responsibility of one type (`Model`), the target keeps its public seam, no module
reaches into another (they share only `main.rs`). `mouse.rs` is the largest (about 545 lines by the old line ranges) and `switching.rs` about 450; both are under 1,000
and one topic each. Belongs here.

## 4. Order of effects

Edit-only; no filesystem side effect beyond the files in section 0. The developer captures the old test list before
moving anything (section 6), moves the tests with a script or an editor (never by retyping), and leaves everything
unstaged. A rejected result leaves nothing to clean up except `target/scratch/3j37-dev/`, which the developer deletes.

## 5. Out of scope

Renaming any test; splitting or shortening the six Large Methods; merging duplicated assertions; the five-argument
`test_model`; the `Primitive` and `String-Heavy` style findings; `tests/attach_cli`; any production change; updating
the historical specs that name `tests/attach_model.rs`; `docs/cs-false-positive-candidates.md` row 4 (the architect
updates its stale `attach_model.rs:1340` anchor at acceptance). Trust boundaries: none crossed (tests only, no input
from outside the repository).

## 6. Acceptance

Run with the memory protocol of section 7. Existing tests pass on the old code and on the new, so there is no red
phase; every test is a contract test.

1. Before moving, the developer saves `cargo test --test attach_model -- --list` to
   `target/scratch/3j37-dev/before.txt`. After, the same command; `sed 's#^[a-z_]*::##'` on the new list sorted
   equals the old list sorted, 27 tests, no duplicates. Judge: tester reruns it.
2. Byte identity: `git show HEAD:tests/attach_model.rs | grep -v '^$' | sort > target/scratch/3j37-dev/old.txt` and
   `cat tests/attach_model/*.rs | grep -v '^$' | sort > target/scratch/3j37-dev/new.txt`; `diff` of the two shows only the six added
   `use super::*;` lines and the six added `mod x;` lines (the old `use` block and the helpers move to `main.rs`
   unchanged, so they cancel out).
   Judge: tester lists the full diff in its report; the architect checks it.
3. `cargo test --test attach_model` passes: 27 passed.
4. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
5. `wc -l tests/attach_model/*.rs`: every file under 1,000 lines. `cs check` of each new file is reported (not a
   gate): the architect records the scores and which findings remain.
6. `git status --short` shows ` D tests/attach_model.rs` and `?? tests/attach_model/` only (plus this spec if
   untracked). Judge: the architect.
7. The tester's mutation pass below.

Mutation pass (tester, scratch snapshot of the tree with the change in two layouts: `old/` from `git archive HEAD`
of the commit holding this spec, `new/` from the checkout; each bounded as in spec 3j35 section 5 as amended by A2:
`cargo test --no-run --test attach_model` under `target/scratch/3j35-guard/memguard.sh 2000 256`, the binary run
directly under `ulimit -v 3145728` and `ulimit -u` current plus 300 with `setsid timeout -k 5 120` and
`--test-threads=2`, serial, nothing re-executes the binary, none of the six is a loop that can fail to terminate).
Each mutant is applied to `src/attach/model.rs` in both layouts; the set of failing test names (module prefix
stripped) must be equal in both and non-empty:

| Id | Mutation in `src/attach/model.rs` |
| --- | --- |
| M1 | `Viewport::pty_rows` (`:40`): delete `.saturating_sub(top)` |
| M2 | `dispatch_mode`, picker arm (`:241`, not the scroll arm at `:248`): `consumed: 1` becomes `consumed: 2` |
| M3 | `wheel_scroll_up` (`:634`, not `wheel_scroll_down` at `:641`): `0..3` becomes `0..2` |
| M4 | `scan_session_mouse` (`:732`): `offset += 1;` becomes `offset += 2;` |
| M5 | `next_member` (`:549`): `(start + offset) % members.len()` becomes `(start + offset + 1) % members.len()` |
| M6 | `forward_or_block` (`:453`): `!is_focus_report(&input)` becomes `is_focus_report(&input)` |

A mutant whose failing set differs between the layouts, or is empty in both, is a finding: record it and classify it
(equivalent, unobservable, no seam, gap) as the verification standard in `AGENTS.md` asks. What the spec does not say
is also probed: the tester states whether a test could have been moved into the wrong module without any check
failing (answer: yes, module placement is a judgement, so the architect and the consultant read section 3's table
against each test's body).

## 7. Memory and process safety

The wire spec's freezes came from mutants that looped without consuming input. This spec runs no daemon, no PTY and
no loop mutant, but every cargo run still goes through `target/scratch/3j35-guard/memguard.sh 2000 256 <log> -- env
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 timeout -k 10 900 cargo ...`, one at a time.
The developer runs only `cargo test --test attach_model`, clippy and fmt; the architect runs the full suite under the
same guard before the commit. Scratch lives under `target/scratch/3j37-*`, and whoever creates it deletes it.

## 8. Pre-lock review record

Consultant review (report m_12240, 2026-12-09), all absorbed before the lock:

| # | Finding | Evidence | Resolution |
| --- | --- | --- | --- |
| 1 | A `mod viewer;` beside the kept `use a2amx::viewer;` does not compile (E0255) | consultant probed a four-line rustc reproduction; `tests/attach_model.rs:11` | module renamed `viewer_mode`; section 3 states the collision |
| 2 | Mutant M4 (`offset + 4 < len`) is equivalent: `mouse_mode_toggle` needs 8 bytes from the offset | read, `src/attach/model.rs:727,794-808` | M4 is now `offset += 1` becomes `offset += 2` at `:732`, killed by the part-8 assertion in `tester_survivor_guards_and_mouse_edge_cases` |
| 3 | `consumed: 1` and `0..3` occur twice in the file | read, `:241,:248,:634,:641` | every mutant row carries its line anchor |
| 4 | `old.txt` and `new.txt` would land in the repository root and break the `git status` criterion; unstaged deletion is ` D` | read | paths under `target/scratch/3j37-dev/`; status text fixed |
| 5 | Two tests sit in the wrong topic: the picker footer test has no team, and `attached` is not geometry; three tests mix subjects | read from each body | `team.rs` became `switching.rs` (8 tests), geometry has 5; the three mixed tests are named in section 3 and left to 3j38 |
| 6 | `rg` claim written with an escaped pipe | read | `-e test -e autotests` |

The tester's note on M5: `next_member_skips_exited_members` does not itself pin M5's behaviour (the killers are the
assertions at old lines 405-411 and 1277-1285); that belongs to 3j38's naming work.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Six findings (section 8): module name clash (E0255), an equivalent mutant, repeated mutation text, scratch paths, two misplaced tests, rg escaping | all absorbed before the lock | engineering |
| Tester pass | tester | After the last mutant the restore used `cp -p`, keeping an old mtime, and cargo reused the mutant binary: one rerun showed 26 passed, 1 failed | probe artifact, not a code problem; `touch` then rebuild gave 27 of 27; every mutant build log shows `Compiling a2amx`, so no mutant result used a stale binary | engineering |
| Implementation | developer | `cargo fmt --check` wanted five trailing blank lines removed at module ends | removed mechanically; blank lines are outside the byte-identity check; the tester accounted for them (82 vs 81 blank lines) | engineering |

Tester pass: 27 tests before and after, sorted prefix-stripped lists equal; 27 function bodies compared by extracted text, no difference; sorted-line diff exactly six `mod` and six `use super::*;` lines added and none removed; six mutants (M1 `pty_rows`, M2 picker `consumed`, M3 wheel up, M4 scan stride, M5 `next_member`, M6 `forward_or_block`) each killed with equal non-empty failing-test sets on the old and the new layout, no survivor; builds 77 to 87 s, lowest available memory 3534 MB, no guard kill. Architect: `cargo test --test attach_model` 27 passed, clippy `-D warnings`, fmt clean (the full suite runs in the pre-push Sonar gate under the memory guard), the same sort/diff and per-module counts reproduced, `git status --short` showed only the assigned paths. CodeScene scores of the new files: geometry 10.00, scroll 10.00, main 9.68, viewer_mode 9.57, input 9.25, switching 7.89, mouse 7.68 (was 3.93 for the whole file); remaining findings are the Large Methods (`input.rs:62` 136 lines, `mouse.rs:86` 146, `mouse.rs:309` 212, `switching.rs:4` 70, `switching.rs:81` 72, `viewer_mode.rs:4` 76), Large Assertion Blocks and Duplicated Assertion Blocks in `switching.rs` and `mouse.rs`, and the five-argument `test_model` in `main.rs`; all are 3j38 work. Design read: every module is one responsibility of `Model`; the three mixed-subject tests are named as such and left for 3j38; the move made the code easier to find, not only to score: engineering, not cs-driven.

