# Spec 3ij: `Client::attach` takes a `Size` and an `AttachMode`, not a row of loose scalars

## 0. Status

LOCKED after consultant review m_10253 (findings applied; no second review: the one shape change, a single `attach` method, is the consultant's own recommendation). Context `a2amx-3ij-client-attach`. Location `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog batch B (consultant REPORT m_10166) and the design question answered in m_10250. A behaviour-preserving refactor of the client library's attach API; the wire JSON does not change.

Scope (may edit): `src/client.rs`, `src/attach.rs`, the test files that call `Client::attach`, `attach_status` or `attach_viewer` (22 files under `tests/`, section 3) and the crate-root `tests/<crate>/main.rs` files that need the new imports for their submodules.
Does not touch: `src/wire.rs` (the `Request::Attach` fields stay), `src/daemon/*`, `src/emulator.rs`, `src/attach/*` other than the one call site in `src/attach.rs`, CHANGELOG (the Rust library API is internal under AGENTS.md "Versioning"; CLI, wire and MCP do not change).

## 1. Why

`src/client.rs:143-188`: `attach`, `attach_status` and `attach_viewer` differ only in the triple (`viewer`, `status`, `top_rows`) they pass to the private `attach_with_status`, which takes eight arguments under `#[allow(clippy::too_many_arguments)] // Locked attach API keeps status and viewer parameters explicit.` The two bools can express `viewer = true, status = false`, which no caller means and the daemon never expects: the valid combinations are exactly three modes. CodeScene reports Excess Arguments on all four methods, Code Duplication across the three wrappers and Primitive Obsession in the file. A reader has to learn the valid combinations from three method bodies.

Target shape (the consultant checked the sites and the types):

- Reuse `crate::emulator::Size { cols, rows }` (`emulator.rs:15`, `Debug, Clone, Copy, PartialEq, Eq`) as the PTY size argument. It is already imported by `session`, `daemon/serve`, `daemon/attach` and `daemon/launch`. Do not reuse `attach::Viewport` or `Geometry`: `Viewport.rows` is the terminal height while attach sends `viewport.pty_rows(requested_top)`, and `client` must not depend on `attach::model`.
- `pub enum AttachMode { Plain, Status { top_rows: u16 }, Viewer { top_rows: u16 } }` in `src/client.rs`, deriving `Debug, Clone, Copy, PartialEq, Eq`, with a doc line per variant: `Plain` is a raw attach with no status line, `Status` is an interactive attach that reserves `top_rows` rows for the status line, `Viewer` is a read-only attach (`wire` `viewer`).
- ONE method: `pub async fn attach(mut self, session: &str, force: bool, size: Size, mode: AttachMode) -> anyhow::Result<Attachment>`: builds `Request::Attach` with one `match mode`: `Plain` gives `status: false, top_rows: 0, viewer: false`; `Status { top_rows }` gives `status: true, top_rows, viewer: false`; `Viewer { top_rows }` gives `status: true, top_rows, viewer: true`. The rest of the body is today's `attach_with_status` unchanged. No thin wrapper: a plain-attach wrapper would be a one-line pass-through (AGENTS.md Engineering standard), and every plain call site is rewritten anyway.
- `attach_status`, `attach_viewer`, `attach_with_status` and the `#[allow]` with its comment are deleted. In `src/attach.rs:100-119` the `if viewer { attach_viewer(..) } else { attach_status(..) }` becomes `let mode = if viewer { AttachMode::Viewer { top_rows: requested_top } } else { AttachMode::Status { top_rows: requested_top } };` and one `client.attach(session, force, Size { cols: viewport.cols, rows: viewport.pty_rows(requested_top) }, mode)`.
- Tests: `.attach(&id, false, 40, 5)` becomes `.attach(&id, false, Size { cols: 40, rows: 5 }, AttachMode::Plain)`; `.attach_status(s, f, c, r, t)` becomes `.attach(s, f, Size { cols: c, rows: r }, AttachMode::Status { top_rows: t })`; `.attach_viewer(..)` likewise with `Viewer`. Rewritten mechanically with `ast-grep --rewrite` (AGENTS.md rule 23) using patterns with exactly 4 (plain) or 5 (status, viewer) arguments, which skip the unrelated `attach(&self)` of the fixture in `tests/bridge.rs`. Imports: multi-file test crates use `use super::*;` in submodules, so `a2amx::emulator::Size` and `a2amx::client::AttachMode` are added once in each crate root `tests/<crate>/main.rs` that needs them, never twice (a duplicate `use` is E0252; several roots already import `Size`); single-file tests add them at the top. `cargo fmt` reflows the lines.

Rejected: A) a private enum only (leaves three flagged public methods); keeping `attach` as a plain wrapper next to `attach_as` (a pass-through); reuse of `Viewport`/`Geometry`; an `AttachRequest` struct with `Default` (re-admits the invalid combination unless the mode is an enum inside it, and has the most verbose literals); changing `attach::run`'s `(cols, rows)` arguments (a separate finding, out of scope); `force: bool` stays (one named flag).

## 2. Pins and acceptance

