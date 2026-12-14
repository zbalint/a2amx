# Spec 3j68: status-reporting tests share one session creator, one attach-status helper and one wait-for-session helper; the four oversized tests are split by behavior

## 0. Status

LOCKED. Context id `a2amx-status-reporting-tests-3j68-2026-12-14`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `88997d6`. Test-only (no `src/` change).

Scope (may be edited): `tests/daemon/status_reporting.rs` only.
Does not touch: `src/`, `tests/daemon/main.rs` and every other `tests/daemon/*.rs` file, `tests/common/`, `docs/verification-debt.md` (unless the review finds a surviving helper mutant, which the architect records), CodeScene config.

## 1. Why

CodeScene findings at `88997d6` (baseline `target/scratch/base-next`, 704 total) in `tests/daemon/status_reporting.rs` (837 lines): Low Cohesion (line 1); Large Assertion Blocks at 4 (2 blocks), 538 (2) and 666 (1); Code Duplication at 50 and 78 (`create_claude` and `create_claude_team` differ only in `team: None` / `team: Some(team)`), 444 and 471; Large Method at 147 (92 lines), 345 (93), 538 (125) and 666 (146). Twelve findings, one file.

The repeated shapes, read in the file: the `NewSession` literal in two private creators; the block "attach with `AttachMode::Status { top_rows: 0 }`, assert the first frame is `Data`, destructure the second as `Status` or panic" at nine sites (lines 162, 192, 220, 266, 318, 373, 572, 752, 797); the closure `eventually_sessions(client, |sessions| sessions.iter().find(|session| session.id == id).is_some_and(|session| ...))` at nine sites (lines 298, 359, 402, 453, 460, 481, 489, 524, 744) plus the `any` form at 598 (equivalent: session ids are unique); the `TeamScope { name, private: false, allow: Vec::new(), agents: Vec::new() }` literal at five sites (150, 248, 291, 670, 700).

Alternatives rejected: a parameterized body for several tests (hides which behavior each test pins, as in 3j67); moving the helpers to `tests/daemon/main.rs` (other files repeat the attach block, but this spec fixes one file; a later spec may share it, and Low Cohesion may not link `super::` calls); splitting the two tests that wait 10.2 s for the needs-input verdict (each split would repeat a 10 s wait).

## 2. Target shape (all in `tests/daemon/status_reporting.rs`)

1. `create_claude(client: &mut Client, command: &str, team: Option<TeamScope>) -> String` replaces `create_claude` and `create_claude_team` (the second is deleted). The body is the existing `NewSession` literal with `team` taken from the argument. Callers: lines 156 and 297 pass `Some(team)` (297 keeps `team.clone()`), lines 348, 447 and 479 pass `None`.
2. `team_scope(name: &str) -> TeamScope` returns the existing literal (`private: false`, empty `allow`, empty `agents`). Used at the five sites. One string argument.
3. `attach_status(dir: &Path, id: &str, force: bool, size: Size) -> (Attachment, StatusInfo)`: `Client::connect(dir)`, `.attach(id, force, size, AttachMode::Status { top_rows: 0 })`, assert the first frame is `ServerFrame::Data(_)`, return the attachment with the `StatusInfo` of the second frame; any other frame panics with `"{id}: expected a status frame, got {frame:?}"`. Callers: the nine sites above (sizes `40x5`, `40x10`, `40x8` as they are now; line 192 passes `force: true`). The viewer test (`AttachMode::Viewer`) and the legacy `AttachMode::Plain` attachment keep their own code.
4. `eventually_session(client: &mut Client, id: &str, predicate: impl Fn(&SessionSummary) -> bool) -> SessionSummary` waits (10 s deadline, through `eventually_sessions`) until the session `id` exists and satisfies the predicate, and returns that session. Used at the nine `find(...).is_some_and(...)` sites and at the `any` site (598), ten in all. Callers that read the returned vector read the returned summary instead: 359 reads `address`, 524 reads `uptime_secs` and `activity_secs` (lines 531-533), and 402 returns a summary whose `hold_reason` the predicate already pins, so the follow-up `assert_eq!` at 409-417 (the same check) is deleted.
5. Splits (each test keeps its existing name and assertions unless stated):
   - `attach_status_reports_starting_latch_and_generic_never_starting` is renamed `attach_status_reports_claude_starting_latch_then_held` (its generic part leaves, so the old name would be false) and keeps the Claude starting-latch and held parts; the final generic-session block moves to the new test `generic_session_attach_status_is_never_starting` (its own daemon, one session `sh -c 'sleep 30'`, `attach_status`, `assert!(!status.starting)`).
   - `opted_in_attachments_receive_initial_and_changed_status_only` keeps everything up to and including a stable-attachment observation: after the changed-status loop the test watches `attachment` alone for 2,500 ms and asserts no `Status` frame arrives (the existing `timeout(...).await.expect_err("observation ends at deadline")` shape on one `recv` loop). This keeps the pin that an unchanged status is not resent after a change. Only the legacy part moves: the `AttachMode::Plain` attachment of a second `sleep 30` session (lines 642-653) and its observation become the new test `legacy_attachment_receives_no_status_frames` (own daemon, one generic `sh -c 'sleep 30'` session, a Plain attachment, 2,500 ms observation asserting no `Status` frame, `expect_err` as now).
   - `team_attachment_status_lists_sorted_members_and_exited_state` keeps the team parts; the last block (ungrouped session has no members, lines 797-812) moves to the new test `ungrouped_session_attach_status_has_no_members` (own daemon, one `sleep 30` session, `attach_status`, `assert!(info.members.is_empty())`).
   - `claude_needs_input_label_reaches_list_and_attach_status` is not split (a second 10.2 s wait); it uses `attach_status` and `eventually_session`.
