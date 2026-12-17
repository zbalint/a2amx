# Spec 3j88: presence viewer tests, shared session and polling fixtures

## 0. Status

LOCKED. Context `a2amx-presence-viewers-tests-3j88-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `7482421`.

Scope (may edit): `tests/presence/viewers.rs`, `tests/presence/main.rs` (one new fixture, section 2.1). Does not touch: any `src/` file, the other `tests/presence/*.rs` modules (a follow-up may adopt `poll_until` in `away_notice.rs`, `owner_presence.rs`), `tests/common/`, `docs/` other than this spec's review record.

Public seams: a real daemon (`start_daemon`, `start_confined_daemon_with_limits`) and the client attach API. No production change.

## 1. Why

CodeScene reports 6 findings on `tests/presence/viewers.rs` (341 lines, four tests): Large Method on three tests (LoC 120, 76, 73), Complex Method on two (cc 11 and 9), Bumpy Road Ahead (3 bumps) on the third. The cause is repeated plumbing, not many behaviors: three tests spell the same 7-line create-a-`cat`-session match, the test that sizes the session lists sessions and finds its own three times (8 lines each) and reads the screen text twice, and five hand-written `for _ in 0..100 { .. sleep 20ms }` loops (set a flag, break, assert the flag) carry the nesting.

Lessons applied: a fixture must remove the repeated text, not move it (3j86 and the Sonar duplication gate); write the target call in rustfmt form first (3j83); keep assertions verbatim.

Alternatives rejected:
- Splitting the first test (sizing, read-only input) in two: its claim is the interplay (the viewer resizes the session while its input stays ignored, and the size survives the mode switch); two tests would each lose half.
- A `Fixture` struct for the presence module: main.rs already holds one for the away tests; these four tests need three small functions.
- Keeping the viewer attach inline: it repeats token for token three times (only the literals differ).
- Replacing the loops by `common::eventually` (10 s, yields without sleeping): changes timing semantics; the loops keep 100 x 20 ms.

## 2. Target shape

### 2.1 Fixture in `tests/presence/main.rs`

`async fn poll_until(mut check: impl AsyncFnMut() -> bool) -> bool`: `for _ in 0..100 { if check().await { return true; } sleep(20 ms).await; } false`: the base loop exactly (check first, sleep after every miss, the last one included, then `false`). `tests/daemon_cli/main.rs` L76 has a different `poll_until` (another test crate, other semantics); no clash. Toolchain `1.98.1` supports `AsyncFnMut`. Callers here: 5 (held, released, held again, the `y` rendering, the detach). A sixth copy exists at `main.rs` L88 (`exited`) and others in `away_notice.rs`: out of scope (section 5).

### 2.2 Fixtures in `tests/presence/viewers.rs`

- `async fn create_cat_session(admin: &mut Client) -> String`: `new_session_request(None, &["cat"])` and the `Created { session }` match with the `session creation failed` panic. 3 callers.
- `async fn session_summary(admin: &mut Client, id: &str) -> SessionSummary`: `Request::List`, the `Sessions` match (panic `unexpected list response: {response:?}`), find by id, unwrap. Replaces the three inline copies in the first test, the body of `session_held` (which is deleted; its call sites read `session_summary(..).await.held`) and the session half of the nested `flags` function. `SessionSummary` is `a2amx::wire::SessionSummary` (struct at `src/wire.rs` L496-497, `Serialize`), imported in `viewers.rs` with `use a2amx::wire::SessionSummary;`.
- `async fn screen_text(admin: &mut Client, id: &str) -> String`: `Request::Screen { session }`, the `Screen { lines }` match, `lines.join("\n")`. 2 callers.
- `async fn viewer_flags(admin: &mut Client, id: &str) -> ((bool, bool), (bool, bool))`: the nested `flags` function of the second test moved to module level, body unchanged apart from calling `session_summary`'s result through `serde_json::to_value` as today.

### 2.3 Tests (assertions, literals and timings verbatim; only the panic texts of the replaced matches may differ)

1. `viewer_attach_keeps_input_read_only_while_sizing_session`, `viewer_attach_is_marked_in_session_and_agent_lists`, `release_clears_interactive_hold_but_viewer_release_is_ignored`: same bodies over the fixtures; the five loops become `assert!(poll_until(async || ..).await, "<the base message>")` (the `released` one negates the held check; the `detached` one compares `viewer_flags`); each under 70 lines (consultant hand counts in rustfmt form with the fixtures: about 59, 42, 41).
2. `unchanged_mode_frame_does_not_double_count_presence`: unchanged.
3. Fixture `async fn attach_viewer(dir: &Path, id: &str, take_over: bool, size: Size) -> Attachment`: `Client::connect(dir).await.unwrap().attach(id, take_over, size, AttachMode::Viewer { top_rows: 0 }).await.unwrap()` (every viewer attach in the file uses `top_rows: 0`; 3 callers: `(&id, false, 80x20)` twice and `(&id, true, 40x10)`; the interactive `AttachMode::Plain` attach at L231-236 and the confined one at L318-328 stay inline). The three identical 11-line blocks are the one repeated text left otherwise.
4. Each loop becomes a binding and an assert so rustfmt keeps it short: `let rendered = poll_until(async || screen_text(&mut admin, &id).await.contains('y')).await;` then `assert!(rendered, "interactive mode input was not rendered");` (the base message), likewise for the others; the detach one may break over several lines.

## 3. CodeScene admission (expected; confirmed with `scripts/codescene-count.sh`)

Expected to clear: all 6 findings (test 1 with `attach_viewer` and the binding form about 59 lines). If the first test stays over 70 lines the developer reports its count; no wrapper is added to clear a finding.

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test presence`: the listed count unchanged (no test added or removed); all pass.
- `cs check` on both edited files; staged `scripts/codescene-count.sh compare target/scratch/base-3j87 CAND` shows the 6 findings cleared and no new finding, or each remaining one named.
- Full `cargo test` once; mutation check (developer 4 mutants, tester 12+) in the session, attach and hold code: the viewer input ignore, the viewer release ignore, the hold set on interactive input, the hold release on `Release`, the mode frame handling (viewer flag), the attach slot clearing on drop, the resize applied to the session size, the agent `attached`/`viewer` flags, the away transition on detach; each mutant names the failing test.

## 5. Out of scope

Adopting `poll_until` in `main.rs` L88 and `away_notice.rs` (4 loops); any `src/` change; changing sleeps or timeouts; replacing `common::eventually`.

## 6. Claims (to verify before locking)

| claim | where | how |
| --- | --- | --- |
| four tests, 341 lines, 6 findings | `tests/presence/viewers.rs`, `target/scratch/base-3j87/findings.tsv` | read |
| the create-session match appears 3 times, identical | viewers.rs L20-27, L139-146, L223-230 | read |
| five poll loops of 100 x 20 ms in this file | viewers.rs L106, L206, L242, L252, L265 | read (`rg`) |
| the viewer attach is identical in L28-38 and L147-157 and differs only in `true` and 40x10 at L273-283; all use `Viewer { top_rows: 0 }` | viewers.rs | read (consultant) |
| `session_held` appears only in viewers.rs | `rg` over tests/ | probed (consultant) |
| `AsyncFnMut` usable on the pinned toolchain | `rust-toolchain.toml` 1.98.1 | probed: a scratch program with `poll_until(async || c.get().await >= 2)` over a `&mut` receiver compiles with `rustc --edition 2024` and returns `true` |
| `session_held` call sites | viewers.rs L243, L253, L266, L286 | read |
