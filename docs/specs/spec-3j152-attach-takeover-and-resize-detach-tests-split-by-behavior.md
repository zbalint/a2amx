# Spec 3j152: the attach takeover test and the resize, detach and disconnect test become separate tests

## 0. Status

LOCKED. Context `a2amx-attach-streams-3j152-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `b138183` (pushed; origin/develop equals it). Scan baseline: the 3j151 candidate `target/scratch/cand-3j151` (298 findings), the base b138183 itself carries the 298 (3j151 candidate equals HEAD). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/daemon/attach_streams.rs` only (the old test is replaced in place, no helper added). Does not touch: any other file or test.

Public test seams, unchanged: the daemon over `Client` and its attach stream (`Attachment`, `ClientFrame`, `ServerFrame`). Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`tests/daemon/attach_streams.rs:118` Large Method 77 lines (`input_resize_takeover_detach_and_disconnect_preserve_session`, `cand-3j151/findings.tsv`). Its steps, in order (base lines): create a `cat` session (:119-121); attach `first` 40x5 and see `Data` (:122-128); send `consumer-input\n` and wait for it on `first` (:129-134); a second plain attach is refused with "session {id} is attached elsewhere (use --force to take over)" (:135-146); a forced attach `second` at 60x8 takes over (:147-152); `first` gets `Detached("taken over by another attachment")` within 10 s and then end of stream (:153-165); `second` sees `Data` (:166); `second` sends `Resize` 30x6 and its next `Data` re-renders the session text, still containing `consumer-input` (:167-178); the session list shows 30x6 attached (:179-182); `second` detaches and the list shows not attached (:183-184); a third plain attach is dropped without a detach frame and the list shows not attached and no exit code (:185-192); shutdown (:193). The function spans :118-194.

Two behaviors: the exclusive-attach takeover (refusal, forced takeover, the takeover notice and end of stream on the old attachment) and the lifecycle of one attachment (resize, detach, disconnect leave the session running).

