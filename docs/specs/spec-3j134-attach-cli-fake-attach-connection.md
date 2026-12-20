# Spec 3j134: the attach CLI tests' fake daemon serves one attach connection as a value, not two five-argument functions

## 0. Status

LOCKED. Context `a2amx-attach-cli-fake-attach-3j134-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `3ad66ac` (spec 3j133, pushed). Scan baseline: `target/scratch/cand-3j133` (343 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/main.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), every other file in `tests/attach_cli/`, `tests/common/`, `FakeDaemon`'s fields and its public methods (`new`, `with_top_rows`, `set_refuse_attach`, `attach_viewers`, `frames`, `schedule_data_after`, `scheduled_data_after`, `hide_session_teams`), `fake_connection`'s other arms, `run_fake_daemon`, `start_fake_daemon`, `fake_team`, `fake_sessions`, `fake_status`.

Public test seams, unchanged: the real `a2amx` binary under a PTY talking to the fake daemon over TCP; the tests observe `daemon.frames()`, `daemon.attach_viewers()`, `daemon.early_switch` and the PTY screen. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j133/findings.tsv:71-75`, five rows in `tests/attach_cli/main.rs`: `:247` Excess Number of Function Arguments (`fake_attach`, 5), and at `:302` Bumpy Road Ahead (bumps = 2), Complex Method (cc = 12), Deep, Nested Complexity (depth 4) and Excess Number of Function Arguments (5) on `fake_serve_detach`.

One cause: the state of one attach connection (the stream, the daemon, the session, the rows the client asked for and the rows the daemon grants) is threaded through two functions as positional arguments, and the second function's loop, which handles a deadline-driven data push, a frame record, two frame kinds and a special first-detach case, sits in one body. `fake_attach` and `fake_serve_detach` have one caller each (`fake_connection` and `fake_attach`), both private to this file.

Target shape: one value for the connection, three small methods.

```rust
/// One attach connection on the fake daemon.
struct FakeAttach<'a> {
    stream: &'a mut TcpStream,
    daemon: &'a FakeDaemon,
    session: &'a str,
    /// The rows the client asked for until `run` has granted them, then the granted rows.
    top_rows: u16,
    /// When the scheduled data push is due, until it has been sent.
    data_due: Option<Instant>,
}

impl FakeAttach<'_> {
    async fn run(mut self, viewer: bool) -> anyhow::Result<()>
    async fn next_payload(&mut self) -> anyhow::Result<Option<Vec<u8>>>
    async fn handle_frame(&mut self, frame: ClientFrame, attach_number: usize) -> anyhow::Result<bool>
    fn label(&self) -> &'static str
}
```

- `fake_connection`'s `Request::Attach` arm builds `FakeAttach { stream: &mut stream, daemon: &daemon, session: &session, top_rows, data_due: None }` and returns `.run(viewer).await`. `fake_attach` and `fake_serve_detach` are removed.
- `run`: the old `fake_attach` body in the same order: refusal (sends `session refused`, returns), the viewer record, `attach_count`, granted rows (`forced_top_rows.unwrap_or(top_rows)`, stored in `self.top_rows`), the `s2`/`old_open` early-switch flag, `AttachedTop`, the greeting `Data`, the `Status` frame, the `s1` `old_open` store, then `self.data_due = daemon.scheduled_data_after().map(|delay| Instant::now() + delay)` and the frame loop: `while let Some(payload) = self.next_payload().await? { let frame = ClientFrame::decode(&payload)?; record it in daemon.frames; if self.handle_frame(frame, attach_number).await? { break; } }`.
- `next_payload`: while `data_due` is `Some(deadline)`, `tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), fake_recv_frame(self.stream))`; on a payload return it; on the timeout send `ServerFrame::Data(b"scheduled daemon data".to_vec())`, set `data_due = None` and wait again; with `data_due` `None`, `fake_recv_frame(self.stream)` directly. Same observable behavior as the old `data_sent` flag.
- `handle_frame`: `Redraw` sends the repaint (`\x1b[2J\x1b[{top_rows+1};1H\x1b[?1000h{label}\n`); `Redraw` sends the repaint and returns `false`; `Detach` is the old branch (`s1` and `attach_number == 1`: `late old frame`, 300 ms sleep, `old_open = false`; otherwise `Detached("done")` and `done.notify_one()` when `stop_on_detach`) and returns `true`; any other frame returns `false`. All text, order and timing as before.
- `label`: `if self.session == "s1" { "ALPHA" } else { "BETA" }`, used by the greeting and the redraw (two callers).

