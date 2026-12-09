# Spec 3j36: `tests/wire/frames.rs` pins the frame-length and client body-shape error texts

## 0. Status

LOCKED (consultant review absorbed, section 6). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j36-2026-12-09`. Tests only; no production change, no public-interface change.

**Scope (may be edited):** `tests/wire/frames.rs` (one existing test tightened and two new tests, section 3) and `docs/verification-debt.md` (delete the two rows named in section 4, by the architect at acceptance).
**Does not touch:** `src/`, any existing test other than the one named in section 3, any other file.

## 1. Why

Spec 3j35 left two surviving mutants, classified gap (ledger rows in `docs/verification-debt.md`, "spec 3j35, mutant M11b" and "mutant M12"): changing the frame-length error text to `declared frame length N is too large`, and changing `client {frame} frame body must be empty` to another text, pass every test. The project owner's assistant asked that both stay open until a test closes them. The texts are observable through the public `FrameDecoder::push` and `ClientFrame::decode`, so the closing tests are ordinary public-seam tests that pin existing behaviour.

Rejected: adding a second over-length test beside the existing one (a stricter near-copy of the same input; the ledger row's own remedy is to tighten the existing assertion); changing the production code to expose the text as a constant (no need, the public result carries it); one table-driven test over all frames (the AGENTS.md rule asks for a named test per behaviour).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The over-length error is `declared frame length {length} exceeds maximum {MAX_FRAME_LEN}`, with `MAX_FRAME_LEN = 1 << 20 = 1048576`; for a header declaring 1048577 the text is `declared frame length 1048577 exceeds maximum 1048576`. | `src/wire.rs:17`, `:92-93` (the `bail!` and its text) | read; the tester's 3j35 probe printed exactly this text on the completing push |
| `ClientFrame::decode` returns `client {frame} frame body must be empty` for tags 0x03 (`detach`), 0x04 (`redraw`), 0x06 (`release`) when the body is non-empty, and `client {frame} frame body must be one byte` for tags 0x05 (`scroll`) and 0x07 (`mode`) when the body length is not one. | `src/wire.rs:830-841` (`require_empty_body`, `single_byte_body`) and their calls in `decode` | read; the 3j35 differential compared the five concrete texts with the old code, character for character |
| The only current assertion of the frame-length text accepts "maximum" or "large". No test asserts the body-shape texts: `grep -rn 'must be empty\|must be one byte' tests` finds no match. | `tests/wire/frames.rs:35-38` | read; grep run 2026-12-09 |
| `tests/wire/frames.rs` has `use super::*;` and its tests call `FrameDecoder`, `ClientFrame`, `MAX_FRAME_LEN` directly. | `tests/wire/frames.rs:1`, `:30-38` | read |

The architect re-runs the grep at lock time.

## 3. The tests

In `tests/wire/frames.rs`:

1. Tighten `frame_decoder_rejects_oversized_declared_length_before_payload` (lines 27-39, same input): replace its `message.contains("maximum") || message.contains("large")` assertion with `assert_eq!(message, "declared frame length 1048577 exceeds maximum 1048576")`; keep its name, its input and the `error.is_some()` check.
2. New, at the end of the file: `empty_body_frames_reject_a_body_naming_the_frame`: `ClientFrame::decode` of `[0x03, 0]`, `[0x04, 0]`, `[0x06, 0]` errors with `client detach frame body must be empty`, `client redraw frame body must be empty`, `client release frame body must be empty`.
3. New: `one_byte_body_frames_reject_an_empty_body_naming_the_frame`: `ClientFrame::decode` of `[0x05]` and `[0x07]` errors with `client scroll frame body must be one byte` and `client mode frame body must be one byte`.

Expected values are the literal strings above. In the two new tests take the text with `ClientFrame::decode(..).unwrap_err().to_string()` (the style of `tests/wire/requests.rs`). Tests 1 to 3 pass on the current code (contract tests): they pin behaviour the refactor already preserves, so there is no red phase. No helper is added.

## 4. Acceptance and mutation check

- `cargo test --test wire` passes with the two new tests and the tightened one (43 in total); `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` clean. Judge: the architect, fresh.
- Mutation check (tester, scratch snapshot, every bound of spec 3j35 section 5 as amended, with every mutant isolated and none touching a path that re-executes the binary): M1 (`read_header` text `is too large`, was M11b), M2 (`require_empty_body` text `must be blank`, was M12), M3 (`single_byte_body` text `must be 1 byte`). Run `wire` first; M1 must be killed by `frame_decoder_rejects_oversized_declared_length_before_payload`, M2 by `empty_body_frames_reject_a_body_naming_the_frame`, M3 by `one_byte_body_frames_reject_an_empty_body_naming_the_frame`. A mutant that survives `wire` also runs `prop_wire`, `daemon` and `attach_cli` as in section 5 of 3j35 (none of these is a loop mutant). Each mutant is restored and compared with `cmp` before and after.
- At acceptance the architect deletes the two ledger rows (`frame-length error text in FrameDecoder::read_header`, `client body-shape text in require_empty_body`) from `docs/verification-debt.md` and adds a row if M3 survives.
- `git status --short` shows `tests/wire/frames.rs` and the untracked spec `docs/specs/spec-3j36-wire-error-text-pins.md` (at acceptance also `docs/verification-debt.md`); nothing else.

## 5. Out of scope

Any production change, changing an error text, the `ServerFrame::decode` texts, the `byte_to_scroll` text, any other test (the one tightened test is the only existing test edited), the daemon-side handling of the error.

## 6. Pre-lock review record

Consultant (Claude), 7 findings, all absorbed: (1) the new over-length test duplicated the existing one with the same input, so the existing test is tightened instead; (2) one test covered two behaviours, split in two; (3) the mutation line now cites every bound of 3j35 section 5 and says a `wire` survivor runs the other targets; (4) the third mutant is named; (5) the assertion form is named; (6) the `git status` line counts the untracked spec; (7) line anchors corrected. Claims in section 2 all confirmed by the consultant by reading and by the architect's grep. The consultant also walked each test input through `push` and `decode` and found no failure on the current code.

## 7. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Seven findings (section 6): a new test duplicated an existing one, one test covered two behaviours, the mutation line restated only part of the 3j35 bounds, the third mutant was unnamed, the assertion form unnamed, `git status` ignored the untracked spec, line anchors off by one | all absorbed before the lock | engineering |
| Tester pass | tester | The first application of mutant E2 used a Perl placeholder that Perl interpolated; the substitution aborted, the diff was empty and the unmutated build ran green | run excluded, reapplied with `sed`, killed; disclosed in the report | engineering |

Tester pass: baseline 43 wire tests, build 84 s, lowest available 3487 MB; five mutants, all killed by exactly one named test: M1 frame-length text, M2 `require_empty_body` text, M3 `single_byte_body` text, E1 printed maximum (MAX_FRAME_LEN + 1), E2 swapped detach and redraw names. No survivor; the two 3j35 ledger rows (M11b, M12) are deleted in this commit. Architect: `cargo test --test wire` 43 passed (lowest available 4181 MB under the guard), clippy `-D warnings`, fmt clean, cs `tests/wire/frames.rs` 10.00, `git status --short` showed only the assigned file before this commit. Design read: the tightened test and the two new tests each pin one behaviour with literal expected strings; engineering, not cs-driven.

