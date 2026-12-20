# Spec 3j139: the viewer tests wait for and count daemon frames through two FakeDaemon methods, the viewer toggle test is three tests, and the viewer mouse tests move to their own file

## 0. Status

LOCKED. Context `a2amx-attach-cli-viewer-3j139-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `4d680bb` (spec 3j138). Scan baseline: `target/scratch/cand-3j138` (329 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/main.rs` (two `FakeDaemon` methods, one `mod` line), `tests/attach_cli/viewer.rs`, new `tests/attach_cli/viewer_mouse.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other attach test files (they keep their own frame-wait blocks; later specs adopt the methods where a finding needs it), `tests/common/`.

Public test seams, unchanged: the `a2amx` binary under a PTY, the fake daemon's recorded `ClientFrame`s, the screen text. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j138/findings.tsv`: three rows in `tests/attach_cli/viewer.rs`: Low Cohesion (`:1`), Large Method `viewer_toggle_blocks_input_shows_overlay_and_resizes` (`:51`, 103 lines) and `assert_viewer_mouse_is_not_forwarded` (`:561`, 82 lines).

Shared cause: the file reads the fake daemon's frames through hand-written closures. Eleven identical ten-line `eventually(|| { let frames = daemon.frames(); async move { frames.iter().any(|frame| matches!(frame, ClientFrame::Mode { viewer: true })).then_some(()) } }).await;` blocks wait for the viewer-mode frame (probed with `\s*` indentation: 11 in `viewer.rs` at `:57 :203 :279 :332 :357 :412 :470 :530 :566 :650 :688`, two of them, `:279` and `:332`, inside `tokio::time::timeout(Duration::from_secs(2), ...)`; none elsewhere), and six `frames().iter().filter(|frame| matches!(frame, ClientFrame::Resize { .. } | Mode { .. })).count()` expressions count frames (`:83`, `:95`, `:133`, `:579`, `:587`, `:629`).

Target shape, in `tests/attach_cli/main.rs`, inside `impl FakeDaemon` after `frames`:

```rust
/// Waits until the client has sent `wanted` to the fake daemon.
async fn wait_for_frame(&self, wanted: ClientFrame) {
    eventually(|| {
        let seen = self.frames().contains(&wanted);
        async move { seen.then_some(()) }
    })
    .await;
}

/// Counts the frames the client has sent that satisfy `counted`.
fn count_frames(&self, counted: impl Fn(&ClientFrame) -> bool) -> usize {
    self.frames().iter().filter(|frame| counted(frame)).count()
}
```

(`ClientFrame` derives `PartialEq` and `Clone`: `src/wire.rs:679`. `eventually` is already imported in `main.rs`.) The eleven identical blocks become `daemon.wait_for_frame(ClientFrame::Mode { viewer: true }).await;` (the two inside a timeout become `tokio::time::timeout(Duration::from_secs(2), daemon.wait_for_frame(ClientFrame::Mode { viewer: true })).await?;`), and the six count expressions use `count_frames`. Other `frames()` closures (the `.position` at `:220`/`:237`, the `:181` quiet-period check, the exact-resize waits that also read the raw output, the three `Input(bytes)` waits at `:170`, `:312`, `:325`, which compare for equality but sit inside larger conditions) stay as they are.

`viewer_toggle_blocks_input_shows_overlay_and_resizes` is three behaviors that share only their setup (spawn, `ALPHA`, `^B v`, viewer frame, `VIEW`). It becomes three tests, each with its own fake daemon:

1. `viewer_terminal_resize_sends_exactly_one_resize_frame` (old `:51-87`; the SIGWINCH pin of spec 3ea; the `^B v` toggle itself sends no `Resize`): setup; raw length before; `resize(90, 24)`; `eventually` raw output grew and a `Resize { cols: 90, rows: 20 }` frame exists; exactly one `Resize` frame (`count_frames`); detach `^B d`, `[detached from s1]`, exit 0, abort the server.
2. `viewer_blocks_input_and_the_overlay_expiry_requests_a_repaint` (old `:88-114` and `:138-147`): setup; `mode_frame_count` taken right after setup; the split mouse report (`\x1b[<0;10`, `;5M`); `x` then `VIEW MODE`; the bracketed paste; `^B r` then `VIEW MODE`; the mouse report again; `eventually` `VIEW MODE` is gone; a `Redraw` frame exists; the `Mode` frame count unchanged (so no blocked key, paste, `^B r` or expiry toggles the mode); no `Release` frame; no `Input` frame; detach, exit 0.
3. `viewer_focus_report_and_picker_round_trip_send_no_mode_frame` (old `:115-137`, plus the old closing asserts on `Release` and `Input`): setup; `mode_frame_count` taken; `\x1b[O`; `^B w`, `a2amx sessions:`, `Esc`; `eventually` the screen has `ALPHA` and `VIEW` and not `VIEW MODE`; the `Mode` frame count unchanged; no `Release` frame; no `Input` frame; detach, exit 0.

