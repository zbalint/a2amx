# Spec 3j136: the `new --harness claude` tests get their own module and one capture helper, and the backpressure test reuses the shared frame helpers

## 0. Status

LOCKED. Context `a2amx-attach-session-claude-new-3j136-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `72696c2` (spec 3j135). Scan baseline: `target/scratch/cand-3j135` (336 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/attach_session.rs`, `tests/attach_cli/main.rs` (one `mod claude_new;` line), new file `tests/attach_cli/claude_new.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other test files, `tests/common/`.

Public test seams, unchanged: the `a2amx` binary (`new`, `attach`), `Client`, `Request`/`Response`, and the wire frames. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j135/findings.tsv:66-68`: `attach_session.rs` carries Low Cohesion (`:1`) and two Large Methods (the CodeScene limit is 70 lines): `claude_new_wires_mcp_and_optional_peer_authorization` (`:250`, 86 lines) and `output_during_backpressured_snapshot_reaches_live_attachment_without_redraw` (`:398`, 122 lines).

- The file mixes three subjects: attach and detach behavior, what `a2amx new --harness claude` hands the child (`:250` and `:339`), and one wire-level regression (`:398`). The two `claude_new_*` tests and their file-polling helper `wait_for_file` (`:237`, used only by those two tests, three call sites) are one subject.
- Both `claude_new_*` tests run the same invocation: `new --detach --harness claude --no-channel [flags] -- sh -c 'printf "%s\n" "$@" >"$OUT"; sleep 30' sh`, then read the captured arguments. It is written three times.
- The backpressure test repeats frame plumbing that `common` already has (`fake_recv_frame`, `fake_send_frame`, imported in `main.rs`) and builds a `NewSession` field by field that `common::new_session` already builds.

Target shape:

1. New module `tests/attach_cli/claude_new.rs` (`mod claude_new;` in `main.rs`) holding both `claude_new_*` tests and `wait_for_file`, moved unchanged in name, plus one helper:

```rust
/// A prepared `a2amx new --detach --harness claude --no-channel <flags>` whose child writes its arguments, one per line, to the returned capture file.
fn claude_new_capture(home: &Path, flags: &[&str]) -> anyhow::Result<(Command, tempfile::NamedTempFile)>
```

   The helper makes the capture file in `home`, builds the `Command` for the binary (`cli_args`, `OUT` set, stdin null) and returns it unrun. The first test runs it twice (no flags; `--no-authorize-peers`) and reads the files with `wait_for_file`; the second adds `.current_dir`, `CLAUDE_CONFIG_DIR` and `HOME` and runs it. `run_binary` is not used by these tests afterwards (it keeps its other callers; probe at acceptance).
   The helper puts `flags` after `--no-channel` and before `--`; the child script is copied from the code (`"printf '%s\\n' \"$@\" >\"$OUT\"; sleep 30"` as written at `attach_session.rs:265`), not retyped. The capture file is returned so the caller keeps it alive until the child has written.
2. In the backpressure test (stays in `attach_session.rs`):
   - The Python child script becomes a `const` directly above the test, outside the function (a const inside the body still counts toward its lines).
   - The session request is `NewSession { cols: 512, rows: 512, ..common::new_session(Some("render-regression"), &["python3", "-c", SCRIPT, &gate_path.to_string_lossy()]) }`.
   - The slow-reader attach moves out as `async fn slow_attachment(addr: SocketAddr, home: &Path, session: String) -> anyhow::Result<TcpStream>`: a connection with a 16 KiB receive buffer that has said hello and attached (the two-request loop and the 7-field `Attach` request, as now). This extraction is required, not conditional: it is one named unit (`:459-460` already describes it as such), and the hand count without it is about 85 lines, with it about 61.
   - Frames are read with `fake_recv_frame` and written with `fake_send_frame`, including the final Detach (`fake_send_frame(&mut attachment, &ClientFrame::Detach.encode())`; the `encode_frame` import at `:400` goes). **`fake_recv_frame` returns `Ok(None)` on EOF where the old `read_u32` failed: in both read loops a `None` is a test failure** (`.await?.context("attachment closed")?`), never a `break` or a success, or the test passes on the regression it guards.
   - `SocketAddr` comes in through `use std::net::SocketAddr;` in the test file if `super::*` does not provide it.
   - If the function is still over 70 lines, report the count; the row then goes to `docs/cs-false-positive-candidates.md` (architect) with its reason, not a further split.
