# Spec 3j106: attach model viewer-mode tests split their long test by model and reuse the shared step assertion

## 0. Status

LOCKED. Context `a2amx-viewer-mode-tests-3j106-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `286e4ef` (spec 3j105 pushed).

Scope (may edit): `tests/attach_model/viewer_mode.rs` only. Does not touch: `src/`, `tests/attach_model/main.rs` and the other test files, `docs/`.

## 1. Why

`tests/attach_model/viewer_mode.rs` (131 lines, 3 tests of `a2amx::attach::model::Model` in viewer mode) has one CodeScene finding in `target/scratch/base-3j105/findings.tsv`: Large Method at L4, `viewer_blocks_batches_and_ignores_focus_report_for_idle_clock`, 76 lines (the function spans L4-L82). It drives three independent models: a viewer that blocks input and redraws its decorations (five `step` assertions, L6-L54), an idle-viewer model whose focus report must not restart the idle clock (L56-L71) and an active model whose input must restart it (L73-L81). The test name lists two of the three and says nothing of the third; a failure names all three. Spec 3j105 moved `assert_step(model, input, intents, t0)` (offset 0, `consumed == input.len()`) to `tests/attach_model/main.rs`; two of the five viewer assertions (the single byte `a` and the focus report, each at offset 0 and consumed whole) have that shape; the other three and the idle and active steps (which pass `t0 + 900 ms`, not `t0`) do not.

Alternatives rejected: adding `offset` and `now` parameters to `assert_step` (six arguments, an Excess Number of Function Arguments finding, for about six call sites); splitting the first model's five steps into several tests (the steps share one viewer model and its state).

## 2. Target shape

All in `tests/attach_model/viewer_mode.rs`:

- `fn viewer_decorations() -> Vec<Intent>`: `vec![Intent::Output(viewer::marker(80, 24)), Intent::Output(viewer::overlay(80, 22, 0, 0x02))]`. The three places that rebuilt the pair (`expected_marker`, `expected_overlay` at L7-L8, cloned into the same two-element vector at L13-L16, L25-L28 and L42-L45) use it. It names the marker plus the overlay that blocked input draws; the idle model's tick draws the marker only, so it does not use it.
- `viewer_blocks_batches_and_ignores_focus_report_for_idle_clock` is replaced by three tests, each with `let t0 = Instant::now();` first:
  - `viewer_blocks_input_batches_and_ignores_a_focus_report`: the first model (`test_model(false, 0, true, None, t0)`), the same five steps in the same order on the same model: `a` (`assert_step`, `viewer_decorations()`), `read` at offset 0 (literal `Step`: it consumes 1 byte of the 12-byte read, `viewer_decorations()`), `read` at offset 1 (literal `Step`, `consumed: 10`, no intents), `read` at offset 11 (literal `Step`, `consumed: 1`, `viewer_decorations()`), the focus report `\x1b[I` (`assert_step`, no intents).
  - `a_focus_report_does_not_restart_the_idle_clock`: the idle model (`test_model(false, 0, false, Some(Duration::from_secs(1)), t0)`), the focus report at `t0 + 900 ms` is forwarded, then `on_tick(t0 + 1 s)` returns `SetViewer { viewer: true }`, the status line output and `Intent::Output(viewer::marker(80, 24))` (the tick asserts the status render exactly as before).
  - `input_restarts_the_idle_clock`: the active model (same configuration), `a` at `t0 + 900 ms` is forwarded, then `on_tick(t0 + 1 s)` returns nothing. The two `step` calls of these tests pass `t0 + 900 ms`, so they keep the literal `Step`.
- The other two tests are untouched.

Test count: 3 - 1 + 3 = 5 in the file (`rg -c "#\[test\]"` was 3).

No production code, expected literal or input byte changes. The first test keeps one model for its five steps: they are one scenario over one `read` buffer (`read` at offsets 0, 1 and 11), not independent models; each step's output would be the same on a fresh viewer model, so keeping them together is a naming choice, and the new name covers the focus report.

Expected CodeScene effect (a prediction to be measured): the Large Method row of the file cleared. The idle and active tests share one shape (`test_model(false, 0, false, Some(1 s), t0)`, one step at `t0 + 900 ms`, `on_tick(t0 + 1 s)`) with each other and with `viewer_idle_while_the_picker_is_open_draws_no_decorations`, so a Code Duplication row may appear on them (spec 3j103 saw that on scenario-script tests). If it does, it is judged on merit against the engineering standard: the two tests are two named rules (a focus report does not restart the clock, input does) that each show their whole setup; a shared fixture would hide that, so it is recorded for Zoli as a candidate false positive, not cleared by merging the tests.

## 3. Claims about existing code

| Claim | Where | Verified how |
| --- | --- | --- |
| The file has 3 tests; one Large Method finding at L4, LoC 76 | `rg -c "#\[test\]" tests/attach_model/viewer_mode.rs`, `rg "attach_model/viewer_mode" target/scratch/base-3j105/findings.tsv` | probed |
| `assert_step(model: &mut Model, input: &[u8], intents: Vec<Intent>, t0: Instant)` is in `tests/attach_model/main.rs` and uses `model.step(input, 0, t0)` with `consumed: input.len()` | `tests/attach_model/main.rs:104-112` | read |
| Of the five first-model steps only `a` (input 1 byte, consumed 1) and `\x1b[I` (3, 3) consume their whole input at offset 0; the `read` at offset 0 consumes 1 of 12 | the original test L8-L57 | read |
| The focus report is ignored by `own_input` and `forward_or_block` in viewer mode, and in the idle model it is forwarded without restarting the idle clock | `src/attach/model.rs:195, 451-455` | read |
| `Model::on_tick` returns `SetViewer { viewer: true }`, the status draw and the decorations when the idle clock expired | `src/attach/model.rs:291-296` | read |
| Nothing else names the test | `rg -n "viewer_blocks_batches" --glob '!target' .` (no `-r`) | probed: only `viewer_mode.rs` and `docs/specs/spec-3j37-attach-model-tests-split.md` (history) |

## 4. Mutation plan (tester)

All isolated (`src/attach/model.rs`, `src/viewer.rs`, pure state, no process). Base vs candidate test files, each mutant must fail the same behavior on both. M1 `forward_or_block` stops skipping focus reports in viewer mode (`src/attach/model.rs:453`): `viewer_blocks_input_batches_and_ignores_a_focus_report`. M2 `own_input` called for focus reports at offset 0 (`:195`, drop `!is_focus_report(read)`): `a_focus_report_does_not_restart_the_idle_clock`. M3 `own_input` never called (`:196` removed): `input_restarts_the_idle_clock`. M4 `viewer.blocked(now)` removed (`:454`): the first test. M5 the overlay left out of `draw_viewer_decorations`: the first test only (the idle tick draws the marker only, so it survives; that is expected). M6 `idle_expired` comparison `>=` to `>` (`src/viewer.rs:46`; fires one boundary late, the tick at exactly `t0 + 1 s` no longer expires): `a_focus_report_does_not_restart_the_idle_clock`. M7 in `forward_or_block` (`src/attach/model.rs:452-456`) the focus report pushes `Intent::Forward(input)` instead of nothing: the last step of the first test (consumed 3, no intents). Not pinned and to be classified, not fixed here: the `offset == 0` half of the guard at `src/attach/model.rs:195` (no test in this file steps a second segment of an idle-viewer read). Report the failing tests on candidate and base for each, survivors named equivalent/unobservable/no seam/gap. Not in the spec: that `viewer_decorations()` hard-codes 80/22: a mutant that changes `overlay`'s row count must still fail the first test.

## 5. Out of scope

The other two tests of the file, `main.rs`, any other attach_model file, renaming tests outside this file, `src/`.

## 6. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (judge: architect, fresh).
- `cargo test --test attach_model -- --list` lists the same names as at base except `viewer_mode::viewer_blocks_batches_and_ignores_focus_report_for_idle_clock` removed and the three names of section 2 added (judge: tester; the base list from `git show HEAD:tests/attach_model/viewer_mode.rs` `fn` names against `--list`, or a base worktree under `target/scratch`); `rg -c "#\[test\]" tests/attach_model/viewer_mode.rs` is 5 (judge: architect).
- `cargo test --test attach_model` passes twice; full `cargo test --no-fail-fast` passes except a named flake rerun alone.
- CodeScene staged compare against `target/scratch/base-3j105`: the Large Method of the file cleared, no row added (judge: architect; a row listed as added with the identical row in both findings files is a compare artifact).
- Mutation check by the developer: M1, M3 in a scratch copy, failing test named, restored; the tester runs section 4.

## 7. Order of side effects

Test-only. No filesystem, process or network effect.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna` (its advisor identity is not exposed by the harness).

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/attach_model/viewer_mode.rs` 131 to 123 lines, 3 tests became 5, one file-local helper `viewer_decorations()`. CodeScene 449 to 448: the Large Method of the file cleared, nothing added (no Code Duplication row on the idle/active pair, which the draft had warned about); `cs check` on the file scores 10.00.

Time: developer about 25 min (full `cargo test --no-fail-fast`, 2228 passed); tester about 20 min.

Mutants: developer 2 (M1, M3, killed). Tester 9 (M1 to M7 plus two of its own that shorten the marker and overlay rows), all killed on the candidate and on the base, no lost pin, no survivor. Architect 1: the expiry flag set in `idle_expired` removed (`src/viewer.rs:47`), killed by `a_focus_report_does_not_restart_the_idle_clock` and two tests in `input.rs`; file restored by sha256. The `offset == 0` half of the guard at `src/attach/model.rs:195`, which the spec named as not pinned by this file, is pinned by `input::a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer` (probed by the architect's mutant above; the tester did not probe it).

Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review (self) | architect | the first draft claimed four offset-0 steps were `assert_step`-shaped and wrote a "CORRECTION" paragraph; the `read` at offset 0 consumes 1 of 12 bytes and the idle/active steps pass `t0 + 900 ms` | section 1 and 2 rewritten before the consultant review |
| Draft review | consultant | MEDIUM: line anchors off by 2-3 lines (L6-L54, L56-L71, L73-L81) | corrected |
| Draft review | consultant | MEDIUM: M6 described backwards and anchored on the wrong lines (`viewer.rs:46`, `>=` to `>` fires one boundary late) | restated |
| Draft review | consultant | MEDIUM: M5 claimed the idle test also kills it; only the first test does (the idle tick draws the marker only) | corrected |
| Draft review | consultant | MEDIUM: the CodeScene prediction ignored a possible Code Duplication row on the idle/active pair | disposition rule stated; the row did not appear |
| Draft review | consultant | LOW: the one-model rationale ("state carries") was weaker than stated; M7 edit site; base list method | reworded |
| Architect review | architect | the spec claimed the `offset == 0` guard half is unpinned; `input.rs` pins it | recorded above |

Change tags: the split by model and `viewer_decorations()` are `engineering` (one rule per test, a named expected value used three times). No cs-driven change.
