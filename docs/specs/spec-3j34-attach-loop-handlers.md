# Spec 3j34: `run_attachment_loop` dispatches to one handler per event

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j34-2026-12-08`. Tag for every change: engineering.

**Scope (may be edited):** `src/attach/event_loop.rs` only.
**Does not touch:** any other file, any message text, `AttachmentState`, `Model`, tests, `docs/`.

## 1. Why

`run_attachment_loop` (79 lines, cc 15, four bumps, CodeScene 9.41 for the file) is one `select!` whose four arms each hold their own handling: end of stdin and the chunked key-step loop, resize, the viewer tick, and the daemon frames with four frame kinds. A reader cannot see the loop's job (wait for one event, handle it, return when an outcome appears, flush) for the handling inside. Each arm is a separate responsibility with its own result: an optional outcome. The target shape makes the loop a dispatcher.

A probe in the tree (then reverted; copy kept at `target/scratch/3j34-probe/event_loop.rs`): `event_loop.rs` 10.00, `cargo clippy --all-targets -- -D warnings` clean.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `perform_intents(&mut self, Vec<Intent>) -> anyhow::Result<Option<AttachOutcome>>` returns `Some(outcome)` to end the loop; every arm either returns that outcome or falls through to the flush at the bottom of the loop. | `src/attach/state.rs:21-24`, `event_loop.rs:26-94` | read |
| The arms returning without a flush are: end of stdin, an `Exit` or `Detached` frame, a closed daemon stream (`detached_outcome`), and any `perform_intents` outcome. The only arm that skips the flush without returning is `let Some(frame) = frame else { continue; }`, reachable only when `recv_attachment` yields `None`, which needs `state.attachment` to be `None`; the arm is guarded by `has_attachment`, computed from the same field before the `select!`, and the field is written only inside `perform_intents` (state.rs:116, 119, 130), which runs in a handler after the select completed, so the case cannot occur. After the change the branch pattern `Some(frame) = ...` disables the branch for that select instead (equivalent: unreachable; the three other branches never disable, so `select!` needs no `else`). | read, reasoning | read |
| In `tokio::select!` the handler of the completed branch runs after the other branch futures are dropped, so a handler may borrow `&mut state` while another branch's future borrowed `state.attachment` (the current code already does). | `event_loop.rs:60-90` | read, and the probe compiles |
| `AttachOutcome`, `AttachmentState`, `INPUT_CHUNK` come from `super`; `terminal_size_with_default`, `ClientFrame`, `ServerFrame`, `Attachment` imports stay used. | `event_loop.rs:10-14` | read, probe |
| The behaviour is pinned through the attach CLI tests: chunked input and detach (`tests/attach_cli/chunked_input.rs`), resize (`mouse_and_resize.rs:85`), status and exit paths (`attach_session.rs`, `status_and_team_line.rs`). | grep | read |

The architect re-checks every row at lock time and repeats the probe.

## 3. Target shape

Private functions in `event_loop.rs`, all `-> anyhow::Result<Option<AttachOutcome>>`, each `Ok(Some(outcome))` meaning "end the loop with this outcome":
1. `async fn handle_input(state: &mut AttachmentState, input: Option<Vec<u8>>)`: `None` is end of stdin: send `ClientFrame::Detach` if attached (result ignored as now), return `Some(state.detached_outcome())`. Otherwise the existing step loop over the bytes with `Instant::now()` taken once before it, returning the first `perform_intents` outcome, else `Ok(None)`.
2. `async fn handle_resize(state: &mut AttachmentState)`: `terminal_size_with_default()` error gives `Ok(None)`; else `state.model.resize(cols, rows, Instant::now())` then `perform_intents`.
3. `async fn handle_tick(state: &mut AttachmentState)`: `state.model.on_tick(Instant::now())` then `perform_intents`.
4. `async fn handle_frame(state: &mut AttachmentState, frame: anyhow::Result<Option<ServerFrame>>)`: an `Err` propagates; `Ok(None)` (the daemon closed the stream) gives `Some(state.detached_outcome())`; `Data` and `Status` build intents with `on_output` / `on_status` and `Instant::now()` then `perform_intents`; `Exit(code)` and `Detached(reason)` return the same two message strings as now.
5. `run_attachment_loop` keeps the stdin reader, the `sigwinch` and `tick` setup, and becomes: `let outcome = tokio::select! { input = input_rx.recv() => handle_input(&mut state, input.flatten()).await?, _ = sigwinch.recv() => handle_resize(&mut state).await?, _ = tick.tick() => handle_tick(&mut state).await?, Some(frame) = recv_attachment(&mut state.attachment), if has_attachment => handle_frame(&mut state, frame).await? };` then `if let Some(outcome) = outcome { return Ok(outcome); }`, then the flush as now.

`recv_attachment` and `spawn_stdin_reader` are untouched. A doc comment on `handle_input` says what `None` means; `handle_tick` and `handle_resize` are kept as single-caller handlers on purpose: the loop is a dispatcher whose arms are uniform calls, and inlining only those two would mix styles (design-read tag: engineering). No `pub`. No behaviour change (the unreachable case in section 2 aside). The probe in section 1 used the `Option`-wrapped `handle_frame`; the developer's build with the pattern branch is the check of the amended form, and the architect re-probes at acceptance.

Order of effects: unchanged. Per event: handle, return on an outcome, otherwise flush the output once. A request rejected (an error from `perform_intents` or a closed frame stream) propagates or returns exactly as before and leaves nothing new behind.

## 4. Pins

No new test. Differential: every unchanged function (`recv_attachment`, `spawn_stdin_reader`) byte-identical; the message strings and the order of the calls inside each handler compared statement by statement with the old arm.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j34-tester/` with its OWN `CARGO_TARGET_DIR`, bounded runs per AGENTS.md; the file does not re-exec the binary (isolated). Per mutant `cargo test --test attach_cli --test attach_model`. Each mutant runs under its own `timeout` (a hung run counts as caught by the timeout). Mutants: drop the `Detach` send on end of stdin; `handle_input` returns `Ok(None)` instead of the detached outcome; the step loop ignores `step.consumed` (hangs: caught by the timeout); `handle_input` keeps stepping after a `perform_intents` outcome (expected killed by `detach_drops_the_rest_of_the_write`); `Instant::now()` taken per step instead of once (unobservable); the resize size error ignored (expected unobservable: `terminal_size_with_default` fails only when `tcgetwinsize` fails on a real tty); `handle_tick` returns `Ok(None)`; `handle_frame` `Data` skips `perform_intents`; `frame?` swallowed to `Ok(None)` (name it killed or no seam); `on_status` swapped for `on_output`; `Exit` message text; `Detached` message text; inner `None` frame returns `Ok(None)`; skip the flush after a handled event. What the spec does not say: a stdin EOF with no attachment.