6. Test count: 68 in `cargo test --test daemon -- --list` becomes 71: 64 names unchanged, 1 renamed (`attach_status_reports_claude_starting_latch_then_held`) and 3 new (`generic_session_attach_status_is_never_starting`, `legacy_attachment_receives_no_status_frames`, `ungrouped_session_attach_status_has_no_members`).
7. The file adds its own `use std::path::Path;` and `use a2amx::wire::StatusInfo;` (`main.rs` imports neither). The `NewSession` literals of `opted_in_...` (rows 10, name `agent-review`) and of the exited `dead` member in the team test stay inline. Failure text: `attach_status` replaces the six distinct panic labels (`held status frame`, `initial Agy status frame`, `initial team status frame`, ...) with `{id}: expected a status frame, got {frame:?}`; that wording change is allowed and is the only assertion-text change besides the deleted redundant `assert_eq!` at 409-417.

Order of side effects: a helper that fails panics before any later step runs; no helper leaves state beyond the daemon the test already shuts down. A rejected `attach` leaves nothing behind.

## 3. Out of scope

`tests/daemon/main.rs` helpers and the attach blocks in `attach_streams.rs`, `serve_dispatch_pins.rs` and `tests/presence/remote_status.rs`; the 10.2 s and 14.5 s waits (their timing is the behavior); any `src/` change; the Large Assertion Block at line 4 (the `observe_activity` sequence) unless the scan shows it cleared; reordering tests.

## 4. Acceptance

Developer, re-run by the architect: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `git diff --check`; `cargo test --test daemon status_reporting` (all pass); full `cargo test` (rerun once for the known flake `attach_session::client_file_prefix_reaches_attached_session`). `git status --short` shows only `tests/daemon/status_reporting.rs`. `cargo test --test daemon -- --list` shows 71 tests: the base 68, minus `attach_status_reports_starting_latch_and_generic_never_starting`, plus exactly `attach_status_reports_claude_starting_latch_then_held` and the three new names of section 2.6.

CodeScene (architect): `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out target/scratch/3j68-cand --index` after `git add`, then `compare target/scratch/base-next target/scratch/3j68-cand`: no finding added anywhere; in `status_reporting.rs`, Code Duplication (4 findings) and the four Large Methods cleared or each remaining one named and judged; Low Cohesion and the three Large Assertion Blocks reported either way (gone, or named per spec as not a defect), never contorted.

Mutation (tester, scratch snapshot): behavior mutants that the moved tests must kill, each naming its killing test: `starting` forced false for a Claude session before ready; `held` never set; generic harness reported `starting`; Agy reporting `starting`; the exited never-ready member reported `starting`; team members unsorted; ungrouped session listing members; `Status` frames sent to a legacy attachment (killed by `legacy_attachment_receives_no_status_frames`); a repeated unchanged status frame sent to a status attachment after a change (the `last` of the status reporter in `src/daemon/attach.rs` not updated after the first send: killed by `opted_in_...`, not by a fresh-fixture test). Helper mutants (`create_claude` ignoring `team`, `attach_status` ignoring `force`) are classified.

## 5. Claims table

| Claim | Where | Verified |
| --- | --- | --- |
| `create_claude` and `create_claude_team` are private to `status_reporting.rs` and differ only in `team` | `tests/daemon/status_reporting.rs` 50-104; `grep -n create_claude tests/daemon/*.rs` shows no other file | read, probed |
| `eventually_sessions` takes `&mut Client` and a `Fn(&[SessionSummary]) -> bool` and returns the sessions | `tests/daemon/main.rs` 56-70 | read |
| `attach`'s second argument is `force` | `src/client.rs` 155-161 | read |
| `StatusInfo` is `a2amx::wire::StatusInfo` and has `starting`, `members`, `hold` | `src/wire.rs` 642-669 | read |
| the daemon test target holds 68 tests, 13 of them in `status_reporting` | `cargo test --test daemon -- --list` | probed |
| the status reporter sends a status only when it differs from the last one sent | `src/daemon/attach.rs` 253-265 | read (architect re-read, `report_status`) |
| six `tokio::time::sleep` calls in the file (134, 191, 358, 452, 480, 510) | `grep -n` | probed |