The old test's final asserts (no `Release`, no `Input`, `Mode` count unchanged) covered the whole session, so they are kept in both the second and third test (the count was taken before `x` in the old test; test 2 takes it right after setup). What the old test pinned in sequence and the new ones do not: the overlay expiry `Redraw` is no longer preceded by the stage-1 resize (the `Redraw` now can only come from the expiry), and the picker round trip no longer follows an expired overlay. `viewer_focus_report_does_not_show_overlay` (`:352`, focus-in against raw output) and `viewer_picker_switch_and_status_toggle_keep_viewer_attach` (`:465`, no resize and the attach flags) pin the neighbouring behaviors; test 3 alone pins focus-out (`\x1b[O`) forwarding no `Input` and the `Mode` count staying stable over a picker cancel. Known limit: its `!VIEW MODE` screen check runs after the picker repaint, so it is weak; not strengthened here. Hand counts: about 32, 49 and 46 lines; the mouse helper about 61 (fallback if over: the `Input` absence assert as `count_frames(..) == 0`).

`assert_viewer_mouse_is_not_forwarded` reaches about 62 lines with the two methods alone (wait block -9, resize count `let` -5, the `eventually` count -2, the closing resize assert -4).

Low Cohesion: the three mouse tests (`assert_viewer_mouse_is_not_forwarded`, `viewer_team_click_acts_on_release_and_keeps_viewer_mode`, `viewer_mouse_reports_are_dropped_with_and_without_team_rows`) move unchanged (except for the helper adoption) to `tests/attach_cli/viewer_mouse.rs` (`use super::*;`; `mod viewer_mouse;` in `main.rs`), a file for the viewer-mode mouse tests (`mouse_and_resize.rs` and `scroll_and_mouse.rs` cover interactive mode; the cluster uses only `main.rs` items). The architect expects the `:1` row to clear as it did for `attach_session.rs` in 3j136, but the scan decides: if the row stays on `viewer.rs`, it becomes a false-positive candidate (row 24), not a further split.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `:1` Low Cohesion, `:51` (103), `:561` (82) | `findings.tsv` | probed |
| 11 identical `Mode { viewer: true }` wait blocks in `viewer.rs`, none elsewhere | `rg -U` with `\s*` indentation | probed (consultant) |
| `ClientFrame` derives `Debug, Clone, PartialEq, Eq` | `src/wire.rs:679-680` | read |
| `eventually` is imported in `main.rs` and panics after 10 s | `main.rs:24`, `common/mod.rs:397` | read |
| 67 tests in `attach_cli` today | `cargo test --test attach_cli -- --list` | probed |
| Count expressions at `:83 :95 :133 :579 :587 :629` | `rg -U` | probed |
| The old toggle test's `x`, paste and `^B r` waits expect `VIEW MODE`, so they hold in a test without the stage-1 resize | `viewer.rs:100-110` | read |

## 3. Out of scope

- The other `frames()` closure shapes in `viewer.rs` and every frame wait in the other attach files.
- `viewer_idle_switches_once_and_toggle_redraws_after_overlay` (69 lines, below the limit), `src/viewer.rs`.

## 4. Acceptance

