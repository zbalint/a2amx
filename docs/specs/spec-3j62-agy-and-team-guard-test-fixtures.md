# Spec 3j62: agy broker tests and team guard tests, one fixture and two error helpers

## 0. Status

LOCKED. Context id `a2amx-agy-team-guard-3j62-2026-12-12`. Base: `develop` at the commit that holds this spec (ebea123 or later). Branch:
`develop` (no new branch). Scope (edit): `tests/broker/agy.rs` and `tests/team/parse_and_guards.rs`, and a `docs/verification-debt.md`
row if the tester classes a survivor no seam. Does not touch `src/`, `tests/broker/main.rs`, the other `tests/broker/*.rs` files,
`tests/team/main.rs`, the other `tests/team/*.rs` files, `tests/common`, `AGENTS.md`, `Cargo.toml`. Test-only: no test is added,
removed, renamed or loosened and no assertion changes meaning. Not a public-interface change. Fourth spec under the owner's rule
"group findings by file or type, several per spec": two files, 25 findings (agy.rs 14: 12 Code Duplication, String Heavy and Excess Arguments on
`agy_reset_target`; parse_and_guards.rs 11 Code Duplication), each file one design.

## 1. Why

`tests/broker/agy.rs` (807 lines) opens all 17 of its tests with a temp dir, daemon and admin client, 14 of them with the same agy target
(optionally a sender session first, then `agy_reset_target`, `wait_claude_ready`), and closes each with `daemon.shutdown()`; four tests (165, 196, 238, 297) repeat the attach-and-type-`x`
sequence and `wait_claude_hold`; two tests repeat a nine-line Explain block word for word. `agy_reset_target` takes six arguments
(CodeScene: Excess Number of Function Arguments, String Heavy Function Arguments). `tests/team/parse_and_guards.rs` (525 lines)
repeats `team::check_global_allowed(..).unwrap_err().to_string()` in eight tests (255-348) and
`team::parse(text, Path::new(dir), false).unwrap_err().to_string()` at twelve sites.

Rejected: a shared fixture in `tests/broker/main.rs` (other broker files have their own shapes; one file at a time), a `Screen`
parameter object for the six arguments (the finding alone is not the reason; see section 2), a macro for the guard table.

## 2. Target shape

All private to the file; names are the target, the developer may pick better ones with a reason in the report.

`tests/broker/agy.rs`:

