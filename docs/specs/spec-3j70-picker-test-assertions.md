# Spec 3j70: picker tests split by what they test and name their repeated assertions

## 0. Status

LOCKED. Context id `a2amx-picker-tests-3j70-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `c912573`. Test-only (no `src/` change).

Scope (may be edited): `tests/picker.rs` (deleted) and the new `tests/picker/main.rs`, `tests/picker/parser.rs`, `tests/picker/view.rs`, `tests/picker/scroll.rs`.
Does not touch: `src/`, `tests/prop_picker.rs`, `tests/attach_cli/` (its `picker.rs` is a different file), `tests/common/`, `docs/verification-debt.md` (the architect records any survivor), CodeScene config.

## 1. Why

CodeScene findings at `c912573` (baseline `target/scratch/base-NEXT`, 681 total) in `tests/picker.rs` (819 lines, 32 tests, all pure: `a2amx::picker` parser, scroll and view model, no daemon, no files): 14 findings. Large Assertion Blocks at lines 57, 152, 252, 354, 486, 529, 573, 765, 781, 796 and 805 (11 findings, one per function), Excess Number of Function Arguments at 179 (`picker_entry`, 6), Duplicated Assertion Blocks (line 1) and Low Cohesion (line 1).

Read in the file:
- The file holds three groups of tests that share nothing but the `use` line: the key parser (14 tests, `PickerParser`), the pure scroll and target arithmetic (2 tests, `scroll_into_view`, `target`) and the view model (16 tests, `PickerView`, with its own fixture `picker_fixture` and `picker_entry`). Low Cohesion is the file saying so; `tests/attach_model/` already splits the same way (`main.rs` plus one file per subject).
- Large Assertion Blocks counts runs of 4 or more consecutive assertion statements in one function, not literal lines (blank lines do not break a run; the consultant matched the block counts in `findings.tsv` to the runs of all 11 flagged functions and checked that the two longest-literal tests, at 223 and 719, hold fewer than 4 asserts and are not flagged). Shrinking the `Line` literals therefore clears nothing; folding adjacent assertions does. The 49 literals (31 `Line::Header { key, text }` and 18 `Line::Session { id }` constructions, 4 lines per header after rustfmt; the match patterns at 306-307 stay) are replaced by two builders for readability only, not to clear a finding.
- The parser tests at 57, 152 and 486 are runs of `assert_eq!(parser.feed(<bytes>, <alone>), <actions>)` against one stateful parser: ordered steps, which must stay ordered. Each becomes one `assert_feeds` call (two where `set_filter_mode` splits the test).
- The view tests at 765, 796 and 805 repeat the pair "`selected_line()` is `x`, `selected_session()` is `y`" next to a `lines()` assertion; folding the pair into one `assert_selection` call brings each run under 4. Expected to remain after that: 252 (two runs of 6 with no adjacent pair), 354 (5 asserts at 384-388), 573 (9) and 781 (8: it asserts `selected_line` only, never `selected_session`). The test at 529 is four behaviors under one name with a 16-statement run: AGENTS.md asks for a named test per behavior, so it is split in section 2.4.

Alternatives rejected: a table-driven loop over `(bytes, alone, expected)` that builds a fresh parser per row (the steps depend on the state the earlier ones left, e.g. the pending `ESC [` of lines 492-503); rendering `Line`s to strings for the view assertions (it would drop the `key` pin, `Some("alpha")` against `None` for the no-team header); an `entry(id, name)` plus struct-update call sites for `picker_entry` (it makes the 16 fixture rows longer and no easier to read: the helper's six arguments are the six fields of `PickerEntry`); merging tests (each test keeps its name and its pin).

## 2. Target shape

### 2.1 `tests/picker/main.rs`

Three module declarations: `mod parser; mod scroll; mod view;`. No helpers. Each file starts with its own `use a2amx::picker::{..}` of only what it names (the `use` of `tests/picker.rs` lines 1-4 splits across the files).

### 2.2 `tests/picker/scroll.rs` (2 tests)

`scroll_into_view_uses_the_smallest_visible_window` (lines 6-27) and `target_clamps_moves_pages_and_absolute_keys` (lines 115-143), moved unchanged.

### 2.3 `tests/picker/parser.rs` (15 tests)

The 14 parser tests (lines 29-113, 145-177, 485-526, 813-819) moved in their file order, names unchanged, plus one new test and one helper.

`#[track_caller] assert_feeds(parser: &mut PickerParser, steps: &[(&[u8], bool, Vec<PickerAction>)])`: for each step, `assert_eq!(parser.feed(bytes, alone), expected, "step {i}: bytes={bytes:?}")`. It is the ordered form of the old `assert_eq!(parser.feed(..), ..)` runs; the parser is the caller's so state carries across steps and across calls. Call sites write `(b"\x1b[A", false, vec![PickerAction::Move(-1)])` and `(b"\x1b[9~", false, vec![])`; the byte string literals coerce to `&[u8]` at the tuple field, so no `.as_slice()` (the developer's first build settles the inference; the helper's signature may change to make it compile, the call-site shape not).
- `parser_preserves_existing_keys_and_recovers_from_unknown_sequences` (57): one `assert_feeds` call; the `assert!(..is_empty())` at 63 becomes the step `(b"\x1b[9~", false, vec![])`.
- `parser_maps_fold_filter_and_filter_text_keys` (152): one call for the normal-mode steps (154-161); the `for byte in *b"qjkhl/x "` loop stays; one call for the filter-mode steps after the loop (167-172); one for the two steps after `set_filter_mode(false)` (175-176). The `set_filter_mode` calls stay between the calls.
- `parser_handles_split_escape_restart_and_escape_alone_reset` (486): one call for lines 488-519 (every step is `feed(bytes, alone) == expected`); the `set_filter_mode(true)` at 521 and its `assert_eq!` at 522-525 stay as written.
The shorter parser tests (68-113, 146, 814) keep their single `assert_eq!` (not flagged).

New test `parser_drops_the_keys_next_to_the_mapped_keys` (the neighbor class, in one named test, per the 3j69 lesson that a per-value pin leaves the class open): with a fresh `PickerParser` in normal mode, each of `\n`, `H`, `J`, `K`, `L`, `Q`, `Z` fed alone returns no action; each of the unknown tilde sequences `\x1b[2~`, `\x1b[3~`, `\x1b[7~`, `\x1b[8~` returns no action and the next `j` returns `Move(1)` (the sequence is dropped whole, not left pending). Expected values read from `plain_key` and `escape_action` (`src/picker.rs:88-122`): only the explicit arms map; anything else is `None`. It is the one new behavior pin of this spec; the far values of the classes (any other byte or sequence) stay the ceiling recorded in `docs/verification-debt.md` (no seam: the key tables are `match` arms, exhaustive pins would need a table seam).

### 2.4 `tests/picker/view.rs` (18 tests)

The 16 view tests (lines 222-483, 528-679, 718-811) and the helpers, test names unchanged except the one split below:
1. `picker_entry` and `picker_fixture` moved unchanged. `picker_entry` keeps its six arguments (they are the six fields of `PickerEntry`); the Excess Number of Function Arguments finding is expected to remain, reported and judged by the architect, never contorted.
2. `header(key: Option<&str>, text: &str) -> Line` and `session(id: &str) -> Line`: build `Line::Header { key: key.map(str::to_owned), text: text.to_owned() }` and `Line::Session { id: id.to_owned() }`. They replace every one of the 49 literals, so each expected `lines()` reads `vec![header(Some("alpha"), ".."), session("s2"), ..]`. Readability, not a finding.
3. `#[track_caller] assert_selection(view: &PickerView, line: Option<usize>, session: Option<&str>)`: asserts `view.selected_line() == line` and `view.selected_session() == session`. Used wherever the old code asserted the two back to back (247-248, 540-541, 561-562, 586-587, 640-641, 686-687, 710-711, 714-715, 770-771, 777-778, 800-801, 809-810; the developer finds any other adjacent pair).
4. `refilter_empty_selection_with_lines` (781-793) is unchanged: it asserts `selected_line` only (788, 791), never `selected_session`, so there is no pair to fold and no assertion is added. Its finding is expected to remain and is judged. The two tests at 796 and 805 use `assert_selection(&view, None, None)` for their last two asserts.
5. `picker_view_apply_guards_empty_selection_filter_mode_and_header_select` (528-570) is four behaviors under one name (lines 530-542 an empty view, 544-549 filter keys outside filter mode, 551-555 `StartFilter` then `Backspace` on an empty query, 557-569 typed text, `Home` onto a header, `Select` on a header, a second `StartFilter`). It is split into three tests, each with a fresh view, each keeping its assertions and expected values unchanged: (a) `picker_view_with_no_entries_ignores_every_action` (530-542); (b) `picker_view_ignores_filter_keys_outside_filter_mode_and_backspace_on_an_empty_query` (544-555, as one body: the first `StartFilter` at 551 stays inside it); (c) `picker_view_filter_text_selects_a_header_that_select_cannot_open_and_start_filter_clears_the_query` (557-569), which starts with a fresh `PickerView::new(picker_fixture(), "s1")` and one `assert_eq!(view.apply(PickerAction::StartFilter, 5), None)` so it reaches the state line 551 left (filter mode on, empty query, `s1` selected); its other lines are 557-569 as written. The developer may choose shorter names that still say what each pins; the old name disappears. A run of 4 or more assertions in (b) or (c) may remain; it is judged, not contorted.

### 2.5 Test names and count

`cargo test --test picker -- --list` lists 35 tests after (32 before): the 31 unchanged names (the last path segment), the 3 split tests replacing the old 529 name, and the new neighbors test. Every module prefix is new (`parser::`, `scroll::`, `view::`). No assertion is dropped, weakened or reordered inside a test, except that the 529 split moves them into three tests; no input byte, entry or constant changes.

## 3. Out of scope

`src/picker.rs`; `tests/prop_picker.rs`; the property tests; any new test other than the one neighbors test of section 2.3 and the three split tests of section 2.4, and any behavior change; the `picker_entry` signature; merging the small parser tests; splitting `view.rs` further (a later spec may, if the scan asks).

## 4. Acceptance

Developer, re-run by the architect: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `git diff --check`; `cargo test --test picker` (35 pass; 31 of them are the old tests unchanged in name); full `cargo test` (rerun once for the known flake `attach_session::client_file_prefix_reaches_attached_session`). Before the architect stages anything, `git status --short` shows only ` D tests/picker.rs` and `?? tests/picker/` (the developer's check; after `git add` the status reads `D ` and `A `).

Name parity (tester and architect): the `fn` names after `#[test]` in `git show c912573:tests/picker.rs` (32 names) against the last path segment of `cargo test --test picker -- --list` (the `parser::`, `scroll::` and `view::` prefix and the `: test` suffix stripped): the sets differ only by the one removed name (529) and the four added names (three split tests, the neighbors test).

CodeScene (architect): `git add -A tests/picker.rs tests/picker`, `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out target/scratch/3j70-cand --index`, then `compare target/scratch/base-NEXT target/scratch/3j70-cand`. `compare` keys findings by path and rule, so every finding that remains after the move is listed as "added" under `tests/picker/*.rs` and the old path shows only removals. The architect therefore matches findings by hand, rule plus function: "added" means a rule and function pair the base file did not have. Expected: the total falls; no new rule and function pair; the Large Assertion Blocks at 57, 152, 486, 765, 796 and 805 cleared (the architect confirms; 252, 354, 573 and 781 are expected to remain and are judged one by one); Low Cohesion cleared or judged; Duplicated Assertion Blocks cleared or named and judged; the `picker_entry` finding reported either way.

Mutation (tester, scratch snapshot, in-process tests, no daemon, no path that re-executes the binary; all mutants isolated): production mutants of `src/picker.rs` for each behavior the 35 tests pin, each naming its killing test and, for any survivor, rerun on `c912573` to say whether it is pre-existing (a pre-existing gap is closed in this candidate as a numbered amendment, not deferred): `Home`/`End`/`Page` key sequences swapped or dropped (CSI `H`, `F`, `1~`, `4~`, `5~`, `6~`, SS3 `OH`, `OF`), and the arrow sequences (CSI and SS3 `A`/`B`, SS3 `OC`/`OD`); the normal-mode keys `j`, `k`, `q`, space, `/`, `\r`; the escape state machine the three rewritten tests pin (`src/picker.rs:46-85`): the `[` and `O` introducers (line 50), the pending-length bound at line 81 (`> 3` against `>= 3` and `> 4`), the ESC restart, an alone ESC clearing a pending sequence (line 35); the neighbor classes on both sides, which the new neighbors test pins: `\n` and uppercase `H`/`J`/`K`/`L`/`Q` mapped in normal mode, `[2~`, `[3~`, `[7~`, `[8~` mapped, and in filter mode the arrow sequences `ESC [ C`/`D` (only `ESC [ A` is pinned there at present); a survivor in the far class (any other byte) is classified no seam and goes to the architect for `docs/verification-debt.md`; `h`/`l` and `ESC [ D`/`C` fold and unfold; filter mode keeping `q`/`j`/`k` as text; backspace `0x08` versus `0x7f`; `scroll_into_view` and `target` arithmetic (the clamp of a stale selection, the `height == 0` page); header text counts (`working`, `busy`, `exited`, `held`, `private`, no `unknown`); a section that starts folded or open by fleet size; the filter matching the team name case-insensitively; `replace` keeping the folds and falling back by header; `reconcile_empty` clamping. Helper mutants classified: `assert_feeds` ignoring the `alone` flag, the expected actions or the order; `assert_selection` ignoring the line or the session; `header` dropping or swapping `key`; `session` ignoring the id. A helper mutant that survives because no test shows a mismatch is test-code, not a gap.

## 5. Claims table

| Claim | Where | Verified |
| --- | --- | --- |
| `tests/picker.rs` has 819 lines and 32 tests | `cargo test --test picker -- --list`, `wc -l` | probed |
| 14 findings in `tests/picker.rs` at `c912573`: 11 Large Assertion Blocks, 1 each of Excess Number of Function Arguments, Duplicated Assertion Blocks, Low Cohesion | `target/scratch/base-NEXT/findings.tsv` | read |
| 49 `Line` literals: 31 `Line::Header {` and 18 `Line::Session { id` constructions; the two `match` patterns at 306-307 (`Line::Header { text, .. }`, `Line::Session { .. }`) are not literals and stay as written | `grep -n "Line::Header\|Line::Session" tests/picker.rs` (32 and 19 hits, minus the two patterns) | probed |
| Large Assertion Blocks counts runs of 4 or more consecutive assertions; blank lines do not break a run | consultant's match of the block counts in `findings.tsv` (152=2, 252=2, 529=3, 765=2) to the runs | read by the consultant, matched by the architect against line 529-569 |
| `refilter_empty_selection_with_lines` asserts `selected_line` only | `tests/picker.rs:781-793` | read by the consultant |
| `plain_key` and `escape_action` map only the arms listed; `\n`, uppercase letters and `[2~`/`[3~`/`[7~`/`[8~` fall to `None`, and an unmapped CSI tilde sequence is cleared at the fourth byte | `src/picker.rs:76-122` (walked through `feed_byte` and `finish_sequence`) | read |
| `compare` keys by path and rule, "added" when the candidate count exceeds the base | `scripts/codescene-count.sh:380-383` | read |
| 14 parser tests, 2 scroll/target tests, 16 view tests, none sharing a helper across groups | `tests/picker.rs` (full read) | read |
| `Line`, `Outcome`, `PickerEntry` derive `Debug, Clone, PartialEq, Eq`; `PickerAction` is `Copy`; `PickerParser: Default` | `src/picker.rs:2,19,188,198,204` | read |
| `picker_entry` is called with the six `PickerEntry` fields; no other caller | `tests/picker.rs` (grep) | read |
| No script, workflow, semgrep rule, `Cargo.toml` or `sonar-project.properties` names `tests/picker.rs`; the only mentions are the historical specs 3t, 3u and 3ag | `grep` over `docs scripts .github .semgrep Cargo.toml sonar-project.properties` | probed |
| `tests/attach_cli/main.rs:405 mod picker;` is `tests/attach_cli/picker.rs`, unrelated | `grep` | probed |
| A directory test target `tests/picker/main.rs` keeps the target name `picker` (as `tests/attach_model/main.rs` does) | `tests/attach_model/` layout | read |

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5 (draft review only); developer Gemini 4 Hydrogen (Medium), no advisor; tester gpt-5.6-luna (its first BLOCKED message names gpt-6.1-terra; the report names gpt-5.6-luna).

BLOCKED/amend cycles: 0 spec BLOCKED and 0 amendments. The tester stopped twice on its process bound (the AGENTS.md "plus 300" wording against a hard limit of 315); the architect adjudicated both times to the owner-approved real-limit rule, with no spec change.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Section 1 said the 49 `Line` literals drive the Large Assertion Blocks findings. The finding counts runs of 4 or more consecutive assertions; the builders clear none (the architect had not read the run counts before writing the cause) | Section 1 rewritten; the builders kept for readability only |
| Draft review | consultant | Section 2.4 item 4 had a selection pair to fold in `refilter_empty_selection_with_lines`; it asserts `selected_line` only | The helper left unchanged; its finding judged |
| Draft review | consultant | The acceptance said "no finding added" although `compare` keys by path and rule and shows every moved finding as added | Matching by hand, rule plus function |
| Draft review | consultant | Test 486 and 152 are several calls split by `set_filter_mode`, not one list; the literal count was 31, not 49 in total | Spelled out; the 49 corrected (31 header, 18 session) |
| Draft review | consultant | The mutation plan named nothing for the escape state machine or the neighbor classes; the name-parity command and the staging status were wrong | Plan extended, one neighbors test added, command and status rewritten |
| Pre-lock edit | architect | The first split of test 529 was written from recall; the body shows the third group needs the filter state of the second | Read the body; the split states how test (c) reaches that state |
| Implementation | architect | The third split test's name was over 100 characters, so rustfmt moved the brace to its own line | Renamed by the architect (name only) |
| Tester pass | tester | Refused to start: AGENTS.md "plus 300" is 325, over the hard limit 315; the ASSIGN said not to assume a number. Its advisor raised it again later and it stopped a partial run | Adjudicated twice to the soft-limit rule (soft 277, applied 270, headroom 7); the owner proposal for the wording is with Majel |
| Tester pass | tester | The first harness regexes did not match `src/picker.rs`; recreated artifacts carried INVALID_NO_MUTATION rows, and two survivors were discarded on a harness doubt | The harness asserts that the mutation changed the source; the architect required both to be rerun; the accepted statuses come from the valid run and direct reruns |
| Tester pass | tester | The report said a fold mutant (`named <= 2`) survived the legacy 3-team test and was killed by a "candidate split test". The killing test is unchanged from `c912573` (`tests/picker.rs:299`): the mutant is killed in both trees, no gap | Corrected by the architect (m_13353); no debt |
| Architect review | architect | The 529 split did not clear its finding: it is now two functions with Large Assertion Blocks (281 and 297) | Recorded and judged: four behaviors under one name is the engineering reason; the runs are state checks of one behavior |

Surviving mutants: one equivalent (`scroll_into_view`, `total <= height` against `<`: the equal-total path reaches the same offset; the legacy file survives the same way). One ceiling goes to `docs/verification-debt.md`: the far classes of the key tables (no seam). The helper mutants (`assert_feeds` alone, expected and order; `assert_selection` line and session; `header` key; `session` id) were all killed.

Final checks (architect, final tree): fmt, clippy and `git diff --check` clean; four architect mutants on a checkout copy restored by checksum (`\n` mapped to Select; `> 3` to `>= 3`; `named <= 2` to `< 2`; the alone-ESC clear removed) all killed by the named tests; `cargo test --test picker` 35 pass with 31 old names unchanged, 1 removed, 4 added; full `cargo test` rc 0 (75 suites, 2089 passed, 0 failed, 3 ignored, no flake).

CodeScene (`--index` scan against the 681 baseline): total 681 to 675, tests 629 to 623. `tests/picker.rs` 14 findings gone: Low Cohesion cleared, and 6 of the 11 Large Assertion Blocks cleared (the tests at 57, 152, 486, 765, 796 and 805; the other five remain, 529 as two flagged tests). New under `tests/picker/view.rs`: Duplicated Assertion Blocks 1 (was 1 in the old file), Excess Number of Function Arguments 1 (`picker_entry`, six arguments, the six fields of `PickerEntry`; left as specified), Large Assertion Blocks 6 (the old 252, 354, 573, 781 and the two halves of 529). None of these rule and function pairs is new apart from the 529 halves.

Change tags: `engineering` for the three-way split (Low Cohesion cleared; the groups share no helper), `assert_feeds`, `assert_selection`, `header` and `session` (each removes a repeated pin or a repeated 4-line literal), the 529 split and the neighbors test (a named test per behavior; the neighbor class the 3j69 tester found); no `cs-driven` change.