- `cargo test --test attach_cli -- --list`: 67 before, 69 after (one test becomes three; the move changes no count); the old name gone, the three new names present.
- `cargo test --test attach_cli` passes (run twice); `rg -n "fn wait_for_frame|fn count_frames" tests/attach_cli` lists one definition each.
- Whole-tree scan `scripts/codescene-count.sh compare target/scratch/cand-3j138 target/scratch/cand-3j139`: the two Large Method rows gone; the Low Cohesion row gone (or recorded as a candidate, see §1); no row added anywhere.
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- Tester mutation pass (a mutant that deletes an assertion is `unobservable`): `wait_for_frame` waits for `viewer: false` (killed by any viewer test); `count_frames` counts every frame (killed by test 1's exactly-one count); test 1's expected count 1 to 2; test 2's expected `Redraw` replaced by `Detach`, and its mode-count expectation changed to `+1`; test 3's mode-count expectation changed to `+1`; `assert_viewer_mouse_is_not_forwarded`'s expected resize count off by one; product-side (scratch snapshot, bounded): `src/attach/model.rs` viewer keypress toggles back to interactive (test 2 must kill it through the `Mode` count) and the overlay expiry stops sending `Redraw` (test 2).

## Amendment 1 (architect, after the first scan)

The whole-tree scan of the first implementation (`target/scratch/cand-3j139` against `cand-3j138`) cleared both Large Method rows (329 to 329 only because it added two rows): two new Code Duplication rows at `viewer.rs:88` and `viewer.rs:146`, the tests 2 and 3 of §1, which both end in the same three asserts. The spec asked for those asserts in both tests, so the duplication is the spec's own: it is the same domain rule ("a viewer forwards nothing") stated twice. The Low Cohesion row at `viewer.rs:1` did not clear; per §1 it becomes a false-positive candidate (row 24), no further split.

Change (scope: `tests/attach_cli/viewer.rs` only): add one private helper in `viewer.rs`, above test 2:

```rust
/// A viewer forwards nothing to the session: no `Release` or `Input` frame, and no `Mode` frame beyond the `mode_frame_count` taken once the viewer was on.
fn assert_viewer_forwarded_nothing(daemon: &FakeDaemon, mode_frame_count: usize)
```

with the body being the three asserts of test 3 today (the `Mode` count equal to `mode_frame_count`, no `Release`, no `Input`, each with its current failure message built from `daemon.frames()`). Tests 2 and 3 call it in place of their three asserts. Test 2 keeps its `Redraw` assert (which reads its own `frames`). Nothing else changes; the helper has two callers now, and the three viewer mouse asserts (`viewer_mouse.rs`) say something different (`Input` only, message "mouse frame") and stay.

Acceptance addition: the scan compared to `cand-3j138` shows no Code Duplication row added on `viewer.rs`. If a row remains after the helper, report it with the lines `cs` names; do not extend the helper to the setup block without a new amendment. The hand counts of §1 drop by about 14 lines each for tests 2 and 3.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0 BLOCKED, 1 amendment (architect-initiated after the first scan).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The split lost a pin: the old `Mode` count covered every action, the new tests 2 and 3 would have covered only the picker and focus report | Test 2 takes the count right after setup and asserts it unchanged |
| Draft review | consultant | "9 identical wait blocks" was true only at one indent; 11 exist (two inside `tokio::time::timeout`) | Claim corrected, all 11 adopted |
| Draft review | consultant | Test 1's name was wrong (the toggle sends no `Resize`; the one `Resize` comes from the terminal resize) and too long for rustfmt | Renamed `viewer_terminal_resize_sends_exactly_one_resize_frame` |
| Draft review | consultant | Mutation list mapped mutants to the wrong tests; one mutant mutated the test, not the code | Mutation list rewritten per test |
| Architect scan | architect (Sonnet 5.5) | The spec's own design asked for the same three asserts in tests 2 and 3, adding two Code Duplication rows (an architect miss in the spec) | Amendment 1: one `assert_viewer_forwarded_nothing` helper with two callers |
| Architect scan | architect | The `:1` Low Cohesion row stayed after the mouse tests moved (the spec had named this fallback) | False-positive candidate row 24 |
| Tester pass | tester (gpt-5.6-luna) | First baseline used `--exact` with unqualified names and ran 0 tests; disclosed and redone with substring filters | Recovered |

Times: not measured for this spec.

Mutants (tester, 13 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): killed: `wait_for_frame` waiting for the wrong frame; `count_frames` ignoring its predicate; test 1's expected count and expected resize rows; test 2's `Redraw` replaced by `Detach`; the helper's `Mode` count `+1` (killed by tests 2 and 3 independently); the mouse helper's expected resize count; both `tokio::time::timeout` adoptions; product-side, a viewer key toggling back to interactive, and the overlay expiry not sending `Redraw` (both killed by test 2). Survivors, both `unobservable`: the helper's `Input` matcher narrowed (no test makes a viewer forward input), and test 3 without the focus-out report (a removed step). No ledger rows. Not pinned by the split tests, and recorded as accepted: the stage-1 resize before the overlay sequence, and the picker round trip after an expired overlay.

CodeScene: 329 to 327; both `viewer.rs` Large Method rows cleared; the Low Cohesion row remains (candidate 24). Tags: `engineering`: two `FakeDaemon` methods replacing eleven hand-written wait blocks and six count chains, a toggle test split along its three behaviors, and one assertion helper for a rule stated in two tests; the move of the mouse tests to `viewer_mouse.rs` is `engineering` as a topic split but did not clear its target row. Design read: one responsibility per method and per test; no pass-through helper.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