Fallback for `run` (consultant, pre-lock): `run` is the old `fake_attach` body plus a net +1 branch, and a function at cc 9 is flagged. If the scan shows a Complex Method row on `run`, replace the two poisoned-lock `match`es in `run` with `.lock().unwrap_or_else(std::sync::PoisonError::into_inner)` (fewer branches and clearer; this is an engineering change, not a metric trick). `FakeDaemon`'s own methods keep their form (out of scope). `attach_number` stays a parameter of `handle_frame` (two arguments besides `self`), and `session`/`top_rows` stay fields.

Alternatives rejected: a request struct for `fake_attach`'s arguments only (moves the count, leaves the loop); making the free functions methods of `FakeDaemon` (the daemon is shared state, the connection's stream and granted rows are not); moving the fake daemon into `tests/common` (single user, a later spec if another test needs it); flattening the loop with a macro.

## 2. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the five rows | `target/scratch/cand-3j133/findings.tsv:71-75` | read |
| 2 | `fake_attach` has one caller (`fake_connection`, `main.rs:233`), `fake_serve_detach` one (`fake_attach`, `main.rs:298`); neither is named anywhere else | `rg -n "fake_attach\|fake_serve_detach" tests` | probed |
| 3 | `start_fake_daemon` has 18 callers in sibling files (`mouse_and_resize` 4, `failed_switch` 2, `viewer` 12) and `run_fake_daemon` 2 (`attach_session.rs:535`, `status_and_team_line.rs:383`) besides its own definition and `start_fake_daemon`'s call in `main.rs`; they use none of the functions removed | `rg -n "start_fake_daemon\|run_fake_daemon" tests` | probed |
| 4 | tests observe the fake through `daemon.frames()`, `daemon.attach_viewers()`, `daemon.early_switch` (`attach_session.rs:544`), `daemon.attach_count` (`status_and_team_line.rs:389`, which also uses `FakeDaemon::new` at `:382`), `set_refuse_attach` (`failed_switch.rs`), `schedule_data_after` (`mouse_and_resize.rs:87`, `viewer.rs:270`), and the text `scheduled daemon data` (`mouse_and_resize.rs:113`, `viewer.rs:276`) | `rg -n` over `tests/attach_cli` | probed |
| 5 | `fake_serve_detach` records every decoded client frame before matching it, and sends the data push only before the first frame that arrives after the deadline | `main.rs:302-370` | read |
| 6 | `tests/attach_cli` lists 64 tests, the change keeps 64 | `cargo test --test attach_cli -- --list` | probed |
| 7 | `fake_recv_frame` and `fake_send_frame` take a concrete `&mut TcpStream`, so `fake_recv_frame(self.stream)` reborrows | `tests/common/mod.rs:474`, `:487` | read |
| 8 | the only observer of `late old frame`, the 300 ms sleep and the `early_switch` flag is `switch_waits_for_old_attachment_eof_with_delayed_fake_daemon`, which asserts `early_switch` stays false (`attach_session.rs:526-548`); no test asserts the text `late old frame` appears or not (`rg "late old frame" tests/attach_cli` finds `main.rs` only) | read, probed | 
| 9 | the lowest Complex Method row in the scan is cc = 9 (one row; eight at 10), so a function at cc 9 is flagged; the old `fake_attach` has no cc row, so its cc is at most 8 | `findings.tsv` | probed |

## 3. Out of scope

`FakeDaemon` and its methods, `fake_connection`'s `Hello`, `List` and unsupported arms, the other test files, the poisoned-lock `match` pattern repeated in `FakeDaemon`'s methods (no finding), any change to frame text, sleep durations, the data-push text or the order of sends.

## 4. Acceptance

