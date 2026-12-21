# Spec 3j162: the Agy readiness tests split by composer state

## 0. Status

LOCKED. Context `a2amx-3j162-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `5c01559`. Scan baseline: `target/scratch/base-3j162` (273 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/messaging/agy_readiness.rs` only. Does not touch: any other test file, `src`, `docs` other than this spec's own record.

Public test seam, unchanged: `a2amx::harness::ready` over a screen rendered by `a2amx::emulator::Emulator`. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

Two tests each hold many unrelated screen states: `agy_readiness_accepts_composer_shapes_and_pasted_content` (115 lines) and `agy_readiness_rejects_cards_dialogs_blanks_and_malformed_composers` (94 lines). Their names are lists, and a failure does not say which state broke. Splitting by composer state gives each test one claim. Most of the length is the five-line `assert!(harness::ready(Harness::Agy, &agy_screen_from(..), false))` repeated, which is the file's own convention and gets a name.

Alternative rejected: one table of `(bytes, expected)` for all cases: the states need different builders and a failing row would not say what it pins.

## 2. Target shape

Three file-local helpers, all `#[track_caller]`:

- `fn assert_agy_ready(bytes: &[u8])`: `ready(Harness::Agy, &agy_screen_from(bytes), false)` is true.
- `fn assert_agy_not_ready(bytes: &[u8])`: the same call is false.
- `fn assert_agy_ready_showing(bytes: &[u8], text: &str)`: renders once, asserts some screen line contains `text` (so the case is not vacuous), then asserts ready. Uses: the `1. confirm`, `Working...` and `alt+m to send immediately` cases.

The two old tests are replaced by seven. Byte strings, rows, cursor columns and the existing `assert_eq!` length checks move unchanged; no case is dropped, added or weakened.

| New test | Old cases |
| --- | --- |
| `agy_readiness_accepts_an_empty_composer_at_different_rows_and_with_mode_prompts` | the `top` loop (8, 24, 36), the two placeholders |
| `agy_readiness_accepts_drafts_and_pasted_content` | the six `cases` bodies |
| `agy_readiness_accepts_a_wrapped_envelope_in_the_composer` | `opening_line` / `sentence_line` / `envelope` |
| `agy_readiness_accepts_a_composer_with_other_rows_on_screen` | `clear`, `working`, `queued` |
| `agy_readiness_rejects_cards_and_trust_dialogs` | `card`, `shell_card`, `dialog`, `missing_top` |
| `agy_readiness_rejects_a_blank_hidden_paste_disabled_or_scrolled_screen` | the blank screen, `hidden`, `paste_off`, the `scrolled = true` case |
| `agy_readiness_rejects_malformed_composers` | `echo_box`, `bad_continuation`, `too_far`, `no_space` |

The new tests take the old ones' place in the file, in this order. The calls that are not `(agy_screen_from(..), false)` (`scrolled = true`; `too_far` with `agy_screen_from_size(.., 50)`) stay written out. Each test that uses the 120-column `rules` string (the cards test, the malformed test) declares its own binding. The five other tests in the file do not change (seven tests before, twelve after).

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| The file's findings are `:1` Overall Function Size, `:60` Large Method (115), `:183` Large Method (94) | `target/scratch/base-3j162/findings.tsv` | read |
| `ready(harness, screen, scrolled)` is the signature | `src/harness.rs:435` | read |
| The builders `agy_screen_from`, `agy_screen_from_size`, `agy_composer_with_rows`, `agy_composer_bytes` are used by no other test file | `rg 'agy_screen_from\|agy_composer_' tests -g '!agy_readiness.rs'` finds only unrelated `tests/broker/agy.rs` test names | probed |
| The test binary is `messaging`; the Agy tests are filtered by `agy` | `tests/messaging/main.rs` | read |

## 4. Mutation plan (tester; scratch snapshot)