No behaviour changes. Nothing pins what the client sends per mode today: `tests/wire/requests.rs` and `visibility.rs` serialize `Request::Attach` literals directly, not through `Client`, so "tests/wire pass untouched" proves nothing about the client. The mode-to-fields mapping must produce exactly these JSON forms (with `skip_serializing_if`): Plain `{"type":"attach","session":S,"force":F,"cols":C,"rows":R}`; Status, top 0: Plain plus `,"status":true`; Status, top t: also `,"top_rows":t`; Viewer: `,"status":true` (and `,"top_rows":t`) `,"viewer":true`.

Existing killers (consultant read): swapping Status and Viewer, or Status sending `viewer: true`, or swapping the modes in `src/attach.rs`: `tests/attach_cli/viewer.rs` and `mouse_and_resize.rs:29` (the fake daemon records `viewer`). Probable survivors, so pins are written first and shown PASSING on the current code (contract tests): (1) a real-daemon test that a viewer attach receives a Status frame (kills Viewer sending `status: false`); (2) a real-daemon test that a plain attach receives no Status frame, only Data frames (kills Plain sending `status: true`; the daemon sends one status frame at attach loop start, `daemon/attach.rs:203`); (3) a library test with `top_rows = 1` for Status and for Viewer that asserts `Attachment::top_rows()` equals the negotiated value (kills `top_rows` dropped). The developer places them in the existing attach test files next to their neighbours (`tests/daemon/attach_streams.rs`, `tests/daemon/status_reporting.rs`), reads those files first and reports which pins already exist instead of duplicating them. Tester mutants (scratch): swap `Status` and `Viewer` in the match; `Plain` sending `status: true`; `Status` sending `viewer: true`; `Viewer` sending `status: false`; `top_rows` dropped for `Status` or `Viewer`; in `src/attach.rs` swap the two modes or pass `Plain`. Each must fail a named test or be classified.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `rg -n '\.attach_(status|viewer)\(|attach_with_status' src tests` and `rg -n too_many_arguments src` print nothing (the unrelated `attach_viewers` of the fake daemon in `tests/attach_cli`, test function names containing `attach_viewer`, and `tests/common/mod.rs`'s own `#[allow(clippy::too_many_arguments)]` stay; the two strings "attach_viewer did not set viewer mode" and "attach_viewer wrote an unexpected frame" in `tests/attach_cli/viewer.rs` are reworded to "viewer attach"); the wire JSON is unchanged (`tests/wire/` pass untouched, and the new pins show the client sends what the daemon expects); whole-tree cs not above the last accepted count (819 or lower, measured by the architect); `src/client.rs` loses the Excess Arguments findings and the duplication, or the spec records what remains (the single `attach` has four parameters besides `self`; `cs delta` decides). Design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| 89 test call sites in 22 files (plain 67 in 21 files, status 15 in 3, viewer 7 in 5; the 70 matches of `\.attach\(` include 3 `attach(&self)` calls on the fixture in `tests/bridge.rs:99,364,384`) plus `src/attach.rs:102,112`; every test call is a single-line literal shape | `rg -c` per method, consultant | probed |
| `Size` is `Copy` and already imported by other src modules | `emulator.rs:15` | read |
| `Request::Attach` fields and serde attributes stay | `wire.rs:193-204` | read |
| The only production callers are `src/attach.rs:102` and `:112` | `rg "attach_status\|attach_viewer" src` | probed |
| Valid combinations are the three modes | daemon `Request::Attach` handling in `daemon/serve.rs:82` and `daemon/attach.rs` | read: the daemon does not treat `viewer && !status` specially (`daemon/serve.rs:82-104` passes both; `daemon/attach.rs:254` `if !self.status`) |

## 4. Out of scope

`attach::run`'s argument list; `wire::Request::Attach`; the daemon half; any other `(cols, rows)` pair; `force` as a bool.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer (senior) Gemini 4 Hydrogen Medium for planning, working and advisor; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| tester pass | tester (deepseek) | claimed the spec miscounted callers (`src/attach/state.rs:89`); withdrawn in an addendum: that line calls the unchanged `open_attachment` helper, not `Client::attach` | no change; it explains why the Viewer branch is reachable from picker switches (mutant M9 killed there) |
| tester pass | tester | spec pin (2) (plain attach gets no Status frame) was not added as a new test | accepted: existing killer `tests/daemon/status_reporting.rs` legacy plain-attach block (watches 2.5 s, asserts no Status frame); tester mutant M2 killed |
| design read | consultant (Opus 5.5) | developer's report named `attach_streams.rs:125-128` as pin (2) coverage; it is vacuous for that mutant (the snapshot Data frame precedes the first Status frame in `daemon/attach.rs`) | record corrected here; the killer is the status_reporting block above |
| design read | consultant | Excess Arguments = 5 on `attach` (counts `self`) | accepted, tagged `engineering`: session, force and size are distinct domain inputs; grouping them would be cs-driven (spec rejected it) |
| design read | consultant | nit: `AttachMode::Viewer` doc does not say it also sets `status: true`; the viewer pin passes `force=true` for both attaches | left; optional follow-up |

Change tags: one `attach(session, force, size, mode)` with `AttachMode`, removal of `attach_status`, `attach_viewer`, `attach_with_status` and the `#[allow]`, the mechanical call-site rewrite (89 calls, paired 1:1 by the tester), the two new pins: engineering. No cs-driven change. Tester: 11/11 mutants killed, 5/5 reruns of both new pins green. Whole-tree cs 819 -> 815. Follow-up candidate: `attach::run(home, attach_options, session, force, cols, rows)` still has loose cols/rows.