- `cargo test --test attach_cli` passes twice (64 tests, names unchanged); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`; `rg -n "#\[allow|NOSONAR|nosemgrep" tests/attach_cli` adds nothing.
- `rg -c "fn fake_attach|fn fake_serve_detach" tests/attach_cli/main.rs` is 0; `rg -n "struct FakeAttach|impl FakeAttach" tests/attach_cli/main.rs` lists the type and one impl.
- Whole-tree scan against `cand-3j133`: the five rows cleared, nothing added. A residual or new row is read and recorded; if a row is introduced it is fixed or the spec reverted before any push (3j131 lesson: a row a spec introduces is not carried).
- Mutant classification fixed up front (the fake is the instrument; a mutant that only makes the client-bug detector detect less cannot fail a test): `late old frame` not sent, the 300 ms sleep removed and the `early_switch` flag never set are `unobservable` (the only observer asserts the flag stays false, so each can only keep it false); the `granted rows not stored back` mutant is expected to survive unless the tester finds a row-position assertion, and is then classified `gap` or `unobservable` with the file named. The tester records them as classified, not as new debt, unless it finds an observer. `attach_count` incremented before the refusal check is a mutant the `status_toggle_reattaches_to_resize_the_session` test can kill.
- Tester pass in a scratch snapshot, mutants of the fake (the old and the new file each, where the old shape has the line): `Detach` for the first `s1` attach no longer sends `late old frame` or no longer sleeps; the `s2`/`old_open` early-switch flag never set; the scheduled data push never sent; the data push sent once at attach instead of after the deadline; the viewer flag recorded inverted; the refusal check ignored; `forced_top_rows` ignored; the redraw label swapped (`ALPHA`/`BETA`); the granted rows not stored back (the redraw uses the requested rows); the frame record skipped; `done.notify_one()` on every detach. Name the killing test of each or classify the survivor (equivalent, unobservable, no seam, gap). Each test that exercises a fake path (`mouse_and_resize` x2, `viewer` scheduled data, `failed_switch` x2, the `early_switch` test, `status_toggle_reattaches_to_resize_the_session`) passes alone twice. The tester uses `ulimit -S -u` only (never plain `ulimit -u`), runs each mutant from inside the scratch snapshot (`cd` there, `touch` the mutated file), deletes only paths it created, and leaves the owner's `AGENTS.md` alone.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | Three listed mutants (`late old frame`, the 300 ms sleep, the early-switch flag) cannot fail by construction: the only observer asserts the flag stays false, so weakening the fake can only keep it false | classified `unobservable` up front in section 4; claim 8 rewritten |
| draft review | consultant | `run` is the old `fake_attach` plus a net branch and a function at cc 9 is flagged; no fallback was named | the poison-tolerant lock fallback named in section 1 (engineering, fewer branches) |
| draft review | consultant | claim 3 said 17 `start_fake_daemon` callers (18) and named 3 `run_fake_daemon` callers (2 besides the definition); claim 4 omitted `attach_count` (`status_and_team_line.rs:389`) and the test that reads it; claim 7 was unread; `Redraw`'s return was implicit | all corrected; the status-toggle test added to the alone-twice list; `Redraw` returns `false` stated |
| implementation | developer's own `cs review` | `FakeAttach::run` scored cc 10 (Complex Method) | the named fallback applied; the developer replaced all three poisoned-lock `match`es in `run` (spec said two), score 10.0; accepted, same intent |
| tester pass | tester (luna) | first matrix omitted the perl target filenames; second proof passed `--nocapture` before Cargo's `--`; neither credited, a corrected probe proved the source delta first | rerun; no effect on results |
| architect review | architect | no problems found beyond the above; whole-tree scan 343 to 338 (the five `main.rs` rows cleared: Bumpy Road, Complex Method, Deep Nested Complexity, 2 Excess Number of Function Arguments), nothing added | |

Times: not measured for this spec.

Mutants (tester, 18 run, scratch snapshot, soft `ulimit -S -u`, process guard never breached, diff checksum unchanged): 9 killed (scheduled data never sent, scheduled data sent at attach, viewer flag inverted, refusal ignored, `forced_top_rows` ignored, redraw label swapped, frame record skipped, `done.notify_one` on every detach, `Redraw` returning `true`). 9 survived. Survivors: `late old frame` omitted, the 300 ms sleep removed, early-switch flag never set: unobservable (spec-fixed, nothing but a stay-false assertion observes them). Granted rows not stored back: gap. `attach_count` before the refusal, `Detach` returning `false`, `Detached("done")` dropped, `attach_number >= 1`, `data_due` not cleared: no seam. The gap and no-seam rows are in `docs/verification-debt.md`; none is on a security or message-delivery path of the product (the fake daemon is test support).

CodeScene: `engineering` change (a senior would replace two functions that thread one connection's state through five arguments with a value of that connection); the whole-tree count fell 343 to 338, no row added. Design read: `run` still holds the connect sequence and the loop; `next_payload` the deadline-driven push; `handle_frame` the per-frame reply; `label` is used twice.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