Product mutants in the Agy readiness path of `src/harness.rs` (re-read each line first; none on a path that re-executes the binary, all isolated in the scratch snapshot):

- paste requirement dropped, and `scrolled` ignored (near `:440`);
- cursor-visible requirement dropped (near `:225`);
- missing top rule tolerated by falling back to row 0 (near `:229-231`);
- composer height cap raised from 40 to 46 or more (near `:233`; `too_far` spans 46);
- space after `>` not required (near `:236`);
- the whole continuation-row indent check dropped (near `:239-241`);
- the rule check looking only at the first 60 cells, on both borders (near `:140-149`);
- a blank-tail requirement wrongly added to readiness (`row_is_blank_from(screen, top + 1, 2)` near `:440`), which the accept cases must kill.

`ready` has no mode or placeholder gate, and `agy_composer_idle` mutants cannot exercise it. For each mutant the tester names the killing test in the new file and states whether the old file killed it too; no pin may be lost. A survivor in both is recorded, not fixed here.

## 5. Acceptance

- `cargo test --test messaging -- --list` shows five more tests than before; `cargo test --test messaging` passes; `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- The developer reports the old-to-new assert map (every old case and where it went).
- Architect: whole-tree scan of the staged tree against `base-3j162`: both Large Method rows gone and no row added. The file-level Overall Function Size row is expected to clear; if it or a new Code Duplication row remains, record why, and do not merge tests or add helpers to clear it.

## 6. Out of scope

`agy_composer_idle`, `agy_turn_in_flight` and `agy_background_job_running` tests; production changes.

## Amendment 1 (the helpers take a screen)

The section 2 helpers as first specified (`bytes: &[u8]`) added a file-level Primitive Obsession row, which the series does not allow. They take the rendered screen instead, as the other tests in this file already call `agy_composer_idle(&agy_screen_from(..), false)`:

- `fn assert_agy_ready(screen: &a2amx::emulator::Screen)`
- `fn assert_agy_not_ready(screen: &a2amx::emulator::Screen)`
- `fn assert_agy_ready_showing(screen: &a2amx::emulator::Screen, text: &str)`: asserts some screen line contains `text`, then `assert_agy_ready(screen)`.

Call sites render: `assert_agy_ready(&agy_screen_from(&bytes))`. Nothing else in section 2 changes. Probed with `cs check` on a scratch copy of the whole file: score 10.00, no finding.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated in its report); developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP (model not surfaced in its session). BLOCKED/amend cycles: 0 (one architect amendment).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft said four tests were untouched; there are five. Two test names promised more than the cases show ("any height", "unpasted"). The mutant list gave no bounds, and the height and rule-width mutants as worded could have survived by choice of value | Count and names corrected; mutants given concrete bounds before lock |
| Architect review | architect (`cs` compare) | The helpers as specified (`bytes: &[u8]`) added a file-level Primitive Obsession row. Neither the draft nor the consultant probed the helper shape before lock | Amendment 1: the helpers take `&Screen`; probed, then implemented |
| Architect review | architect | Two product mutants survive both the old and the new tests: the `>` prompt check dropped, and a missing bottom rule accepted | Pre-existing gaps on a delivery path, ledgered in `docs/verification-debt.md`; a tests-only hardening spec follows |

Mutants. Tester (on the pre-amendment diff): nine product mutants in `src/harness.rs`, each killed by the new tests and by the old file; no survivors. Architect (on the final file): eight reruns all killed; on the pre-amendment diff also the two survivors above. The tester pass was not rerun after Amendment 1, which changed only the helpers' argument type.

CodeScene: 273 to 270. Two Large Method rows and the Overall Function Size row cleared; none added. `engineering`: one test per composer state, named for what it pins. `cs-driven`: the helpers taking `&Screen` instead of bytes; kept because it matches how the file's other tests call `agy_composer_idle`.

Fresh checks (architect, final file): full `cargo test` exit 0, 75 `test result: ok`; clippy `-D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
