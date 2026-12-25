# Spec 3j192: name four repeated test oracles

## 0. Status

LOCKED. Scope: `tests/mcp/line_limits.rs`, `tests/messaging/harness_wiring/status_line.rs`,
`tests/activity.rs`, `tests/attach_model/input.rs`. Does not touch production code, other tests,
docs other than this spec, `CHANGELOG.md` or `AGENTS.md`. Location: main checkout, branch
`develop`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Four pairs of tests spell out the same expected result or the same lead-in twice (ledger rows E11,
E12, E15, E16, E44 to E47), so a reader has to compare them line by line to find the one thing that
differs. Each pair gets one named helper; the stimulus that differs stays in the test. No behaviour
changes and no expected value changes.

## 2. `tests/mcp/line_limits.rs`

Add `#[track_caller] fn assert_rejects_then_recovers(mcp: &mut McpProcess)`: the four statements
both `mcp_rejects_oversized_line_and_resumes` and `mcp_discards_the_rest_of_an_oversized_line` end
with (`assert_request_too_large(&mcp.read())`, the `ping` asserted by `assert_pong`,
`close_stdin`, `assert_exits_cleanly`). The parameter is already `&mut`, so inside the helper it is
`assert_exits_cleanly(mcp)`; each test calls the helper with `&mut mcp`. The bytes each sends stay in the test.
Other tests in the file do not change.

## 3. `tests/messaging/harness_wiring/status_line.rs`

Add `fn status_line_command_without(removed: &[&str]) -> String`: builds `status_line_sources()`,
removes each named file under the working directory (`.unwrap()`), wires `["claude"]` with
`wire_plain`, and returns `merged_settings(..)["statusLine"]["command"]` as an owned `String` through `.as_str().unwrap().to_owned()`, which keeps the check that it is a string.

- `project_settings_status_line_wins_when_local_is_absent`: removes
  `.claude/settings.local.json`; asserts the command contains `project`.
- `global_settings_status_line_is_used_when_only_it_remains`: removes
  `.claude/settings.local.json` and `.claude/settings.json`; asserts it contains `global`.

No other test uses the helper.

## 4. `tests/activity.rs`

Add, before the first of the two tests, `#[track_caller] fn timeline_with_a_pending_idle_notice()
-> Timeline` with the doc comment `/// Working was announced at 120; idle has settled at 160 and is
not yet announced.` It holds the six lead-in statements of
`pending_idle_notice_survives_unsettled_working_observation` and
`returning_to_reference_before_announcement_cancels_notice`, assertions included, and returns the
timeline. Each test keeps its own remaining statements. No other test changes.

## 5. `tests/attach_model/input.rs`

Add `#[track_caller] fn assert_becomes_viewer_at(model: &mut Model, at: Instant)` holding the
`assert_eq!` on `model.on_tick(at)` with the three intents (`SetViewer`, the status output, the
viewer marker) exactly as written today. It is called by
`an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer` and
`a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer`, each with
`t0 + Duration::from_secs(10)`. No other test changes, even if it has the same three intents.

## 6. Out of scope

Every other finding in these files, a table form for the activity tests, and any change to
`src/`.

## 7. Acceptance

1. `cargo test --test mcp --test messaging --test activity --test attach_model`, `cargo clippy
   --all-targets -- -D warnings` and `cargo fmt --check` pass. Full `cargo test` passes
   (architect).
2. `cs check`, one file at a time (measured on a scratch repository at `65b95dc`):
   - `tests/mcp/line_limits.rs`: 10.00, none (today two Code Duplication).
   - `tests/messaging/harness_wiring/status_line.rs`: 10.00, none (today two).
   - `tests/activity.rs`: five Code Duplication findings, none naming the two tests (today seven).
   - `tests/attach_model/input.rs`: the two Code Duplication findings **remain**. The helper is
     for the reader; nothing is to be added or moved to clear them.
3. The implementation diff touches only the four files (the owner's `AGENTS.md` edit is already in
   the tree).
4. Mutation check, scratch copy only, all isolated (no mutant touches a path that re-executes the
   binary). The developer picks the production line for each behaviour below and runs it; the tester
   runs them again independently. The named tests must fail:

| Mutant | Must fail |
| --- | --- |
| the MCP server changes the `request too large` message | both line-limit tests |
| project settings are skipped when looking up the status line | `project_settings_status_line_wins_when_local_is_absent` |
| global settings are skipped | `global_settings_status_line_is_used_when_only_it_remains` |
| a return to the announced state no longer cancels the pending idle notice | `returning_to_reference_before_announcement_cancels_notice` |
| an unsettled working observation cancels the pending idle notice | `pending_idle_notice_survives_unsettled_working_observation` |
| an empty read resets the viewer idle timer | the empty-read test |
| a focus report resets the viewer idle timer | the focus-report test |

A behaviour that cannot be broken by one small change is reported, not forced.

## 8. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| each pair's statements are identical apart from what this spec keeps in the tests | the four files | read; the scratch edit asserts the identical text occurs in both |
| findings in acceptance 2 | scratch repository at `65b95dc` | probed |
| `Timeline` and `timeline()` are local to `tests/activity.rs`; `Model` is what `test_model` returns | `tests/activity.rs:5-20`, `tests/attach_model/main.rs:22-28` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), one model slot; tester `opencode-go/deepseek-v4.1-flash`.
BLOCKED/amend cycles: 0. All four helpers are tagged `engineering` by the consultant's design read.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | copying `assert_exits_cleanly(&mut mcp)` into the new helper would not compile | §2 states `mcp` inside, `&mut mcp` outside |
| draft review | consultant | the draft did not keep the string-type check of the status-line command, or say who runs the mutants | §3 and §7 state both |

Mutants: the seven in §7 were killed by the developer and by the tester (at other sites for all but
the first), and the tester's extra `ping` result mutant was killed. The architect ran four of its
own (settled state forgotten on a change, empty read resetting the idle timer, stdin dropped after
an oversized line, viewer marker width), all killed. Architect checks on the accepted tree:
`cargo test` 2378 passed, 0 failed, 3 ignored; clippy and fmt clean; `cs check` as in §7,
so E46 and E47 still report.
