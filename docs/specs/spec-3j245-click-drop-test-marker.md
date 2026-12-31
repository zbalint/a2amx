# Spec 3j245: the dropped-click test waits for child output, not for time

## 0. Status

LOCKED. Scope: `tests/attach_cli/scroll_and_mouse.rs`, only
`mouse_click_reports_are_dropped_without_entering_scroll_mode`. Does not touch: `src/`, other
tests, `docs/`, `AGENTS.md`. Main checkout, branch `develop`. Context
`a2amx-click-marker-3j245`.

## 1. Why

The test runs `stty raw -echo; cat -v`, never waits for the child to be there, sends mouse
reports, sleeps 200 ms twice and then asserts that nothing arrived. A forwarded report that
takes longer than the sleep passes. Its last wait, for `x`, can match any `x` on the screen.

Two other tests were named with it (backlog I38).
`session_mouse_reporting_forwards_wheel_reports` already enters raw mode before printing the
`ready` it waits for (spec 3j242). `attached_input_sets_hold_and_prefix_release_clears_it` pins
that attached input sets the hold, which does not depend on raw mode. Neither changes.

## 2. The test

- The child script becomes `stty raw -echo && printf ready && cat -v`; wait for `ready` after
  attaching.
- After each of the two sends, send a marker the child echoes through `cat -v` and wait for it:
  `M1` after the wheel-down report `\x1b[<65;10;5M`, `M2` after the click press and release. The
  marker travels behind the report on the same stream, so once it is on the screen a forwarded
  report would be there too.
- After each marker wait, assert the screen has neither `[scroll: q to exit]` nor `^[[<`.
- Each send carries whole reports: the client treats a report split across reads as typed bytes
  (a documented shortcut in `src/attach/input.rs`), so keep one `send` per step as above; the
  marker may share it or follow.
- Remove both sleeps and the final `x` send and wait. Detach and exit assertions stay.

## 3. Out of scope

The harness, `wait_for_text`, other tests.

## 4. Acceptance

1. `cargo test --test attach_cli`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check` pass; the changed test passes 20 times in a row.
2. Tester, scratch copy: a change in `src/attach/model.rs` on the path without reserved top rows (near line 226)
   that forwards a click report to a session without mouse reporting makes the test fail at a marker assertion.
3. Architect: CodeScene scan of `HEAD` and of the index, `compare`, adds no finding.

## 5. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| Clicks are dropped by the client when the session has no mouse reporting | the current test and `src/attach/model.rs` | read (consultant: `model.rs`, `src/mouse.rs`) |
| Forwarded input bytes reach the child in the order sent | one `ClientFrame::Input` stream per attach, serialized writes | read (consultant), not probed |
| `cat -v` shows an intact forwarded report as `^[[<`, and nothing else on this screen does; fragments are not detected | `cat -v` output | inferred, not probed |
