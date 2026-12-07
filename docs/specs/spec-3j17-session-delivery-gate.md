# Spec 3j17: the session's delivery gate and draft restore name their readiness checks

## 0. Status

DRAFT (pre-lock review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j17-2026-12-07`. Developer plan file: `target/scratch/3j17/plan.md`.
Developer: senior (these two functions decide when a message or a restored human draft is typed into a live composer: a wrong gate types over human input).

**Scope (may be edited):** `src/session.rs` (`restore_draft` and `begin_delivery`, and four private methods added next to them, section 3); a new in-crate test module `src/session/tests.rs` declared by `#[cfg(test)] mod tests;` at the end of `session.rs` (after the existing `mod test_support;` line, which is reused: its helpers are `pub(super)`).
**Does not touch:** `src/delivery.rs`, `src/session/reset.rs`, `src/session/exit.rs`, `src/session/spawn.rs`, `src/harness.rs`, `draft_is_stale`, every existing test, `docs/` (no responsibility moves; the verification-debt ledger is the architect's), `CHANGELOG.md`, `Cargo.toml`, `.semgrep/`, `scripts/`.
Test seam: `Session::spawn` through `test_support`, `Session::restore_draft`, `Session::begin_delivery`, `Session::lock()` (`pub(crate)`) to set `restore` and `hold`, `Session::exit_code`, and a child that prints a harness-ready screen and records the bytes it receives (the python fixture of `src/session/exit/tests.rs`, `TWO_KEY_CLAUDE_CHILD`, is the model).

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/session.rs` has two left: `restore_draft` (`:444`, Complex Method cc 9) and `begin_delivery` (`:500`, Complex Conditional). Both repeat the same three-line `harness::ready(self.harness, &state.emulator.screen(), state.emulator.is_scrolled())` call (three times in all, a fourth variant with `agy_composer_idle`), and `restore_draft` writes the "child exited: drop the draft" rule twice. A senior developer would name the questions the code asks ("is the composer ready?", "is it idle enough to type into?", "may the draft be pasted now?", "may a delivery start?") once each. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `restore_draft` order: return when no draft is stored; take the input gate; (under the state lock) when the child exited drop the draft and return, when the draft is gone or the screen is not ready return; reserve an input slot (an error drops the draft); (state lock again) when the child exited drop the draft and return, when the screen is not ready return; take the draft and send its paste bytes. | `src/session.rs:444-483` | read |
| `begin_delivery` order: take the input gate; for Agy a stale draft clears `hold`; return `None` when the child exited, a hold is set, the screen is not ready, or (Agy only) the composer is not idle; else a `Delivery` holding the gate. | `src/session.rs:489-513` | read |
| Callers: `restore_draft` only from `delivery.rs:133`, `begin_delivery` from `delivery.rs:142` and `reset.rs:214`. No test names either function. | grep of `src/`, `tests/` | probed |
| The architect's probe of the target shape (nothing written, whole `session.rs` over stdin with `cs check --file-name session.rs`): score 10.00, no warn; with only the two ready helpers and a `||` chain left in `begin_delivery`, a conditional still scored 2. | `cs` | probed |
| In the old `restore_draft`, checking the draft before the readiness (new order: exit, readiness, then draft) changes nothing observable: a missing draft returns either way and the readiness check has no side effect. | `harness::ready` is pure | read |

The architect re-reads each row against the tree at lock time.

## 3. Target shape

Four private methods on `Session`, in `session.rs` next to the two callers:

1. `fn composer_ready(&self, state: &State) -> bool` is `harness::ready(self.harness, &state.emulator.screen(), state.emulator.is_scrolled())`. It is the one place the three-argument call is written.
2. `fn composer_idle(&self, state: &State) -> bool`: `composer_ready` and, for Agy only, `harness::agy_composer_idle(&state.emulator.screen(), state.emulator.is_scrolled())`. Doc line: ready, and for Agy also an empty composer.
3. `fn restore_unavailable(&self, state: &mut State) -> bool`: when `exit_code` is set it clears `restore` and returns `true`; otherwise `!self.composer_ready(state)`. Doc line: drops the draft once the child exited; true when it must not be pasted now.
4. `fn can_deliver(&self, state: &State) -> bool`: `exit_code.is_none() && hold.is_none() && self.composer_idle(state)`.

Callers: `restore_draft` phase one reads `if self.restore_unavailable(&mut state) || state.restore.is_none() { return; }`; phase two reads `if self.restore_unavailable(&mut state) { return; }` (keeping the comment about human input cancelling restoration), then `take()` and send as today. `begin_delivery` keeps the Agy stale-draft hold clear, then `if !self.can_deliver(&state) { return None; }`. No change to `draft_is_stale`, the lock order, the gate, the shortcut comment or any message text.

## 4. Pins (written first, on the unchanged code)

In `src/session/tests.rs`, each named for the behaviour, each run against the code before the refactor and shown passing there, then after:

1. `restore_draft_pastes_the_stored_draft_once_the_composer_is_ready`: a Claude-ready child recording its input; `restore` set; after the call the child received the bracketed paste of the draft and `restore` is `None`.
2. `restore_draft_keeps_the_draft_while_the_screen_is_not_ready`: a child without bracketed paste; the draft stays stored and nothing is sent.
3. `restore_draft_drops_the_draft_when_the_child_has_exited`: the child exited; the draft is cleared and nothing is sent.
4. `begin_delivery_refuses_while_a_hold_is_set`, `begin_delivery_refuses_after_the_child_exited`, `begin_delivery_refuses_an_unready_screen`, `begin_delivery_opens_on_a_ready_composer` (the four arms of `can_deliver`, each alone).
5. `begin_delivery_for_agy_needs_an_idle_composer`: an Agy session whose composer holds typed text refuses, and one with an empty composer opens, when the fixture can show both; otherwise this is recorded as no seam with the reason.
6. `begin_delivery_for_a_non_agy_harness_ignores_the_agy_composer`: the same non-idle screen under Claude opens.

The second phase of `restore_draft` (readiness lost while the input slot is being reserved) has no seam unless a test can hold the input queue full; the developer reports whether it does.

## 5. Mutation plan (tester)

In a scratch snapshot (`target/scratch/3j17-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`): `composer_ready` constant true and constant false; `composer_idle` without the Agy arm, with the Agy arm for every harness; `restore_unavailable` without the exit clear, with the clear but without the readiness test, with the arms swapped; `can_deliver` dropping each of its three terms; phase one of `restore_draft` without the `restore.is_none()` guard; phase two calling `restore_unavailable` before the `reserve` instead of after; `begin_delivery` clearing `hold` for every harness (the Agy stale-draft rule). Classify every survivor (AGENTS.md Verification standard). What the spec does not say: the tester also reads `delivery.rs` and `reset.rs` for any caller that relies on the old order of checks.

## 6. Order of work and acceptance

1. Write the pins on the unchanged code and show them passing (`cargo test --lib session::tests`).
2. Refactor. Same pins pass.
3. `cargo test --no-fail-fast` (alone), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/session.rs src/session/tests.rs`: expected 10.00 and no warn for both.
5. `git status --short` shows only the assigned files; scratch under `target/scratch/3j17*` deleted.

## 7. Out of scope

`draft_is_stale`, the input gate and its shortcut comment, the `Delivery` type, `note_corrupted`, any behaviour change, the other `session.rs` code.
