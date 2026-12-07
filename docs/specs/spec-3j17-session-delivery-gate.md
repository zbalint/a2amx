# Spec 3j17: the session's delivery gate and draft restore name their readiness checks

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j17-2026-12-07`. Developer plan file: `target/scratch/3j17/plan.md`.
Developer: senior (these two functions decide when a message or a restored human draft is typed into a live composer: a wrong gate types over human input).

**Scope (may be edited):** `src/session.rs` (`restore_draft`, `begin_delivery`, `observe_ready` and `Delivery::recheck`, whose readiness call becomes `composer_ready`, and four private methods added next to them, section 3); a new in-crate test module `src/session/tests.rs` declared by `#[cfg(test)] mod tests;` after the existing `#[cfg(test)] mod test_support;` lines near the top of `session.rs` (`test_support` is reused: its helpers are `pub(super)`).
**Does not touch:** `src/delivery.rs`, `src/session/reset.rs` (its `:168` copy of the readiness call is a follow-up: the private method is visible to the child module, but the file is not in this spec), `src/session/exit.rs`, `src/session/spawn.rs`, `src/harness.rs`, `draft_is_stale`, every existing test, `docs/` (no responsibility moves; the verification-debt ledger is the architect's), `CHANGELOG.md`, `Cargo.toml`, `.semgrep/`, `scripts/`.
Test seam: `Session::spawn` through `test_support`, `Session::restore_draft`, `Session::begin_delivery`, `Session::lock()` (`pub(crate)`) to set `restore` and `hold`, `Session::exit_code`, and a child that prints a harness-ready screen and records the bytes it receives (the python fixture of `src/session/exit/tests.rs`, `TWO_KEY_CLAUDE_CHILD`, is the model).

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/session.rs` has two left: `restore_draft` (`:444`, Complex Method cc 9) and `begin_delivery` (`:500`, Complex Conditional). The same three-line `harness::ready(self.harness, &state.emulator.screen(), state.emulator.is_scrolled())` call is written five times in `session.rs` (`observe_ready`, twice in `restore_draft`, `begin_delivery`, `Delivery::recheck`) and once in `reset.rs:168`, and `restore_draft` writes the "child exited: drop the draft" rule twice. A senior developer would name the questions the code asks ("is the composer ready?", "is it idle enough to type into?", "may the draft be pasted now?", "may a delivery start?") once each. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `restore_draft` order: return when no draft is stored; take the input gate; (under the state lock) when the child exited drop the draft and return, when the draft is gone or the screen is not ready return; reserve an input slot (an error drops the draft); (state lock again) when the child exited drop the draft and return, when the screen is not ready return; take the draft and send its paste bytes. | `src/session.rs:444-483` | read |
| `begin_delivery` order: take the input gate; for Agy a stale draft clears `hold`; return `None` when the child exited, a hold is set, the screen is not ready, or (Agy only) the composer is not idle; else a `Delivery` holding the gate. | `src/session.rs:489-513` | read |
| Callers: `restore_draft` only from `delivery.rs:133`, `begin_delivery` from `delivery.rs:142` and `reset.rs:214`. No test names either function. | grep of `src/`, `tests/` | probed |
| The architect's probe of the target shape (nothing written, whole `session.rs` over stdin with `cs check --file-name session.rs`): score 10.00, no warn; with only the two ready helpers and a `||` chain left in `begin_delivery`, a conditional still scored 2. | `cs` | probed |
| `harness::ready` appears five times in `session.rs` (`:274`, `:456`, `:478`, `:502`, `:637`) and once in `reset.rs:168`; `agy_composer_idle` already begins with `ready(Agy, ..)` (`harness.rs:271-274`). | grep | probed (consultant) |
| In the old `restore_draft`, checking the draft before the readiness (new order: exit, readiness, then draft) changes nothing observable: a missing draft returns either way and the readiness check has no side effect. | `harness::ready` is pure | read |

The architect re-reads each row against the tree at lock time.

## 3. Target shape

Four private methods on `Session`, in `session.rs` next to the two callers:

1. `fn composer_ready(&self, state: &State) -> bool` is `harness::ready(self.harness, &state.emulator.screen(), state.emulator.is_scrolled())`. It is the one place the call is written in `session.rs`; `observe_ready` and `Delivery::recheck` (as `self.session.composer_ready(state)`) use it too.
2. `fn composer_accepts_delivery(&self, state: &State) -> bool`: `match self.harness { Harness::Agy => harness::agy_composer_idle(&state.emulator.screen(), state.emulator.is_scrolled()), _ => self.composer_ready(state) }`. Doc line: whether the composer can take a delivery: ready, and for Agy also empty (`agy_composer_idle` implies ready).
3. `fn draft_must_wait(&self, state: &mut State) -> bool`: when `exit_code` is set it clears `restore` for good and returns `true`; otherwise `!self.composer_ready(state)`. Doc line: clears the draft for good once the child exited; true when it must not be pasted now. (The name says "wait" and the doc says it clears: the side effect is the rule that both callers need.)
4. `fn can_deliver(&self, state: &State) -> bool`: `exit_code.is_none() && hold.is_none() && self.composer_accepts_delivery(state)`.

Callers: `restore_draft` phase one keeps its inner block (`{ let mut state = self.lock(); ... }`, which drops the state guard before `reserve().await`; the tokio input gate is held across the reserve as today) and reads `if self.draft_must_wait(&mut state) || state.restore.is_none() { return; }`; phase two reads `if self.draft_must_wait(&mut state) { return; }` (keeping the comment about human input cancelling restoration), then `take()` and send as today. `begin_delivery` keeps the Agy stale-draft hold clear (it runs on a refused call too), then `if !self.can_deliver(&state) { return None; }`. No change to `draft_is_stale`, the lock order, the gate, the shortcut comment or any message text.

## 4. Pins (written first, on the unchanged code)

In `src/session/tests.rs`, each named for the behaviour, each shown passing on the code before the refactor, then after. Use the Generic harness (a child printing `\x1b[?2004h` is ready, one that does not is not ready) for pins 1 to 3 and 6; the Claude and Agy screens are those of `TWO_KEY_CLAUDE_CHILD` and `tests/messaging/agy_readiness.rs` (cursor visible, rules above and below, `❯\u00a0` for Claude at the cursor row, `> ` for Agy).

1. `restore_draft_pastes_the_stored_draft_once_the_composer_is_ready`: a ready child recording its input; `restore` set; the child received the bracketed paste of the draft and `restore` is `None`.
2. `restore_draft_keeps_the_draft_while_the_screen_is_not_ready`: a child without bracketed paste; the draft stays stored and nothing is sent.
3. `restore_draft_drops_the_draft_when_the_child_has_exited`: the child exits with a NOT-ready screen (so that readiness-first and exit-first orders differ); the draft is cleared and nothing is sent.
4. `begin_delivery_refuses_while_a_hold_is_set`, `begin_delivery_refuses_an_unready_screen`, `begin_delivery_opens_on_a_ready_composer`, and `begin_delivery_refuses_after_the_child_exited` (a ready screen is printed before the exit, so the readiness term cannot mask the exit term).
5. `begin_delivery_for_agy_needs_an_empty_composer`: an Agy session whose composer holds typed text refuses; an empty one opens.
6. `begin_delivery_for_generic_ignores_the_agy_composer`: the Agy-shaped screen with typed text and bracketed paste opens under Generic.
7. `begin_delivery_for_agy_clears_a_stale_draft_hold`: Agy, idle composer, set through `lock()`: `hold = HumanDraft`, `restore = None`, `last_human_input = None` (so `human_draft_is_quiet`, `reset.rs:78-84`); it opens.
8. `begin_delivery_keeps_a_claude_draft_hold_with_an_empty_composer`: the same state under Claude with an empty `❯` composer; it refuses.

The second phase of `restore_draft` (readiness or exit changing while the input slot is reserved) has no seam unless a test can hold the input queue full: the developer reports whether it does; otherwise the architect adds the rows to `docs/verification-debt.md`.

## 5. Mutation plan (tester)

In a scratch snapshot (`target/scratch/3j17-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`): `composer_ready` constant true and constant false; `composer_accepts_delivery` with the Agy arm for every harness and without it; `draft_must_wait` without the exit clear, with the clear but without the readiness test, with the arms swapped (readiness first); `can_deliver` dropping each of its three terms; phase one of `restore_draft` without the `restore.is_none()` guard and with the exit clear removed but the early return kept; phase two calling `draft_must_wait` before the `reserve` instead of after (expected no seam); `begin_delivery` clearing `hold` for every harness (the Agy stale-draft rule); `observe_ready` and `recheck` reading a different harness (a constant). Classify every survivor (AGENTS.md Verification standard). What the spec does not say: the tester also reads `delivery.rs` and `reset.rs` for any caller relying on the old order of checks.

## 6. Order of work and acceptance

1. Write the pins on the unchanged code and show them passing (`cargo test --lib session::tests`).
2. Refactor. Same pins pass.
3. `cargo test --no-fail-fast` (alone), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/session.rs src/session/tests.rs`: expected 10.00 and no warn for both.
5. `git status --short` shows only the assigned files; scratch under `target/scratch/3j17*` deleted.

## 7. Out of scope

`draft_is_stale`, the input gate and its shortcut comment, the `Delivery` type, `note_corrupted`, any behaviour change, the other `session.rs` code.

## 8. Review record (pre-lock)

Consultant findings, all accepted: (F1, blocker) the call is written five times in `session.rs` and once in `reset.rs`, not three: `observe_ready` and `recheck` join the scope, `reset.rs:168` is a follow-up; (F2, blocker) pin 6 cannot use Claude (the Agy screen is not Claude-ready): Generic; (F3, blocker) the Agy stale-draft hold clear had no pin: pins 7 and 8; (F4) exit pins must leave a not-ready screen (pin 3) or a ready one (pin 4) behind; (F5) the helper that clears the draft is named `draft_must_wait` with a doc line; (F6) `composer_idle` replaced by `composer_accepts_delivery`, a match without the redundant ready call (probed 10.00); (F7) the inner state-lock block and the gate across the reserve stated; (F8) the test module line wording; (F9) phase-two mutants pre-classified no seam, the exit-clear mutant added, Generic used for the simple pins. Falsified by the consultant and held: the phase-one reorder is unobservable, the callers, the 10.00 probe.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (senior, agy) Gemini 4 Hydrogen; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Nine findings (section 8); three blockers: the readiness call is written five times in `session.rs`, not three; pin 6 could not use Claude; the Agy stale-draft hold clear had no pin | all absorbed before the lock | engineering |
| Draft review | architect | Miss: the claims table said three copies and "the one place"; the architect had grepped one function, not the file | corrected; `observe_ready` and `recheck` joined the scope | engineering |
| Implementation | developer | Claimed the phase-two seam (readiness changing while `reserve` waits) does not exist | contested by the tester with a probe (hold all 256 input permits from the in-crate test, feed the screen, release one); false | engineering |
| Tester pass | tester | Gaps: phase two (M13), the gate held across the reserve (M17a), the scrolled viewport (M19) | the architect added `restore_draft_holds_the_gate_and_rechecks_the_screen_while_the_queue_is_full` and `begin_delivery_refuses_while_the_viewport_is_scrolled_back`, each shown failing under its mutant | engineering |
| Architect review | architect | The new Agy fixture marker was printed before the composer: one run of `begin_delivery_for_agy_needs_an_empty_composer` failed (the marker is visible before the emulator has the composer) | the marker is written last (cursor saved and restored); eight clean reruns. The 3j16 fixture waits on the screen too and has not shown it, but shares the pattern | engineering |
| Tester pass | tester | Survivors M11, M16 (no seam), M15a, M17b (gap), M15b (killed outside the pins by a broker test) | two rows in `docs/verification-debt.md` | engineering |

Result: 13 pins in `src/session/tests.rs`. Tester: 21 mutants, 13 killed by the developer's pins, 3 more (M13, M17a, M19) after the architect's two pins, 1 (M15b) by a broker test, 4 survivors (M11 and M16 no seam, M15a and M17b gap). cs: `session.rs` 9.09 to 10.00. The helper split is `engineering` (the consultant's F6 removed the redundant ready call); `reset.rs:168` still has its own readiness call (follow-up, not in scope). Fresh checks by the architect: `cargo test --no-fail-fast` 1952 passed, 3 ignored, clippy and fmt clean; whole tree 813 to 811. The first full run failed 26 of the 27 tests in `tests/delivery.rs` ("condition becomes true: Elapsed", 71 s) while the tester had just finished; `cargo test --test delivery` alone (27 passed) and a second full run passed, and the cause is unknown: recorded as an unexplained one-off, not as a flake with a known reason.