3. `:1` Low Cohesion: expected to clear once the two `claude_new_*` tests leave (`docs/cs-false-positive-candidates.md` row 18 records that it appeared when the status-line test was added). If it stays, the architect keeps row 18 and says so; it is not a reason to move more code. The architect updates or closes row 18 in the acceptance commit.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows at `:1`, `:250` (86), `:398` (122); limit 70 | `target/scratch/cand-3j135/findings.tsv:66-68`, smallest Large Method row in the file is 70 | probed |
| `wait_for_file` has three call sites, all in the two `claude_new_*` tests; the name matches nothing else (`wait_for_file_bytes` in `chunked_input.rs` is a different function) | `attach_session.rs:271,321,378`; `rg wait_for_file tests` | probed |
| The three test names appear in no other file | `rg` over the tree outside `target` and `docs/specs` | probed |
| `common::new_session` yields `cols 40`, `rows 10`, `Harness::Generic`, `deliver Some(Hold)`, other fields empty or `None`: the backpressure test sets exactly `cols`, `rows`, `name`, `argv` and the same rest | `tests/common/mod.rs:30-48`, `attach_session.rs:424-445` | read |
| `fake_recv_frame` returns `None` on a clean EOF and an error on any other failure; `fake_send_frame` writes a `u32` length then the payload, the encoding `encode_frame` produces | `tests/common/mod.rs:474-492` | read |
| `fake_recv_frame`, `fake_send_frame`, `Command`, `Stdio`, `Path`, `TcpStream` are in scope through `main.rs`; `SocketAddr` and `a2amx::daemon::Daemon` are not | `main.rs:5-25` | read |
| The old `read_u32` read turns EOF into an error; `fake_recv_frame` returns `Ok(None)` | `attach_session.rs:483,500`; `common/mod.rs:478` | read |
| `--list` shows 64 tests: 63 `#[test]` attributes in `tests/attach_cli` plus one in `tests/common/fake_discord.rs`, compiled in through `#[path]` | consultant count, cached test binary `--list` | probed |

## 3. Out of scope

- Merging the first test's mixed content into several named tests: they pin one behavior each already (the argument vector with and without peer authorization; the status-line chain).
- The other attach files' Large Methods (`list_and_messages.rs`, `picker.rs`, `viewer.rs`, `mouse_and_resize.rs`): later specs.
- `run_binary`'s other callers.

## 4. Acceptance

- `cargo test --test attach_cli` passes; `cargo test --test attach_cli -- --list` shows the same 64 tests as before (names unchanged, two of them now under `claude_new::`).
- Whole-tree scan, `scripts/codescene-count.sh compare target/scratch/cand-3j135 target/scratch/cand-3j136`: the three `attach_session.rs` rows at `:1`, `:250` and `:398` are gone, or `:398` is named in the report with the line count it ended at; no row is added anywhere (judged by file, line and category).
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- The tester's mutation pass (checksum of the diff before and after) breaks each of: the capture helper's flag list (`--harness`, `--no-channel`), the `OUT` environment, `--no-authorize-peers` reaching the second run, the `CLAUDE_CONFIG_DIR` and `HOME` settings, the `slow_attachment` receive-buffer size, the reading of the snapshot in the backpressure test, and `None` from `fake_recv_frame` treated as `break` or success in the data loop (must be killed).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | `fake_recv_frame` returns `Ok(None)` on EOF where the old `read_u32` failed, so a natural rewrite (`while let Some`, `else { break }`) would let the backpressure test pass on the regression it guards | spec requires `.context("attachment closed")?` in both loops; the tester ran the `None` to `break` mutant (survives, no seam, ledger row) |
| draft review | consultant | the `slow_attachment` extraction was written as conditional; the hand count (about 85 lines without it, 61 with) makes it certain | made a required step; the function ended at 65 lines |
| draft review | consultant | `slow_attachment(daemon, ..)` needed a type `main.rs` does not import | signature takes `SocketAddr`; claim row corrected |
| draft review | consultant | const placement ambiguous (a const inside the body still counts); Detach write left unnamed; the spec quoted the child script differently from the code; no fallback for the `:1` Low Cohesion row; `docs/cs-false-positive-candidates.md` row 18 not mentioned | all folded in; row 18 withdrawn in this commit |
| tester pass | tester (luna) | no problems found in the diff; 15 mutants, 6 killed, 9 survived | survivors classified below |
| architect review | architect | no problems found; whole-tree scan 336 to 333 (`attach_session.rs`: two Large Method rows and Low Cohesion cleared), nothing added | |

Times: not measured for this spec.

Mutants (tester, 15 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged before and after): 6 killed (harness generic; `--no-channel` dropped; `OUT` pointed elsewhere; flags after `--`; `--no-authorize-peers` omitted; `CLAUDE_CONFIG_DIR` dropped; needle changed) and 9 survived. Equivalent or unobservable: `current_dir` and `HOME` dropped in the status-line test (the explicit `CLAUDE_CONFIG_DIR` decides; both only isolate the test from the real home), `wait_for_file` `==` to `>=` (the following `assert_eq!` on the line count still rejects extra lines), `viewer: false` to `true` (only the output is asserted). Gap: a 1 MiB receive buffer, a one-pair snapshot and no `yield_now` all survive; nothing asserts the snapshot was backpressured (old code had the same lines; ledger row). No seam: `None` as `break` in the data loop (ledger row).

CodeScene: `engineering` changes: the two `claude_new_*` tests and `wait_for_file` moved to the module that names their subject, one capture helper for three identical invocations, `slow_attachment` as the named unit its own comment already described, shared `fake_recv_frame`/`fake_send_frame`/`common::new_session` instead of hand-written copies. Design read: no change exists only to clear a finding; the stricter EOF handling (`None` is an error) is the one behavior change and it can only make the test fail more often.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