## 6. Order of work and acceptance

Move first, no other edit. Then `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`, `CS_DISABLE_VERSION_CHECK=1 cs check src/attach/event_loop.rs` (expected 10.00), `git status --short` shows only that file.

## 7. Out of scope

`AttachmentState`, the model, `spawn_stdin_reader`, a change of the flush policy, new tests.

## 8. Pre-lock review record

Consultant (Claude): 7 findings. Confirmed by attempted falsification: flush/`continue` equivalence, the select! borrow claim, event ordering and cancellation unchanged, no duplication elsewhere in `src` (distinctive lines grepped). Absorbed: (F4) refutable branch pattern instead of an `Option` layer in `handle_frame`; (F5) the two single-caller handlers kept on purpose, stated; (F6/F7) per-mutant timeout, `Instant::now()` and resize-error classifications corrected, five missing mutants added. Lesson: an unreachable `else continue` in a select! arm can become a refutable branch pattern.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (senior, agy) Gemini 4 Hydrogen Medium as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | `handle_frame` carried the unreachable no-attachment case as a dead `Option` layer; the `Instant::now()` and resize-error mutants were misclassified; five mutants missing; no per-mutant timeout | refutable branch pattern `Some(frame) = ..`; classifications and mutants corrected | engineering |
| Tester pass | tester | The plan expected `detach_drops_the_rest_of_the_write` to kill the keep-stepping mutant (M4); it passes, other tests kill it | recorded; the claim was the architect's and the consultant's, not probed | engineering |
| Tester pass | tester | Survivors M1, M2 (stdin EOF while attached) and M9, M13 (closed or broken daemon stream): no suite test reaches them; throwaway probes show each is observable | ledger rows (gap, attach client terminal handling, not a message-delivery or security path) | engineering |

Tester pass: 14 mutants, 10 killed, M5 (`Instant::now()` per step) and M6 (resize size error) unobservable, M1, M2, M9, M13 gaps as above; stdin EOF with no attachment is unreachable at loop entry. Architect: clippy, fmt, `-D warnings` rustdoc clean; cs `event_loop.rs` 9.41 to 10.00.

