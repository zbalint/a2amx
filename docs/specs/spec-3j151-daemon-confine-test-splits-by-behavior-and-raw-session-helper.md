# Spec 3j151: the daemon confine test splits by behavior and the raw control-socket setup becomes named helpers

## 0. Status

LOCKED. Context `a2amx-daemon-confine-3j151-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `731b092` (local; origin/develop is `c08ca9e`). Scan baseline: `target/scratch/cand-3j149` (300 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/daemon/main.rs` (three helpers added; imports adjusted as in §1), `tests/daemon/confine.rs`, `tests/daemon/serve_protocol.rs`. Does not touch: any other file or test (`serve_dispatch_pins.rs` and `attach_streams.rs` keep their Hello blocks).

Public test seams, unchanged: the daemon over `Client` (admin) and a raw TCP socket authenticated with a token (`Hello`, then control requests; the trust verdict and the reply framing). Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j149/findings.tsv`: `tests/daemon/confine.rs:110` Large Method 137 lines (`session_tokens_cannot_confine_and_admin_confine_rejects_invalid_targets`), `tests/daemon/serve_protocol.rs:214` Large Method 70 lines (`serve_exited_and_removed_sessions_close_before_parsing_requests`).

The old `confine.rs` test is three behaviors on one daemon, with a 17-line copy of `common::start_confined_daemon_with_limits(Limits::default())` (same host `host-a`, `bwrap-path` symlink, early return without `bwrap`; only `expect` against `unwrap` differs). Its steps, in order (lines of the base): sender created (:131); `before` list (:139); Hello (:140-145); confine refused (:146-157); list unchanged (:158); admin plain `Created` (:160-163); target created (:164-166); ListAgents: sender `confine == None`, target confine captured (:167-186); reset over the sender's socket, `steps: 1` (:187-203); ListAgents after: confine equal, `auto`, the one `cache` reason (:204-224); nested refused with the exact text (:225-234); `expected new_session` (:235-246); shutdown.

Target shape:

`tests/daemon/main.rs`, directly after `raw_response`, each with a one-line doc comment:
- `async fn raw_send(stream: &mut TcpStream, request: &Request)`: `write_all(&encode_frame(&serde_json::to_vec(request).unwrap()).unwrap()).await.unwrap()`.
- `async fn raw_connect(addr: SocketAddr, token: String) -> TcpStream`: connect, `raw_send(Request::Hello { token })`, `assert_eq!(raw_response(..).await, Response::Ok)`. Used with session and admin tokens, hence the name.
- `async fn agents(client: &mut Client) -> Vec<AgentSummary>`: the `ListAgents` request matched to its `agents` field, panicking on any other response (the same function as `tests/broker/sessions_and_naming.rs:28`; this binary has its own copy because test binaries share only `common`). `AgentSummary` is imported from `a2amx::wire`.
- Imports: `use std::os::unix::fs::{PermissionsExt, symlink};` becomes `use std::os::unix::fs::PermissionsExt;` (the old test was the only `symlink` user); `use a2amx::messaging::{Limits, TeamScope};` becomes `use a2amx::messaging::TeamScope;` (the old test was the only `Limits` user; `daemon_lifecycle.rs` spells its own path); `use std::net::SocketAddr;` is added. `Daemon`, `DaemonConfig` and `PermissionsExt` stay (`daemon_lifecycle.rs`). The developer rechecks every import with clippy.

`tests/daemon/confine.rs`: the old test is replaced by three; each test that calls `common::new_agent` carries `use a2amx::harness::{Deliver, Harness};` in its body (the file convention).
1. `session_token_cannot_confine_a_new_session`: `common::start_daemon()` (the refusal happens in `serve.rs` admit before dispatch; no `bwrap` and no early return), an admin client, `new_agent` named `sender` (`Harness::Generic`, `Deliver::Hold`), `before = list`, `raw_connect`, `raw_send(confine_new_session_request())`, the exact refusal `not permitted for a session token`, `list` equal to `before`, shutdown.
2. `reset_through_a_session_token_keeps_the_confinement_of_the_target`: `start_confined_daemon()` with the usual early return, the admin, `new_agent` `sender`, `raw_connect`, `admin.request(confined_reset_request())` expecting `Created` (target), `agents` for `sender@host-a` (`confine == None`) and `target@host-a` (the confine captured), `raw_send(Request::Reset { session: "target@host-a" })` with `Response::Reset { steps: 1 }`, `agents` again: target confine equal to the captured one, `auto`, reasons exactly the one `cache` reason ("always added by auto"); the auto and reasons asserts stay on the after-read only. The three hand-written ListAgents matches are the `agents` helper.
3. `admin_confine_creates_a_session_and_refuses_nested_and_non_new_session_requests`: `start_confined_daemon()` with the early return, the admin, `Created` for `confine_new_session_request()`, the nested request with its exact refusal, the `Confine { request: List }` request with `expected new_session`, shutdown.

The implicit pin the old test had, "a refusal leaves the session's connection usable" (the reset ran on the socket that had just been refused), is kept by `tests/broker/sessions_and_naming.rs` (many refused requests on one client, :105-150); it is not re-pinned here.

`tests/daemon/serve_protocol.rs`: the four identical session-token Hello blocks at `:186`, `:291`, `:313`, `:388` and the Hello inside `serve_exited_and_removed_sessions_close_before_parsing_requests` (`:233-240`) become `raw_connect`; the control request writes of a `Request` value (`Version`, `List`, others) use `raw_send`; byte frames (`encode_frame(b"invalid")`, `encode_frame(body)`) stay as they are. Test names, order and asserts unchanged. The two sites left in `serve_dispatch_pins.rs:15` and `attach_streams.rs:14,:67` are a recorded follow-up.

Tag: `engineering` (one behavior per test, one setup instead of nine Hello copies and a daemon copy, one `agents` instead of three hand matches). The consultant's design read confirms or reclassifies.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `:110` 137 and `:214` 70, nothing else in these three files | `findings.tsv` | probed |
| Old test steps and lines as in §1 | `confine.rs` | read |
| The daemon copy equals `start_confined_daemon_with_limits(Limits::default())` | `confine.rs:116-130`, `tests/common/mod.rs:63-84` | read |
| `symlink` and `Limits` imports in `main.rs` are used only by the old test | `rg` over `tests/daemon` | read by the consultant, probed by the developer |
| The session-token refusal happens in `serve.rs` admit before dispatch | `src/daemon/serve.rs:53-64` | read |
| The Hello block exists at `serve_protocol.rs:186,236,291,313,388`, `serve_dispatch_pins.rs:15`, `attach_streams.rs:14,67` and once in `confine.rs` (9 outside the helper) | `rg` | probed |
| `daemon` test binary lists 79 tests before; no test names the old test | `cargo test --test daemon -- --list`, `rg` | probed |
| `agents` exists once at `tests/broker/sessions_and_naming.rs:28`; ListAgents is hand-matched in many test files | `rg` | read |
| The reset test's old part (:164-224) is 61 lines and about 72 with its setup if written inline; with `agents` it is about 45 | consultant hand count | developer reports the formatted count |

## 3. Out of scope

Other tests of these files, `serve_dispatch_pins.rs`, `attach_streams.rs`, `common`, adopting `agents` or `raw_connect` in other binaries, any message or request change, merging with `nested_confine_is_rejected_without_closing_daemon_connection`.

## 4. Acceptance

- `cargo test --test daemon -- --list | tail -1`: 81 tests (79 plus two); the old name gone, the three new names present; `cargo test --test daemon` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions.
- Whole-tree scan against `target/scratch/cand-3j149`: the `confine.rs:110` and `serve_protocol.rs:214` rows gone, no row added (especially no new Large Method on the reset test and no duplication pair between the three new tests); if one is added the architect sends it back.
- Mutation pass (tester, scratch snapshot; product mutants each isolated, none on a re-exec path; `src/daemon.rs` `current_exe` near `reset_session` is never mutated):
  - `src/daemon/trust.rs:31` `Request::Confine` moved into the AdminOrSession arm (:23-29): killed by the session-token test (also by `tests/broker/sessions_and_naming.rs`);
  - the refusal text at `src/daemon/serve.rs:58` changed: killed by the session-token test;
  - `Session::confine_info` (`src/session.rs:215`) returns `None`: killed by the reset test's target reads; returning `Some(default)` for an unconfined session: killed by the sender read;
  - `reset_sequence` steps plus one: killed by `steps: 1`; the `control_from` check in `reset_refusal` dropped: reported as surviving (not observable here);
  - the nested check (`src/daemon/session_request.rs:30-32`) removed: killed by the admin test (and `confine.rs:72`); the `expected new_session` check (`:16-18`) removed: killed by the admin test;
  - `plan_confinement` (`src/daemon/launch.rs:104-160`) refusing a plain confine request: killed by the admin test.
  Test-side mutants are reported separately.
- Developer evidence: formatted non-blank line counts of the three new tests and of the `serve_protocol` test before and after, and the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Deleting the inline daemon would leave `symlink` and `Limits` unused in `main.rs`, which fails clippy `-D warnings`; the draft only said "one import if clippy demands" | Spec names the three import changes |
| Draft review | consultant | The reset test written inline would be about 72 lines, a new Large Method row, against "no row added" | An `agents` helper replaces the three hand ListAgents matches; the test came to 61 lines |
| Draft review | consultant | Half-migration: a `raw_session` helper next to four identical Hello blocks in the same file; the name was wrong for admin-token sites; `raw_send` had no use in the one test it was named for; the Hello count was 7, really 9 | Scope widened to the five `serve_protocol.rs` sites; renamed `raw_connect`; claim rows corrected; two sites in other files recorded as follow-up |
| Draft review | consultant | Mutation plan named a reset site that does not exist (`reset_session` never touches confinement; the confine is read through `Session::confine_info`), the trust and refusal sites were wrong, and one mutant was attributed a unique kill it shares | Plan rewritten with the real sites; the `control_from` mutant is predicted to survive |
| Draft review | consultant | The session-token test does not need `bwrap` (the refusal happens in `serve.rs` before dispatch); it also removes the duplication risk between the first two tests | It uses `common::start_daemon()` and no early return |
| Architect | architect (Sonnet 5.5) | First draft 3j150 (shared helper for the two bot_reply window tests) would have reversed the recorded row 26 and 3j149 position and was cs-driven | Not locked; the draft was deleted on the consultant's review; rows 26 and 28 stay candidates |
| Tester pass | tester (gpt-5.6-luna) | Slips: two no-op regex nested-check mutants (no delta; logged, a line-oriented mutation then killed) | Disclosed by the tester; none credited |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon guard never exceeded, checksum unchanged at start and end): 9 product mutants, 8 killed (Confine moved into the AdminOrSession arm and the refusal text, by the session-token test; `confine_info` None and unconfined Some, and `steps + 1`, by the reset test; the nested check, the `expected new_session` guard and `plan_confinement` refusing a plain confine, by the admin test), 1 survivor: the target's `control_from` check dropped (gap, `docs/verification-debt.md`). Test-side: removing the `Response::Ok` assertion from `raw_connect` fails the session-token test (observable). Wrong-token Hello is pinned by `serve_authentication_errors_preserve_connection_lifecycle`.

CodeScene: 300 to 298. `confine.rs:110` (137 lines, now 24, 61 and 33) and `serve_protocol.rs:214` (70, now 63) Large Method rows cleared; no row added. `engineering`: one behavior per test, one setup instead of five Hello copies and a 17-line daemon copy, one `agents` instead of three hand matches (the same function as in the broker tests). Design read: the helpers are named for the domain (`raw_connect` authenticates with any token); two Hello sites remain in `serve_dispatch_pins.rs` and `attach_streams.rs` (a follow-up that clears no row).

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
