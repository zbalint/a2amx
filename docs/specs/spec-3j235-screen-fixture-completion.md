# Spec 3j235: the session screen fixture signals completion with the cursor

## 0. Status

LOCKED (no consultant review: its app-server was unreachable). Scope: `SCREEN_CHILD` and `wait_for_ready_marker` in `src/session/tests.rs`. No product
code. Main checkout, branch `develop`, context `a2amx-flake-repro-2026-12-29`.

## 1. Why

`write_screen` draws the composer, then saves the cursor, writes `fixture-ready` at the top left
and restores the cursor. The test waits for the marker. A PTY read can end after the marker and
before the restore, so the test can act while the cursor is still on row 0. The Agy composer check
requires the cursor inside the composer, so `begin_delivery_for_agy_needs_an_empty_composer` and
`begin_delivery_for_agy_clears_a_stale_draft_hold` can fail. With a 0.5 s sleep before the restore
both fail every time.

## 2. Change

- `write_screen` hides the cursor (`ESC[?25l`) where it now shows it (`ESC[?25h`), and writes
  `ESC[?25h` as its very last bytes, after the cursor restore. The comment says so.
- `wait_for_ready_marker` waits until the marker is visible **and** the emulator's cursor is
  visible. Bytes are processed in order, so both together mean the whole screen is in.

## 3. Out of scope

Product code. Other fixtures. The tests' assertions and timeouts.

## 4. Acceptance

- Red: with a temporary `time.sleep(0.5)` between the marker write and the rest, and only the
  old waiter, the two named tests fail. Green: with the same temporary sleep before the final
  `ESC[?25h` and the change applied, `cargo test --lib session::tests::` passes. Remove the sleep.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The marker is written before the cursor restore | `src/session/tests.rs:27` | read |
| The two tests fail with a sleep between them; the other 12 pass | temporary edit, file restored | probed |
| The Agy idle check needs the cursor on the composer's input row, column 2 | `src/harness.rs:267-269` | read |
| `Screen.cursor.visible` follows the show-cursor mode and is true only unscrolled | `src/emulator.rs:423` | read |
| Every user of the waiter reads a fixture that ran `write_screen` | `src/session/tests.rs` | read |

## Review record

Models: architect and implementer Claude Sonnet 5.6; tester omp, openai-codex/gpt-6.1-terra
(advisor model not exposed); no developer (test-only change of a few lines made by the
architect); consultant codex (model not stated). **The pre-lock consultant review was missed**
(its app-server was unreachable); the spec was reviewed late, after implementation and before the
push, and no blocking gap was found. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| tester pass | tester | A mutant dropping the blank-content guard of `agy_composer_idle` survives `session::tests` | Not a gap: the architect reran it in a scratch copy, two tests in `tests/messaging/agy_readiness.rs` fail on it |

Checks: with a 0.5 s pause before the cursor restore the old waiter fails both Agy tests
(architect and tester), the new one passes 14 of 14; the tester also split the writes inside the
marker and inside the final escape sequence. Architect: fmt, clippy, `cargo test` (2420 passed,
0 failed, 3 ignored). Change tag: engineering.