Target shape (all in `attach_streams.rs`, replacing the old test in place; the plain-attach chains stay inline: the file holds 18 of them (14 outside this test) and the daemon binary 28, so a file-local helper would be a half-migration like the one 3j151's review rejected; one `attach_plain` in `main.rs` adopted at all 28 sites is a recorded follow-up that clears no row):
- `a_second_attach_is_refused_and_a_forced_attach_takes_over_the_first`: `start_daemon`, a client, a `cat` session, `first` attached 40x5 with `Data` seen, the refusal text, the forced `second` at 60x8, the takeover notice and end of stream on `first` (within 10 s), `second` sees `Data`; shutdown. The input and `wait_text` steps (:129-134) are NOT in this test: the takeover loop skips `Data` frames and the input served only the old resize assertion, so those steps land once, in the lifecycle test.
- `resize_detach_and_disconnect_keep_the_session_running`: `start_daemon`, a client, a `cat` session, one attachment `attached` at 40x5 that sees `Data`, sends `consumer-input\n`, and reads `Data` frames into its emulator until the text holds two copies of `consumer-input` (the tty echo and `cat`'s own write; waiting for both drains the output a pending `render_update` could otherwise still carry, so the next frame is the `Resize` re-render and not stale output); `Resize` 30x6, the next `Data` fed into a fresh 30x6 emulator that still contains `consumer-input`, the list showing 30x6 attached; `Detach`, the list showing not attached; a fresh plain attach `reattached` dropped, the list showing not attached with no exit code; shutdown. Expected about 44 formatted non-blank lines (consultant hand count; the developer reports the real count); the takeover test about 40.

Note (consultant): `repeated_force_takeovers_close_each_previous_controller_before_registration` (`attach_streams.rs:428-485`) already pins a forced takeover, the exact Detached text and end of stream; the new takeover test adds the refusal text. Keeping both is behavior-preserving; a Code Duplication row between them, if the scan shows one, is recorded as a candidate, not merged.

Tag: `engineering` (two behaviors, two names, the input step lands once, the re-render assertion no longer rests on a race).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Row `:118` 77 lines is the only function-level row in the file (the file-level rows are Low Cohesion and Overall Function Size) | `cand-3j151/findings.tsv` | probed |
| The old steps and lines as in §1 | `attach_streams.rs:118-194` | read (re-read by the consultant) |
| 18 `AttachMode::Plain` chains in the file, 28 in the daemon binary | `rg` | probed by the consultant |
| The refusal decision is `reserve_attachment` `if busy && !force` (`src/daemon/attach.rs:134`, text at `:396-401`), the notice at `:222`, the takeover ends the old attachment at `:225` (`return Ok(true)`) and `:413` (`previous.takeover.send(true)`), resize at `:340-343` (full render at `:350`), detach at `:291`, disconnect at `:247` (`None => true`), the guard drop at `:35` | `src/daemon/attach.rs` | read by the consultant |
| `cat` on the tty prints typed input twice (echo and its own write), so the first `wait_text` match can return before the second copy; after a `Resize` the next `Data` may be a pending `render_update` instead of the `render_full` re-render | `attach.rs:270`, `:350`, `main.rs:100` | read |
| `--list` of the daemon test binary shows 81 tests | `cargo test --test daemon -- --list` | probed in the 3j151 acceptance |
| The old test name occurs nowhere else | `rg` | probed by the consultant |

## 3. Out of scope

Other tests in the file (`Low Cohesion` and `Overall Function Size` are file-level rows this spec does not target), adopting `attach_plain` elsewhere, `main.rs`, any message or request change.

## 4. Acceptance

- `cargo test --test daemon -- --list | tail -1`: 82 (81 plus one); the old name gone, the two new names present; `cargo test --test daemon` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions.
- Whole-tree scan against the refreshed base: the `:118` row gone, no row added.
- Mutation pass (tester, scratch snapshot; product mutants isolated, none on a re-exec path; run `cargo test --test daemon attach_streams` under `timeout`; a mutant that makes the test hang is recorded as killed by timeout): in `src/daemon/attach.rs` the refusal decision `if busy && !force` at `:134` made `if false` (killed by the takeover test) and the text at `:398` changed (takeover test, also `tests/attach_cli`); the notice text at `:222` changed (takeover test, also `repeated_force_takeovers`); `:225` `Ok(true)` to `Ok(false)` (takeover test); `:413` `previous.takeover.send(true)` deleted (killed by hang, as in `repeated_force_takeovers`); resize at `:340-343` skipped (lifecycle test, through the list reading 30x6) and `:350` `render_full` to `render_update` (killed only if the lifecycle test's wait for two copies works; report either way); `Detach` at `:291` `Ok(true)` to `Ok(false)` (lifecycle test, shared with `detached_output_snapshot_and_scroll_history_are_model_renders`); disconnect at `:247` `None => true` to `false` (lifecycle test's last list); the guard drop at `:35` (`state.attachment = None` deleted) (lifecycle test). Name each kill; test-side mutants separately.
- Developer evidence: formatted non-blank line counts of the two new tests, the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The resize re-render assertion could pass on a stale frame: `cat` on the tty prints typed input twice (echo and its own write), so the first `wait_text` match can return before the second copy and the next `Data` after `Resize` may be a pending `render_update` | The lifecycle test waits for two copies before `Resize`. The tester later showed the wait is not load-bearing for the current assertions (a one-copy wait still passes), so the race is theoretical here; the wait stays as a cheap guard and is recorded as such |
| Draft review | consultant | A file-local `attach_plain` helper would be the half-migration 3j151's review rejected (18 chains in the file, 28 in the binary) | Dropped; chains stay inline; one helper adopted everywhere is a recorded follow-up |
| Draft review | consultant | The input and wait steps landed in both tests (a likely duplication pair and "lands exactly once" false) | The takeover test omits them; they land once in the lifecycle test |
| Draft review | consultant | Step line numbers off by two, "11-line chain" really 6, "20-odd chains" really 14; the mutation plan named a non-site (`:398` only formats the text; the decision is `:134`), merged two takeover sites (`:225`, `:413`) and predicted a hang as a kill | Claims re-read and corrected; the plan names the real sites and expects `:413` to hang |
| Tester pass | tester (gpt-5.6-luna) | Slips: a runner invocation without `cd` to the scratch snapshot (ten mutant results discarded and rerun), a full-module command that ran in the checkout, an `--exact` filter that selected 0 tests | Disclosed by the tester; none credited |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon guard never exceeded, checksum unchanged at start and end): 10 product mutants, 8 killed (refusal guard, refusal text, notice text, takeover signal deleted (killed by timeout), resize skipped, Detach, disconnect, guard drop), 2 survivors: `render_full` to `render_update` at `attach.rs:350` (a gap) and `Ok(true)` to `Ok(false)` at `:225` (no seam: end of stream is the same either way); both in `docs/verification-debt.md`. Test-side: a one-copy wait still passes, the takeover test passes without its refusal step in the sense that the step is independent (the refusal is still killed by the refusal mutants).

CodeScene: 298 to 297. The `attach_streams.rs:118` Large Method row (77 lines, now 45 and 56) cleared; no row added. `engineering`: two behaviors with two names, the input step lands once. Design read: the two-copy wait is a 12-line inline loop that duplicates the shape of `wait_text`; extending `wait_text` to count copies would be a follow-up. The lifecycle test at 56 lines is under the 70 threshold.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
