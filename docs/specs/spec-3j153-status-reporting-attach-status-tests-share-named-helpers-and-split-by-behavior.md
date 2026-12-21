# Spec 3j153: the attach-status tests share named helpers and the opted-in status test splits by behavior

## 0. Status

LOCKED. Context `a2amx-status-reporting-3j153-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `caf12a7` (local; origin/develop is `b138183`). Scan baseline: `target/scratch/cand-3j152` (297 findings; HEAD equals the scanned tree plus docs). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/daemon/status_reporting.rs` only. Does not touch: any other file or test.

Public test seams, unchanged: the daemon over `Client`, `attach` in `AttachMode::Status` and `AttachMode::Plain`, the `StatusInfo` frame. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`cand-3j152/findings.tsv`, `tests/daemon/status_reporting.rs`: `:420` Large Method 99 lines (`opted_in_attachments_receive_initial_and_changed_status_only`) and Large Assertion Blocks (2 blocks); `:551` Large Method 101 lines (`team_attachment_status_lists_sorted_members_and_exited_state`) and Large Assertion Blocks (1 block); `:8` Large Assertion Blocks (2 blocks, `activity_age_preserves_same_state_and_resets_on_transition`, not in scope); file-level Low Cohesion (not targeted).

Shared causes in this file: the 16-line `NewSession` literal repeated where `generic_session` (`main.rs:25`, 40x5, every other field default) with struct update would do (`:424-442` and `:582-600`); the eight-argument `common::new_team_agent(.., Harness::Generic, Deliver::Auto, Some(team), &[], &[])` call repeated at `:250`, `:556`, `:568`, `:581` and `:661` (about 11 lines each, five identical shapes; the call at `:223` uses `Harness::Agy` and stays); the "no status frame for 2.5 s" observation loop repeated at `:508-517` and `:538-546` (same body, one on an opted-in attachment after a change, one on a plain attachment); the five status-field assertions repeated for the initial and the changed frame (`:451-456` and `:487-492`).