- `struct AgyFixture { admin: Client, daemon: common::Daemon, target: String, dir: TempDir }`. `dir` is declared last on purpose
  (fields drop in declaration order, so the temp directory outlives the daemon and client on a panic; a one-line comment says why).
  `AgyFixture` has no `Drop` impl, so `finish(self)` may move `daemon` out.
  - `async fn start(harness: Harness, above: &str, composer: &str) -> Self`: temp dir, `start_daemon_in(.., Some("host-a"),
    Limits::default())`, admin client, `agy_reset_target(.., Some(Deliver::Auto), None)`, `wait_claude_ready`. The eleven tests that pass
    `Some(Deliver::Auto)` and no redraw use it (110, 129, 165, 196, 238, 297, 404, 437, 466, 495 with `Harness::Agy`, and 514 with
    `Harness::Generic`).
  - The two redraw tests and `agy_default_delivery_is_auto` (deliver `None`) keep calling `agy_reset_target` with the extra
    arguments; they get a second constructor only if the developer shows it removes a duplicate and is not a single-use wrapper.
  - `async fn sender(&mut self) -> Client`: the `session(.., Some("sender"), Harness::Generic, Deliver::Hold)` call. Four fixture tests use it (129, 196, 238, 404); the
    three that keep `agy_reset_target` directly (73, 334, 369) keep their own call. The sender is now created after the target is ready,
    not before; no assertion depends on the order (message ids are per daemon, the sender's name and mode do not change), and the
    developer states this in the report.
  - `async fn hold_human_draft(&self) -> Attachment`: attach, send `x`, `wait_claude_hold`; the caller binds the returned attachment
    (`let _attachment = ..`, never `let _ = ..`, which would drop it and may clear the hold). Used by the four tests that do this
    (165, 196, 238, 297); each keeps its own 2200 ms sleep and what follows.
  - `async fn assert_reset_busy(&mut self)`: `reset_rejection_admin(.., "busy", "turn in flight")` followed by the Explain block
    (`!allowed`, code `busy`, reason `turn in flight`), used by the two tests (437, 466) whose blocks are word for word identical, so
    they differ only in the `above` text.
  - `async fn finish(self)`: `self.daemon.shutdown().await.unwrap()`.
- `agy_reset_target` keeps its six arguments unless the redraw tests are folded into the fixture without a wrapper; it is not wrapped in
  a parameter object to clear the finding. If the finding stays, the review record says so.
- Not changed: lines 532-807 (the activity tests), `wait_screen_contains`.

`tests/team/parse_and_guards.rs`:

- `fn guard_error(path: &str, home: Option<&str>, state: &str) -> String`: `check_global_allowed(..).unwrap_err().to_string()`.
  Used by the eight global-guard characterization tests (255-348), including the two list-driven ones (302, 315), which call it
  inside their loops. The order test at line 97 stays inline: its loops assert `is_err()` and `is_ok()` and its three error asserts
  (142-158) use `&Path` locals.
- `fn parse_error(text: &str, dir: &str) -> String`: `team::parse(text, Path::new(dir), false).unwrap_err().to_string()`.
  Twelve sites: 91, 357, 369, 406, 429, 439, 453, 467, 481, 494, 511, 521, and the `.expect_err("legacy session allow")` site at 412
  (it loses only that expect message). `dir` stays a parameter: the sites pass `/work/demo` (5) and `/work/proj` (8). Three sites stay
  inline: 231-237 passes `global = true`, and 64-79 and 379-387 assert on `{error:#}` (the full anyhow chain), not `to_string()`.
- Assertions stay in each test (`contains` or `assert_eq` against the literal): the helper returns the string only.

## 3. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| agy.rs findings: 12 Code Duplication at lines 110-514, plus a String Heavy and an Excess Arguments (6) finding on `agy_reset_target` | `target/scratch/base-3j62/findings.tsv` | probed (scan) |
| parse_and_guards.rs findings: 11 Code Duplication at lines 263-474 | same | probed |
| `agy_reset_target` has 15 uses, `wait_claude_ready` 18, `reset_rejection_admin` 6, `daemon.shutdown` 17 in agy.rs | grep -c | probed |
| `agy_reset_target` and `wait_screen_contains` are used by no other file | grep in `tests/broker/*.rs` | probed (empty) |
| `common::Daemon` is what `start_daemon_in` returns | `tests/common/mod.rs:356` | read |
| `session` returns `(id, token, Client)` | `tests/broker/main.rs:57` | read |
| `check_global_allowed` is called 16 times and `unwrap_err()` 28 times in parse_and_guards.rs | grep -c | probed |

Read by the consultant: 11 tests use `start`, 4 use `sender`, 4 use `hold_human_draft`, the two Explain blocks are identical, no
parse assertion depends on `dir`; `common::Daemon` is `a2amx::daemon::Daemon`, whose Drop only signals shutdown (`src/daemon/lifecycle.rs`
244-256), so a panic leaks no more than today. The `agy_reset_target` six-argument finding stays (three callers keep the full
form) and is recorded as accepted; 196 and 238 stay alike after the fixture (hold, sleep, send, wait), so their duplication may not
clear. Acceptance 4 only forbids a rise.

## 4. Out of scope

`src/`, `tests/broker/main.rs`, other broker and team test files, the activity tests in agy.rs, any timing value (1100, 2200 ms),
renaming or reordering tests, a fixture shared across broker files.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only the two test files, this spec and, if needed, `docs/verification-debt.md`.
3. `cargo test --test broker -- --list` and `cargo test --test team -- --list` name the same tests before and after.
4. CodeScene compare against `target/scratch/base-3j62`: findings of the two files never rise, none is added anywhere, total at most
   the base. If a rise appears that no clean revision clears, the architect stops and reports it to the owner before commit; the
   criterion is not relaxed. Scan: `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add`
   of the changed files, then `compare target/scratch/base-3j62 DIR`; the developer runs `git restore --staged .` afterwards and
   the architect repeats the scan.
5. Mutation pass: the tester runs the same bounded mutants on the committed tree and on the diff, and compares kill sets. Sites (read
   by the consultant): `src/session/reset.rs` 11 and 83 (stale-draft margin), 101-111 (stale draft dispatch), 130-132 and 165 (the
   gate's clear), 136-148 (`agy_gate_reason`: "composer not empty" is pinned only by agy.rs 110 and 495, "turn in flight" only by 437 and
   466; 136 is the non-agy return pinned by 514), 161-167 (the draft-present hold gate); `src/session.rs` 515 (begin_delivery's stale
   clear), 460 (the Agy arm of `composer_accepts_delivery`), 648 (`screen_not_ready`); `src/harness.rs` 71 (default deliver). Harness.rs
   272 and 297 are also pinned by `tests/messaging/agy_readiness.rs`; do not use them as a differential. For team: `src/team/directory.rs`
   123-166 (the home, system, container order and each reason), `src/team/file.rs` and `src/team/resolve.rs` error prefixes; the team
   differential runs filtered to `cargo test --test team parse_and_guards::`, because `tests/team/global_guard.rs` and other team files
   pin the same code and would kill every mutant otherwise. Each new helper is mutated too: `finish` removed, `hold_human_draft`
   without the `x`, `assert_reset_busy` always passes, `guard_error` returning a fixed string or with `home` forced to `None`,
   `parse_error` with `global` forced to `true`.
6. The a2amx binary of a working session is not rebuilt from this tree.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | `parse_error` hardcoded `global = false`, but one site passes `global = true` and two assert on `{error:#}` (the full anyhow chain) | the three sites stay inline, named in section 2 |
| draft review | consultant | the draft said the order test calls `guard_error` inside its loops; those loops assert `is_err()` and `is_ok()` and have no error text, and its three error asserts use `&Path` locals | the order test stays inline |
| draft review | consultant | count errors: ten tests use the fixture start (eleven), three attach-and-type tests (four), 28 findings (25) | corrected before the lock |
| draft review | consultant | the fixture declared the temp dir first, so on a panic the directory is removed before the daemon and client drop | `dir` is declared last, with a comment, and the fixture has no `Drop` impl |
| draft review | consultant | the sender session is created after the target instead of before, and the Explain block was a two-caller helper without its busy rejection | the order change is named and accepted; the rejection is folded into `assert_reset_busy` |
| implementation | architect | the spec said twelve `parse_error` sites including the expect_err site; there are thirteen (twelve plus line 412) | the developer converted thirteen; recorded here, no behavior change |
| tester pass | tester | the first mutation session hung on a provider connection reset (ECONNRESET in the omp harness) and produced no result for about three hours while shown as working | the owner interrupted it; the architect sent one STOP, reset the tester and re-assigned the pass with its retained scratch; no mutant verdict from the first session was used |
| tester pass | tester | the tester's own T14 mutant had a regex that did not match the source and was a no-change run, reported as a survivor | classified not run, not a survivor; `parse_characterizes_missing_name_and_role` pins the line |

Tags: every change in the diff is `engineering` (one fixture for the repeated daemon start, target and shutdown; one helper for the attach-and-type draft hold; one for the busy-reset check; two error helpers that return the string and leave each assertion in its test). No `cs-driven` change.

CodeScene: whole tree 765 to 745 (-20), none added. `tests/broker/agy.rs`: Code Duplication 12 to 4, String Heavy Function Arguments 1 to 0, Excess Number of Function Arguments (`agy_reset_target`, 6 arguments) stays, accepted: three callers need every argument and a parameter object would only move the count. `tests/team/parse_and_guards.rs`: Code Duplication 11 to 0. The four remaining agy.rs duplications are the stale-hold tests that share hold, sleep, send and wait.

Tester mutants (BEFORE and AFTER, same mutants, same kill sets): 14 production mutants in the reset gate, `session.rs` and `harness.rs`, 16 in the team files. No mutant was killed before and survived after. Survivors under the filtered runs, identical in both trees (see the next paragraph; none holds up):

- A1, A5, A6, A10, A12 and T16 first showed as survivors in committed code (a stale-draft margin literal, the stale-hold admission, `clear_stale_draft` and its call, the Agy predicate in `composer_accepts_delivery`, the `allow_agents entry` error prefix). They were not gaps. The tester ran its production mutants with the filters `cargo test --test broker agy` and `cargo test --test team parse_and_guards::`, so the lib unit tests and the other broker, explain and team tests that pin them never ran. A second tester pass (no spec, 55c9285) reran each mutant with the full targets and killed all six: A1 and A10 by the two explain tests `claude_native_explain_reports_hold_and_stale_reset_gate` and `stale_omp_draft_preview_does_not_clear_the_hold`, A5 and A6 by four broker stale-clear tests, A12 by `begin_delivery_for_agy_needs_an_empty_composer` and `begin_delivery_for_agy_clears_a_stale_draft_hold` under `--lib`, T16 by `allow_agents_and_references_characterize_exact_errors`. No ledger rows remain for them and no hardening spec is needed. The architect also first called A5 and A6 equivalent, and later recorded them as gaps and A12 as an open delivery-path gap; both were wrong for the same reason. Miss (architect and tester): a narrowed mutation run was treated as the whole kill set. A mutation plan names every target that can reach the mutated line (lib, every integration target) or runs the full suite on a survivor before it is classified.

Helper mutants (AFTER only): killed: no `x` typed, wrong busy code, fixed guard string, home forced to `None`, global forced `true`. Survived: attachment dropped (H2), `assert_reset_busy` emptied (H3), wrong sender harness (H8), `finish` removed (H9). The architect classifies them: H3 is the empty-helper mutant, and the production mutants of the busy gate it serves (A7 to A9 and the `turn in flight` sites) are killed in both trees, which shows the helper asserts; H2 is unobservable at the fixture (dropping the attachment does not change what these tests wait for); H8 is unobservable (no test depends on the sender's harness); H9 is equivalent (the daemon's `Drop` signals shutdown, which is what a panicking test gets today). The tester called H2, H3, H8 and H9 gaps; the architect's classification is recorded here and not hidden. A panicking fixture test leaves no new `a2amx` process (count 1 before and 1 after).
