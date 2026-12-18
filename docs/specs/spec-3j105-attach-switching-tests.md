# Spec 3j105: attach model switching tests name their team model, share one step assertion and split the two long tests

## 0. Status

LOCKED. Context `a2amx-attach-switching-tests-3j105-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `9fd6d66` (spec 3j104 pushed).

Scope (may edit): `tests/attach_model/switching.rs`, `tests/attach_model/main.rs` (receives `assert_step` and `team_model`), `tests/attach_model/mouse.rs` (loses its private `assert_step`, nothing else). Does not touch: `src/`, any other test file, `docs/`, `tests/common/`.

## 1. Why

`tests/attach_model/switching.rs` (446 lines, 9 tests of `a2amx::attach::model::Model`) has two Large Methods in `target/scratch/base-3j104/findings.tsv`: L4 `survivor_attached_resets_session_mouse_status_and_granted_top` (70 lines, three independent scenarios marked `(a)`, `(b)`, `(c)`) and L81 `survivor_team_regions_cleared_on_attached_and_picker_opened` (72 lines, two scenarios `Part 1` and `Part 2`). Each scenario pins one rule of `Model::attached` or `Model::picker_opened`; a failure names the whole test, and the name says where the test came from (a mutation survivor of an earlier spec), not what it pins (spec 3j38 did the same for `mouse.rs` and left these two `survivor_*` tests as out of scope).

The same file also reports Duplicated Assertion Blocks (L1) and Large Assertion Blocks at L4 (2 blocks), L81 (3), L252, L324 and L400 (1 each). Twenty-nine of its assertions are the same five lines, `assert_eq!(<model>.step(<bytes>, 0, t0), Step { consumed: <bytes.len()>, intents })`, which `tests/attach_model/mouse.rs:3` already names as `assert_step(model, input, intents, t0)` (40 call sites there, one definition). The model setup `test_model(true, 2, false, None, t0)` followed by `on_status(team_status("t", &["s1", "s2"]), t0)` repeats six times in this file.

Alternatives rejected: leaving `assert_step` in `mouse.rs` and writing a second copy (rule: reuse); a `Rig` struct holding model and `t0` (the tests pass `t0` explicitly everywhere in this target, and a struct would change every call); moving the `mouse.rs` team-model repeats to `team_model` in this spec (`mouse.rs` has six more `test_model(true, 2, false, None, t0)` sites and two long tests of its own; a separate spec).

## 2. Target shape

`tests/attach_model/main.rs` gains, after `team_status`:

- `fn assert_step(model: &mut Model, input: &[u8], intents: Vec<Intent>, t0: Instant)`: the function now at `mouse.rs:3-11`, moved unchanged (it calls `model.step(input, 0, t0)` and compares with `Step { consumed: input.len(), intents }`).
- `fn team_model(t0: Instant) -> Model`: `test_model(true, 2, false, None, t0)` then `let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);`, returns the model. The one place that names the two-member team "t" at the default geometry.

`mouse.rs`: delete lines 3-12 (the private `assert_step`, L3-11, and the blank line L12); its 40 call sites and `use super::*` are unchanged.

`switching.rs`:

- Every one of the 29 `assert_eq!(<name>.step(..), Step { consumed: N, intents: .. })` becomes `assert_step(&mut <name>, <input>, <intents>, t0)`. Probed: all 29 use offset `0` and `t0`, and `consumed` equals the input length in every one (a script over the file found 29 matches and no mismatch), so the assertion is the same. No other `.step(` call is changed (7 remain: the two calls inside the `click_at` closure, which compare `.intents` only, the `let next = model.step(b"j", 0, t0)` and four `let _ = ..step(..)` driving calls).
- The six sites that build `test_model(true, 2, false, None, t0)` and immediately call `on_status(team_status("t", &["s1", "s2"]), t0)` use `team_model(t0)`: scenario (b) of the first long test, the two scenarios of the second, `switch_failed_preserves_team_regions`, `select_member_clears_press_and_picker_attach_own_vs_other` and `picker_attach_to_another_session_clears_a_pending_press`. The other sites (different status, geometry or no status) keep `test_model`.
- `survivor_attached_resets_session_mouse_status_and_granted_top` becomes three tests, one per scenario, the `(a)`, `(b)`, `(c)` comments dropped (the name says it):
  - `attached_forgets_the_sessions_mouse_reporting` (scenario (a): session mouse mode on, `attached` to `s2`, the same report is now swallowed),
  - `attached_forgets_the_previous_team_status` (scenario (b): status loaded, member key switches, `attached` to `s1`, the same key now does nothing),
  - `attached_takes_the_new_granted_top_rows` (scenario (c): reattach with `granted_top: 0`, a report on row 1 is forwarded).
- `survivor_team_regions_cleared_on_attached_and_picker_opened` becomes two tests: `attached_clears_the_team_regions` (Part 1) and `picker_opened_clears_the_team_regions` (Part 2, keeps both its comments: why the ESC step is there, "Cancel restores Live without redrawing regions", and why column 17).
- The other seven tests keep their names and bodies (with `assert_step` and `team_model` where listed).

Test count in `switching.rs`: 9 - 2 + 3 + 2 = 12; `rg -c "#\[test\]"` was 9 at base. The suite adds 3 tests.

No production code, helper signature outside the test target, expected literal or input byte changes. Order of statements inside every scenario is unchanged; a scenario's setup is copied into its new test with `let t0 = Instant::now();` first.

Expected CodeScene effect (a prediction to be measured, not a target): both Large Methods and their Large Assertion Blocks rows cleared; the Duplicated Assertion Blocks row may stay (the press and release assertions `assert_step(&mut model, b"\x1b[<0;1;1M", vec![], t0)` repeat across the tests, and 3j103 showed that naming setup does not clear duplication); L252, L324 and L400 Large Assertion Blocks rows may clear or stay; no row may be added against `base-3j104` (a row that appears on a new line number for a rule whose count did not grow is a move, not an addition).

## 3. Claims about existing code

| Claim | Where | Verified how |
| --- | --- | --- |
| `switching.rs` has 9 tests, 29 multi-line `assert_eq!` over `.step(`, 36 `.step(` calls, 11 `test_model(true, 2, false, None, t0)` sites | `rg -c "#\[test\]"`, `rg -U -c 'assert_eq!\(\n\s+\w+\.step\('`, `rg -c "\.step\("` on the file | probed |
| All 29 asserts use `0` and `t0` and `consumed == input.len()` | script (Python regex over the file; bytes literal length, `&[..]` element count) found 29 matches, 0 mismatches | probed |
| `assert_step` in `mouse.rs:3-11` has exactly the signature and body stated; `mouse.rs` has 41 `assert_step(` lines: the definition at L3 and 40 call sites | `sed -n 1,12p tests/attach_model/mouse.rs`, `rg -c "assert_step\(" tests/attach_model/mouse.rs` (41), `rg -n "assert_step\(" tests/attach_model` (41, all in `mouse.rs`) | read, probed |
| Only the historical `docs/specs/spec-3j37-attach-model-tests-split.md:61` (a record, not updated) and `switching.rs` name; no test, script or workflow outside `switching.rs` names `survivor_attached_resets_session_mouse_status_and_granted_top` or `survivor_team_regions_cleared_on_attached_and_picker_opened` | `rg -n "survivor_attached|survivor_team_regions" --glob '!target' .` (no `-r`: that flag is `--replace`) | probed |
| `Model::attached` sets the session, clears `team_regions` and replaces geometry (`adopt`); `Model::picker_opened` clears `team_regions` | `src/attach/model.rs:329-362` | read |
| `Model::attached` calls `adopt`, which sets `in_team`, `granted_top`, `session_mouse = false` and `status = None` (scenarios (c), (a), (b)) | `src/attach/model.rs:352-358, 374-379` | read |
| Findings at base for the file | `rg "attach_model/switching" target/scratch/base-3j104/findings.tsv`: DAB L1; LAB L4 (2), L81 (3), L252, L324, L400; Large Method L4 (70), L81 (72) | probed |
| Spec 3j38 left the two `survivor_*` tests in place | `docs/specs/spec-3j38-*.md` line 86 ("Renaming other tests (the `survivor_*` tests ..."), `git log -- tests/attach_model/switching.rs` | read |

## 4. Mutation plan (tester)

All mutants are isolated: `src/attach/model.rs` is pure state, no process, no `current_exe`, no PTY. Run on a scratch snapshot, base test file and candidate test file, each mutant killed on both or the pin is lost.

M1 `attached` stops clearing `team_regions` (`src/attach/model.rs:355`): killed by `attached_clears_the_team_regions`. M2 `picker_opened` stops clearing (`:337`): `picker_opened_clears_the_team_regions`. M3 `adopt` no longer resets `session_mouse` (`:377`): `attached_forgets_the_sessions_mouse_reporting`. M4 `adopt` no longer drops the team status (`:378`): `attached_forgets_the_previous_team_status`. M5 `adopt` ignores `granted_top` (`:376`): `attached_takes_the_new_granted_top_rows`. M6 team click column bounds, each of the two `<=` at `src/attach/model.rs:714` to `<` in turn: `team_click_column_bounds_are_inclusive`. M7 `switch_failed` clears `team_regions` (insert `self.team_regions.clear();` after `self.adopt(restored);` at `:365`; not `:383`, that is `draw_status`): `switch_failed_preserves_team_regions`. M8 `next_member` ignores `exited` (`:551`, drop `!members[index].exited`): `next_member_skips_exited_members`. M9 backward selection does not wrap (the `previous` arm `(start + members.len() - offset) % members.len()` at `:546-547` becomes `start.saturating_sub(offset)`): `prev_member_moves_backward_and_wraps_to_last`. M10 `team_model`: change its status to `team_status("t", &["s1", "s3"])` in `main.rs` (a test-helper mutant). Expected: only the two tests whose expected `Switch { to: "s2" }` comes from the status fail (`attached_forgets_the_previous_team_status`, `select_member_clears_press_and_picker_attach_own_vs_other`); the other four users click the picker region, assert empty intents or switch to an `s2` from the `summary()` list, so they survive on base and candidate alike, which is not a lost pin. The tester names each survivor by that reason. The tester says for each mutant which tests fail, base against candidate; a survivor is named equivalent, unobservable, no seam or gap. The mutation plan also asks what the spec does not say: after `assert_step` replaces the `Step` literal, `consumed` is computed from the input; a mutant that makes `step` consume fewer bytes than the input must still fail (M11: `consumed: end - offset` at `src/attach/model.rs:230` becomes `end - offset - 1`).

## 5. Out of scope

`tests/attach_model/mouse.rs` (other than deleting `assert_step`), `tests/attach_model/geometry.rs` (its local `let mut team_model = test_model(..)` at L112 shadows the new `team_model` function in that one test; it compiles, and renaming it is a separate change), `viewer_mode.rs` (Large Method L4, 76 lines) and `input.rs` (Code Duplication L62, L93): each a separate spec. A `team_model` adoption in `mouse.rs`. Renaming the seven other tests. Merging tests. Any change in `src/`.

## 6. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (judge: architect, fresh).
- `cargo test --test attach_model -- --list` lists the same names as at base except the two removed `survivor_*` names and the five new names of section 2 (judge: tester, with `git show HEAD:tests/attach_model/switching.rs` for the base list); `rg -c "#\[test\]" tests/attach_model/switching.rs` is 12; `rg -c "assert_step\(" tests/attach_model/mouse.rs` is 40 (the definition moved out; judge: architect).
- `rg -n "assert_step|fn team_model" tests/attach_model/main.rs` shows one definition of each and `rg -n "fn assert_step" tests/attach_model` shows one hit (judge: architect).
- `rg -U -c 'assert_eq!\(\n\s+\w+\.step\(' tests/attach_model/switching.rs` is 0 (all 29 became `assert_step`) and `rg -c "Step \{" tests/attach_model/switching.rs` is 0 (judge: architect).
- `cargo test --test attach_model` passes twice; a full `cargo test --no-fail-fast` passes except a named known flake rerun alone.
- CodeScene: staged compare against `target/scratch/base-3j104`: both Large Methods of the file cleared and no row added (judge: architect; a row that moved with its rule's count unchanged is a move).
- Mutation check by the developer: breaks M1, M3 and M5 in `src/attach/model.rs` in a scratch copy, names the failing test per mutant, restores them; the tester runs section 4.

## 7. Order of side effects

Test-only. No filesystem, process or network effect; a rejected build or failing test leaves the checkout as the developer left it (tests uncommitted).

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/attach_model/switching.rs` 446 to 324 lines, 9 tests became 12; `assert_step` moved from `mouse.rs` to `main.rs` (mouse.rs 40 call sites, one definition fewer) and `team_model` added. CodeScene 457 to 449: both Large Methods, all 5 Large Assertion Blocks rows and the Duplicated Assertion Blocks row of the file cleared; `cs check` on the file scores 10.00. The compare tool lists `tests/attach_model/main.rs` L22 `Excess Number of Function Arguments` (`test_model`, 5 arguments) as added although both findings files hold the identical row at the same line (30 rows of that rule at base and candidate): a quirk of the compare output, not a new finding, not investigated further.

Time: developer about 26 min (full `cargo test --no-fail-fast`, 2226 passed); tester about 25 min.

Mutants: developer 3 (M1, M3, M5, all killed). Tester 13: M1 to M11 of section 4 plus two of its own (`attached` mode set to `Scroll`, `picker_opened` mode set to `Live`); all killed on candidate and base except the four expected M10 survivors, which survive on the base file too (`attached_clears_the_team_regions`, `picker_opened_clears_the_team_regions`, `switch_failed_preserves_team_regions`, `picker_attach_to_another_session_clears_a_pending_press` do not depend on the member list; unobservable, not a lost pin); no lost pin. Architect 1: `self.session = to` removed from `Model::attached` (`src/attach/model.rs:354`), killed by `attached_forgets_the_sessions_mouse_reporting`; file restored by sha256.

Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MEDIUM: M10 claimed every `team_model` user fails; only 2 of 6 do (the others click the picker region or take `s2` from `summary()`) | expectation rewritten with the four survivors named |
| Draft review | consultant | MEDIUM: M7 anchor `:383` was `draw_status`, not `switch_failed` | anchor `:365` |
| Draft review | consultant | MEDIUM: claims row 4 marked "probed" was false (`spec-3j37` names the two tests) and the probe used `rg -rn` (`-r` is `--replace`) | row corrected, probe without `-r` |
| Draft review | consultant | LOW: delete mouse.rs L3-12 not L3-11; keep the Part 2 comment; geometry.rs L112 local `team_model` shadows the new function; M6, M8, M9, M11 anchors; DAB row may stay | all folded in |
| Architect review | architect | the compare lists an unchanged `main.rs` row as added | recorded above, no change |

Change tags: `assert_step` reuse, `team_model`, the 3+2 split with named tests are `engineering` (a senior would name the rule each test pins and use the existing helper). No cs-driven change.