Target shape (all in `status_reporting.rs`, next to `attach_status`; each helper has two or more callers in this spec's own tests):
- `async fn start_status_session(admin: &mut Client) -> (String, String)`: creates the `agent-review` session through `create_session` (`main.rs:47`, which panics on any response but `Created`) with `NewSession { rows: 10, name: Some("agent-review".into()), deliver: Some(Deliver::Auto), ..generic_session(&["sh", "-c", "stty raw -echo; cat"]) }` and returns its id and its address from `list`. Callers: the two new status tests.
- `fn assert_status(info: &StatusInfo, address: &str, pending: u32, hold: Option<&str>)`: the five assertions (`address`, `pending`, `hold`, `harness == Some(Harness::Generic)`, `activity.is_some()`, `quota == None`; six lines in the old test). Callers: initial and changed frame.
- `async fn assert_no_status_frames(attachment: &mut Attachment)`: the `timeout(2500 ms)` loop asserting no `ServerFrame::Status`, ending at the deadline (`expect_err("observation ends at deadline")`). Callers: the changed-status test and `legacy_attachment_receives_no_status_frames`.
- `async fn generic_team_agent(admin: &mut Client, dir: &Path, name: &str, team: TeamScope) -> String`: `common::new_team_agent(admin, dir, Some(name), Harness::Generic, Deliver::Auto, Some(team), &[], &[]).await.0`. Callers: the five sites above (`:250` in `exited_never_ready_team_member_is_not_starting` included).
- Imports: each helper that names `Deliver` or `Harness` carries its own function-local `use a2amx::harness::{Deliver, Harness};` (no module-level import, since the out-of-scope tests at `:218` and `:243` keep theirs; a module-level one could trip the redundant-import lint). Tests that stop naming one of them drop it: the team test keeps only `Deliver`, the ungrouped test and the initial-frame test have no `use`, `exited_never_ready...` keeps neither if it no longer names them, the queued-message test keeps both. The developer runs clippy after each change.

`opted_in_attachments_receive_initial_and_changed_status_only` becomes two tests:
- `attach_status_reports_the_session_fields_on_attach`: daemon, admin, `start_status_session`, `attach_status` 40x10, `assert_status(&info, &address, 0, None)`; shutdown. Pins the initial frame (old :446-456).
- `a_queued_message_changes_the_status_once_and_a_stable_attachment_stays_quiet`: the same start, `attach_status` (initial frame read and discarded: the first test pins it), the input `x` and the `human_draft` hold wait, the second agent `agent-plan` (`new_agent`, `Deliver::Hold`), the `SendMessage` accepted, the `Status` frame with `pending == 1` read within 5 s with `assert_status(&info, &address, 1, Some("human_draft"))`, then `assert_no_status_frames`; shutdown (old :457-521).
`legacy_attachment_receives_no_status_frames` adopts `assert_no_status_frames`.

`team_attachment_status_lists_sorted_members_and_exited_state`: the three team agents use `generic_team_agent`; the `dead` exited session goes through `create_session` with `NewSession { rows: 10, name: Some("dead".into()), deliver: Some(Deliver::Auto), team: Some(team), ..generic_session(&["sh", "-c", "exit 0"]) }`; the assertions on `members` are unchanged. `ungrouped_session_attach_status_has_no_members` and `exited_never_ready_team_member_is_not_starting` adopt `generic_team_agent` (one call each). If the `:551` Large Assertion Blocks row remains the architect records it as a candidate.

`assert_status` keeps the six-assert block it names: a Large Assertion Blocks row on it is expected (two old blocks become one), and the acceptance below counts it. The same two Large Methods were recorded as accepted debt by spec 3j68 ("a parameter object would not make the code easier to read"); this spec reverses that through the existing `generic_session` and named helpers, not a parameter object. In the queued-message test the initial `attach_status` result is bound `(mut attachment, _)`: the read still proves the attach completed before the input; the old test never pinned that the initial frame is not repeated, and this split does not add that pin.

Tag: `engineering` (two behaviors in the old test, a named helper per repeated shape, the duplicated assertion and observation loops named once).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `:420` 99, `:551` 101 and the Large Assertion Blocks as listed; no other function-level row in the file | `findings.tsv` | probed |
| `new_team_agent` calls at `:250`, `:556`, `:568`, `:581`, `:661` share one shape; `:223` (Agy) differs | `status_reporting.rs` | read (the consultant probed every site) |
| The no-status loop at `:508-517` and `:538-546` have identical bodies | `status_reporting.rs` | read |
| `generic_session` is in `main.rs:25` with 40x5 and `deliver: None` | `main.rs` | read |
| The old test's steps: create, address, attach_status and the five asserts, input `x` and `human_draft`, `new_agent` `agent-plan`, `SendMessage` accepted, the `pending == 1` frame with the six asserts, the 2.5 s quiet check, shutdown | `status_reporting.rs:420-519` | read |
| `--list` of the daemon test binary shows 82 tests before | `cargo test --test daemon -- --list` | probed in 3j152 |
| `StatusInfo` has `address`, `pending`, `hold`, `harness`, `activity`, `quota` fields | `src/wire.rs` | to probe by the developer |

## 3. Out of scope

Other tests in the file (`:8` Large Assertion Blocks, Low Cohesion), `common`, `main.rs`, any message or request change, the `:223` (Agy) `new_team_agent` call.

## 4. Acceptance

- `cargo test --test daemon -- --list | tail -1`: 83 (82 plus one); the old name gone, the two new names present; `cargo test --test daemon` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions.
- Whole-tree scan against `target/scratch/cand-3j152`: the `:420` and `:551` Large Method rows gone and no row added, except a Large Assertion Blocks row on `assert_status` (expected, see §1) that replaces the two old `:420` blocks; the architect records the remaining Large Assertion Blocks rows.
- Mutation pass (tester, scratch snapshot; product mutants isolated, none on a re-exec path): `StatusInfo` is built in `src/daemon/attach.rs:96-110` (`attachment_status`): address (`:97`), harness (`:100`) and activity (`:101` to `None`) killed by both status tests; pending (`:98` to 0) and hold (`:88-91` to `None`) killed only by the queued-message test (its 5 s wait and `assert_status`); the repeat suppression `:259` `if self.last.as_ref() != Some(&info)` made true (frame resent every tick, `:236-238`): killed by `assert_no_status_frames` in the queued-message test; the plain-attachment suppression `:254` `if !self.status` made false: killed by the legacy test (shared with other Plain-mode tests); members: the sort at `:86` dropped (killed by the team test, `zeta` is created before `alpha`) and the team filter at `:65` made true (other team included); quota: these tests pin only `quota == None` for a Generic session, so no mutant here is expected to be killed: classify it as another test's. Test-side mutants are reported separately. Test-side: `assert_status` or `assert_no_status_frames` weakened is a test change, reported separately.
- Developer evidence: formatted non-blank line counts of each new or changed test and helper before and after, the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The claim row said `:250` differs from the four other `new_team_agent` calls; it is identical (only `:223` uses `Harness::Agy`); a helper that skips an identical call in the same file looks like an oversight | Claim fixed; `:250` adopted as a fifth caller; the helper renamed `generic_team_agent` |
| Draft review | consultant | The local `use a2amx::harness::{Deliver, Harness}` lines would turn into unused imports after the change (clippy `-D warnings`); the spec did not say how the helpers get the names | Function-local imports per helper; each test drops the names it no longer uses |
| Draft review | consultant | `assert_status` keeps the six-assert block it names, so a Large Assertion Blocks row on it is likely and "no row added" was ambiguous; the 3j68 record had called these two Large Methods accepted debt | The spec states the row is expected and the reversal of the 3j68 note; in the scan the rows moved (`:420` two blocks became one at `:128`) |
| Draft review | consultant | `create_session` (`main.rs:47`) already creates a session and panics unless `Created`; the draft invited a hand-written match; the mutation plan placed `StatusInfo` in `views.rs` (it is built in `attach.rs:96-110`) and expected quota to be killed | `create_session` named; sites corrected; quota classified as another test's |
| Implementation | developer (Helium) | Section 3 (out of scope) still named the `:250` call that section 1 had put in scope; the developer followed section 1 and the ASSIGN and reported it | Section 3 corrected in the accepting commit |
| Tester pass | tester (gpt-5.6-luna) | Quota mutant: a first, invalid mutant (`Some(Default::default())`) was run and discarded, then the intended `quota: None` mutant survived | The survivor is a gap in `docs/verification-debt.md` |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon guard never exceeded, checksum unchanged at start and end): 10 product mutants, 9 killed (address, pending, hold, harness, activity, the repeat suppression, the plain-attachment suppression, the members sort, the team filter), 1 survivor: the quota (a gap). Test-side: dropping `assert_status`'s hold check lets the hold mutant survive, and a zero-millisecond window in `assert_no_status_frames` lets the repeat-suppression mutant survive, so both helper checks are load-bearing.

CodeScene: 297 to 295. The `:420` (99 lines) and `:551` (101 lines) Large Method rows are cleared (the tests are 51 and 54 lines, the helpers 9 to 20); no row added; the Large Assertion Blocks row at `:420` (2 blocks) moved to `:128` (`assert_status`, 1 block) and the `:551` one remains (now `:554`), both left as candidates for the owner's review. `engineering`: one setup helper, one assertion helper, one observation helper and one team-agent helper, each with two or more callers; the old test's two behaviors have two names. Design read: `generic_team_agent` is not a one-line pass-through (it fixes four constant arguments and the wrapping at five sites); `assert_status` keeps its block by design.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