Line counts after the change (consultant hand count, rustfmt expanded): the latch test about 40, `claude_needs_input_label_...` about 66 (borderline), `opted_in_...` about 95 and `team_attachment_...` about 100. The last two are expected to stay Large Methods (each keeps a 24-line `NewSession` literal); the architect names and judges them after the scan. Code Duplication at 444/471 may remain (two 12-line tests of the same shape) and Low Cohesion is expected to remain (the two pure unit tests at lines 4-48 call nothing shared); both are reported either way, never contorted. The scan decides.

## Amendment 1 (tester pass, REPORT m_13231): the ungrouped test keeps another team's member alive

The tester's gap probe found that `ungrouped_session_attach_status_has_no_members` (section 2.5) runs alone, so a mutant that lets an ungrouped status list the members of other teams (the ungrouped branch includes every session that has a team) survives: the old combined test killed it because the team `other` existed. The split introduced this gap, so it is closed in this candidate.

Change to section 2.5, third test only: `ungrouped_session_attach_status_has_no_members` first creates one team member of another team, `common::new_team_agent(&mut admin, dir.path(), Some("other"), Harness::Generic, Deliver::Auto, Some(team_scope("other")), &[], &[])` (the same call the team test makes for its `other` member), then the ungrouped `sleep 30` session, then `attach_status` on the ungrouped session and `assert!(info.members.is_empty())`. The other-team member is created before the ungrouped session attaches and stays running. Test names and the count of 71 do not change. Acceptance addition: the tester's mutant (ungrouped branch lists all sessions that have a team) is killed by this test, and the unmutated test passes 3 times; the other mutants keep the kills reported in m_13231 (not rerun). Order of side effects is unchanged: the daemon is shut down at the end of the test.

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer Gemini 4 Hydrogen (Medium); tester gpt-5.6-luna.

BLOCKED/amend cycles: 0 BLOCKED; 1 amendment (Amendment 1, a gap the tester found in the split).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft's split of `stable_and_legacy_...` observed only an attachment that never changed; the original ran after a status change, so the mutant "`last` not updated after the first send" would have survived | Stable observation stays in `opted_in_...`; only the legacy Plain part moves (`legacy_attachment_receives_no_status_frames`); the mutant is in the mutation plan |
| Draft review | consultant | The test kept the name `..._and_generic_never_starting` after its generic part moved (the 3j67 lesson again) | Renamed `attach_status_reports_claude_starting_latch_then_held` |
| Draft review | consultant | The caller counts were wrong (ten wait sites, not eleven) and the vector reader at line 524 was missed | Counts corrected; 524 reads the returned summary; the redundant follow-up `assert_eq!` at 409-417 deleted |
| Draft review | consultant | The failure text of `attach_status` and the new `use` lines were not allowed for; the post-change line estimates for two tests were 4-6 lines too low | Allowance and imports added; estimates revised (the scan then measured 99 and 101) |
| Tester pass | tester | Gap introduced by the split: `ungrouped_session_attach_status_has_no_members` ran alone, so a mutant listing the members of other teams survived; the old combined test killed it because team `other` existed. The architect's draft and the consultant's review both missed it | Amendment 1: the test creates an other-team member first; developer 3 of 3 and tester 3 of 3 kills; the counterfactual without the member survives |
| Tester pass | tester | First mutant of the re-pass changed the `Some(team)` branch, not the ungrouped branch, and passed | Discarded as not evidence (logged by the tester); the right branch was mutated and killed |

Surviving mutants: none from the tester (every pass-1 behavior mutant, every helper mutant and the Amendment 1 mutant killed or classified); no ledger row.

Final checks (architect, final tree): fmt, clippy and `git diff --check` clean; full `cargo test` rc 0; `--list` 71 (68 minus the renamed name plus it and three new tests); CodeScene 704 to 698, none added.

Accepted findings still in `status_reporting.rs` (6 of 12): Large Method in `opted_in_attachments_receive_initial_and_changed_status_only` (99 lines) and `team_attachment_status_lists_sorted_members_and_exited_state` (101 lines): each keeps a 24-line `NewSession` literal with fields that differ from every helper (rows, name) and its own assertions; a parameter object for the literal would not make the code easier to read; three Large Assertion Blocks (the activity-age sequence and two member-predicate blocks): rustfmt expansion of iterator predicates, one named helper per predicate would be single-use; Low Cohesion: the two pure unit tests at the top call nothing shared, a later spec may move them.

Change tags: `engineering` for the merged `create_claude`, `team_scope`, `attach_status`, `eventually_session`, the three new tests (each pins one behavior), the rename and the deleted redundant assertion. No `cs-driven` change.
