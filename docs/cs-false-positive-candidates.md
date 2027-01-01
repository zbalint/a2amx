# CodeScene and Sonar false-positive candidates (awaiting owner decision)

Status: DRAFT reconstruction, 2026-11-30; rows 1 to 5b re-checked 2026-12-01. Owner decisions so far are under "Approved exceptions"; nothing else here is dismissed. Per the owner rule, a finding is
dismissed only by an owner-approved entry in `.codescene/code-health-rules.json` (CodeScene) or an owner-approved
Sonar status change. Until then every finding below still counts in the whole-tree total (815 at 6581000).

Sources searched: `## Review record` sections and triage tables in `docs/specs/`, the SALTMDB backlog
classification of 2026-11-30 (consultant read, not re-verified finding by finding by the architect), and the
`cs delta` advisories of the pre-push runs. Before the 2026-11-30 session compaction there was no central list, so
earlier candidates that were only discussed in chat or in compacted context may be missing. Completeness is not
claimed. Each row says how well it is verified.

## CodeScene

A fresh review of all 84 findings left at `c2e8967`, ignoring the acceptances below, is in
[cs-closeout-review.md](cs-closeout-review.md). It awaits the owner.

| # | File and finding | Why it may be a false positive | Recorded in | Verified |
| --- | --- | --- | --- | --- |
| 1 | `src/store.rs` async wrappers: Code Duplication at lines 279, 300, 318, 338 | the wrappers differ in the call they forward; a macro would read worse | backlog classification | architect read code and `cs check`, 2026-12-01: holds |
| 2 | `src/store.rs` `open_system_message` / `has_earlier_open` duplication (lines 804, 839) | two distinct `EXISTS` queries (sender `daemon` and subject vs `seq <`) | backlog classification | architect read code, 2026-12-01: holds |
| 3 | `src/team/validate.rs` repeated `session X:` prefixes (lines 190, 224) | the message text is pinned by tests (`tests/team/reset_and_validation.rs`, `tests/daemon/session_creation.rs`, `tests/team/parse_sessions.rs`) | backlog classification | architect read code and tests, 2026-12-01: holds. The same file also has a real Complex Method (cc = 9, line 34), not a candidate |
| 4 | Large Assertion Blocks in `tests/attach_model`, `tests/status`, `tests/emulator_render` | literal expectations, one assertion per screen cell is the test | backlog classification | architect `cs check`, 2026-12-01: holds only for the Large Assertion Blocks. The same files also report Large Method (up to 212 lines in `attach_model/mouse.rs:309` since spec 3j37 split the file, 90 and 101 in `emulator_render.rs` until spec 3j73 split them, 76 in `status.rs`), Low Cohesion and Duplicated Assertion Blocks; those are not covered by this row |
| 5 | File-level findings on `src/client.rs`, `src/delivery.rs`, `src/codex.rs` | cohesive files; splitting would be cs-driven | backlog classification | architect `cs check`, 2026-12-01: `client.rs` Excess Arguments (spec 3ij) and the two Low Cohesion rows hold. `delivery.rs:398` (cc = 13) and `codex.rs:707` (cc = 15) are real Complex Method findings on the backlog (`delivery::run`, `codex::run`), not false positives |
| 5b | `src/grant.rs`: `GRANTS` table (Overall Code Complexity, String Heavy Function Arguments) | table-shaped | backlog classification | architect `cs check`, 2026-12-01: the classification was wrong for most of the file: `denial_help` (Large Method 128 lines, cc = 19, 5 arguments) and `parse_accepted` (cc = 12) were real findings, fixed by spec 3is (src/grant.rs 7.81 to 9.68). Residual: String Heavy Function Arguments only (the file-level share of string-typed arguments); it came back when the redundant `no_default_hides` guard was dropped, and clearing it would need an artificial parameter |
| 6 | Low Cohesion on `tests/broker/reset_diagnostics.rs` (11 functions) | a set of independent behaviour tests for one feature; a split would move code to satisfy the gate | spec 3ib Review record | accepted by architect, owner not yet asked |
| 7 | Low Cohesion on `tests/team/dry_run.rs` | same: tests of one command; the honest fix is a later spec that moves the old tests onto the helper | spec 3ih Review record | architect and consultant agree, owner not yet asked |
| 8 | Large Method on `tests/presence/remote_status.rs::attach_status_reports_remote_lease_and_gateway_lifecycle` (80 to 90 lines, threshold 70) and `tests/broker/reset_in_flight.rs::reset_real_omp_draft_hold_survives_margin_then_clears` (72 lines) | the 3ij rewrite made the attach calls multi-line (rustfmt); the tests are linear scenarios | `cs delta` advisory, spec 3ij push | not a false positive yet: could be fixed by a helper; decision pending |
| 9 | Large Method on `tests/relay/provider_seam.rs::SeamFixture::start` (73 lines after spec 3iy added one field line, threshold 70) | one linear fixture constructor (confined daemon, agent and token, gateway lease, config and pairing files, stub relay start, wait for the first sync); the only split a reader could name would return more than three things or create a single-caller helper to cut the count | spec 3iw Review record | architect read code and `cs check`, 2026-12-04: holds; tester agrees; owner not yet asked |
| 10 | Low Cohesion, Large Assertion Blocks and Code Duplication on `tests/slack/rest.rs` (14 findings; 12 after spec 3j72, which names the repeated retry-wait shape and the id tables but leaves the scripted-reply duplication) | scripted-reply tests of one REST client: the duplication is the fake's reply list and the assertion block is the request form under test; a split or a table would hide the behavior each test names | spec 3iz Review record | architect `cs check`, 2026-12-05; owner not yet asked |
| 11 | Low Cohesion, Code Duplication and two Large Methods on `tests/slack/watch.rs` (13 findings) | scripted WebSocket and REST fakes for one watch: each test spells its envelope and reply script, which is the behavior under test; a helper per script would hide the frames a test pins | spec 3j0 Review record | architect `cs check`, 2026-12-05; owner not yet asked |
| 12 | Code Duplication on `src/store.rs` at lines 279, 300, 318, 338 (the `Store` async facade) | each facade method clones its arguments and calls the matching synchronous SQL function through `self.run(..)` on a blocking thread (the AGENTS.md blocking-thread rule); a macro or generic wrapper would hide the argument ownership each call needs and read worse. Lines 804 and 839 (`open_system_message`, `has_earlier_open`) are covered by row 2. **Duplicate of row 1** | architect read, 2026-12-09, `cs check src/store.rs` 9.09 | proposed, owner pending |
| 13 | Overall Code Complexity on `src/daemon/reports.rs` (score 9.38, 213 lines, no function-level finding) | the module holds five small handlers of what a session reports about itself; every function is short and linear, the mean cyclomatic count comes from many `?` and early returns on `Result` and `Option` (each counts as a branch), not from nested logic. The one honest readability gap is the `(i64, String)` tuples (`known[0].1`), a naming change that would not move the score; not worth a spec on its own | architect read, 2026-12-09, `cs check src/daemon/reports.rs` | proposed, owner pending |
| 14 | Excess Number of Function Arguments on `src/client.rs:155` (`Client::attach(self, session, force, size, mode)`, 5 counting the receiver) | a public client method of the library API, called at about 100 sites in the integration tests; the four arguments are the four independent inputs of the `Attach` request, and `attach::AttachRequest` already groups them for the interactive caller; a parameter object here would change every test call for the finding's sake | spec 3j44 section 4 | proposed, owner pending |
| 15 | Excess Number of Function Arguments on `src/commands/team/dry_run.rs:67` (`dry_run_report(home, origin, actions, existing, accepted)`, 5) | five distinct inputs of one report over a team plan: `home` and `origin` pass through to the cwd, the confine plan and the wiring, `existing` supplies the already-running confine mode, `accepted` the project's accepted grants; any one-function bundle would exist only for the count. The real clump is `(home, TeamOrigin)` at seven sites in `commands/team` (five functions and two structs), a separate design decision | spec 3j47 section 1 | proposed, owner pending |
| 16 | String Heavy Function Arguments on `src/daemon.rs` (module-wide ratio; also `discord.rs`, `grant.rs`, `slack.rs`, `messaging/envelope.rs`, `messaging/validation.rs`, `team/confine_table.rs`, `team/resolve.rs`) | the ratio is of all arguments of a module's functions; `daemon.rs` holds `constant_time_eq(&str, &str)`, `parse_message_id(&str)`, `failed(code, message)`, `authenticate(&str)` and the reset helpers, which take strings because a token, an id and an error text are strings; a newtype per argument would exist only for the ratio (a domain type for the reset audit sender and target is a separate design decision) | architect read of `src/daemon.rs`, 2026-12-11 (the other seven modules are not read yet) | proposed, owner pending |
| 17 | Complex Conditional on `src/daemon/session_request.rs:40` (`session.argv.is_empty() \|\| session.cols == 0 \|\| session.rows == 0`) | three emptiness checks that share one message, `command and nonzero dimensions are required`; spec 3ia inlined a named `has_valid_geometry` here on purpose, and naming it again, or binding a local, only moves the three terms behind a negation | spec 3j50 section 1; spec 3ia line 19 | proposed, owner pending |
| 18 | Low Cohesion on `tests/attach_cli/attach_session.rs` (file level, appeared when spec 3j52 added one more launch test) | the file is a list of independent `a2amx new`/attach behavior tests that share no state by design (AGENTS.md: a named test per behavior); cohesion is a class metric and the only fix is to move the new test to another file, which a senior would not do just to clear it | spec 3j52 review record | architect read 2026-12-11: file 600+ lines, one new 58-line test; owner pending. **Withdrawn 2026-12-20:** spec 3j136 moved the `claude_new_*` tests out into `claude_new.rs` and the row cleared (whole-tree scan 336 to 333); the finding is no longer open. |
| 19 | Code Duplication on `tests/emulator_render/full_render.rs` (`default_origin_full_render_preserves_original_bytes` and `shifted_origin_full_render_positions_every_row`, two findings) | two named tests of one shape that differ in the row origin and the expected bytes; a table would hide the names | spec 3j73 Review record | architect and consultant, 2026-12-15: a senior would keep the two names; the owner has not decided |
| 20 | Large Method on `tests/confine/harnesses/wrap.rs::codex_wrap_without_a_socket_dir_emits_the_exact_argv` (115 lines, threshold 70) | the expected bwrap argv of a confined Codex launch spelled out in order, which is the test; the 42 credential names are already a named const, a single-caller `expected_codex_argv()` would only move the lines | spec 3j74 Review record | architect and consultant, 2026-12-15: a senior would keep the literal in the test; the owner has not decided |
| 21 | Code Duplication x7 on `tests/activity.rs` (L41, L54, L67, L79, L91, L103, L114 after spec 3j103) | eight scenario scripts of one state machine: each test is a different `observe(seconds, working)` sequence with its own expected values and `announced` calls, which is the behavior under test; after 3j103 removed the repeated setup (196 to 123 lines) what remains is the shared shape `assert_eq!(timeline.observe(N, b), X)`. A step table would hide where `announced` is called and read worse; a shared fixture for the L150/L174 pair would hide what each test sets up | spec 3j103 Review record | architect read the file and ran `cs check` and the staged compare, 2026-12-18: count unchanged (460 to 460), holds; owner not yet asked |
| 22 | Code Duplication x2 on `tests/auto_confine/git_config_limits.rs` (`global_auto_rejects_worktree_git_config_directory` L83, `global_auto_rejects_worktree_git_config_symlink_to_directory` L94) | two named tests of one shape: after `global_auto_dirs`, `init_gitdir_target`, `SSH_REMOTE_CONFIG` and `assert_dry_run_cache_only` each is six lines and differs only in whether the worktree's `config` entry is a directory or a symlink to one; a table would hide the two names and what each lays out | spec 3j111 Review record | architect read the file and ran the whole-tree scan, 2026-12-19: holds; owner not yet asked |
| 23 | Low Cohesion on `tests/confine/plan_limits.rs` and `tests/confine/hides_and_finish_order.rs` (one row each, from splitting one Low Cohesion file by theme) | independent behaviour tests of one command, each owns its `Fixture`; no function shares state with another, which is what the rule measures. The split follows the two themes (what a plan refuses; what it hides and in which order it finishes) and each module is the one place for its theme; merging them back would clear one row and recreate a 1,160-line file | spec 3j114 Review record | architect read, 2026-12-19: holds; same shape as rows 6 and 7 |
| 24 | Low Cohesion on `tests/attach_cli/viewer.rs` (`:1`, still present after the three mouse tests moved to `viewer_mouse.rs` in spec 3j139) | independent viewer-mode behavior tests of one command (toggle, resize, overlay, idle switch, focus, picker) over one fake daemon; each test owns its own attach and shares no state with another, which is what the rule measures. The one outlier, `attach_viewer_sends_no_resize_frame` (uses the client API, not the binary), tests the same behavior at the other seam | spec 3j139 section 1 | proposed, owner pending |
| 25 | Low Cohesion on `tests/daemon/session_creation.rs` (`:1`, still present after spec 3j143 cleared its Large Method, Complex Method and Overall Function Size rows) | fifteen independent tests of one request (`NewSession`) over a fresh daemon each; the module's helpers (`generic_session`, `create_session`, `assert_new_session_refused`, `assert_edits_refused`) are shared by most of them, and the tests share no state, which is what the rule measures | spec 3j143 section 1 | proposed, owner pending |
| 37 | `extension/omp.ts`: Complex Method on `expireReceipts` and the `session_start` handler (cc 9), Overall Code Complexity | left after spec 3j164 split the extension; both functions are short and linear, and the module figure is their sum | spec 3j164; accounting on 71615f0 | developer read; accepted in 3j164, 2026-12-22 |
| 38 | Primitive Obsession on `src/prefix.rs`; Overall Code Complexity on `src/relay_files.rs` and `src/slack/watch.rs` | `prefix.rs`: the primitives are raw input bytes, and command, action and state are already enums. The other two are module averages over small cohesive functions with no function-level finding | accounting on 71615f0 | developer read the files, 2026-12-22 |
| 39 | `tests/slack/watch*` after its split: Code Duplication in `watch/credentials.rs` (4), `watch/events.rs` (4), `watch/reconnect.rs` (2); Excess Number of Function Arguments on `message_envelope` in `tests/slack/watch.rs` | each test scripts its own envelopes and replies and asserts literals; `message_envelope` spells the five fields of the frame a test varies. Replaces row 11 for these files | accounting on 71615f0 | developer read; architect spot-checked, 2026-12-22 |
| 40 | Bumpy Road Ahead on `tests/privilege.rs::check_root_refusal` | one linear list of assertions that collects every failure for one command; splitting would separate a check from the output it reads | spec 3j167; accounting on 71615f0 | architect read, 2026-12-22 |

Not false positives (real design choices, listed so they are not mistaken for FPs): `messaging.rs` Low Cohesion
(spec 3go, a separate spec if the owner agrees; `render_envelope` Excess Arguments was fixed by spec 3j190); `Client::attach`
Excess Arguments = 5 counts `self` (spec 3ij, accepted as honest: distinct domain inputs).

## Approved exceptions

Approved by the owner's delegate and checked against the source by the architect, both on 2026-12-23. A finding is
identified by path, function, rule and its line at `dfb6599`; the approval covers that finding only, not its file or
rule. No rules-file entry or inline directive implements these, so `cs` still reports and counts them. File-level rows were checked from signatures,
function or test names and file size, not every body. Rows marked as parts of rows 4 to 40 replace their pending status.

| Id | Finding at `dfb6599` | Why it stays | Candidate row |
| --- | --- | --- | --- |
| E1 | `src/store.rs:279` `Store::fail_open`, Code Duplication | a thin async wrapper that owns its borrowed arguments for one database operation; a generic wrapper would obscure ownership and the call; review: false positive, thin async wrapper owns its values across the store thread | 1 |
| E2 | `src/store.rs:300` `Store::list`, Code Duplication | same as E1; review: false positive, as E1 | 1 |
| E3 | `src/store.rs:318` `Store::open_system_message`, Code Duplication | same as E1; review: false positive, as E1 | 1 |
| E4 | `src/store.rs:338` `Store::has_earlier_open`, Code Duplication | same as E1; review: false positive, as E1 | 1 |
| E9 | `tests/emulator_render/full_render.rs:18` `default_origin_full_render_preserves_original_bytes`, Code Duplication | an independent literal terminal-output contract, deliberately not generated by the code under test; review: false positive, literal terminal bytes oracle | 19 |
| E10 | `tests/emulator_render/full_render.rs:29` `shifted_origin_full_render_positions_every_row`, Code Duplication | same as E9, for a shifted row origin; review: false positive, distinct literal bytes for the shifted origin | 19 |
| E13 | `tests/presence/presence_clock.rs:31` `viewer_attachments_do_not_count_as_presence`, Code Duplication | its own viewer-to-interactive transitions, with explicit boundary assertions; review: false positive, distinct viewer timeline | 34 |
| E14 | `tests/presence/presence_clock.rs:63` `multiple_interactive_attachments_keep_presence_until_the_last_ends`, Code Duplication | its own contract (presence lasts until the last attachment ends), with explicit boundary assertions; review: false positive, distinct reference-count timeline | 34 |
| E19 | `tests/emulator_roundtrip.rs:21` `feed_places_text_and_moves_the_cursor`, Large Assertion Blocks (1) | literal cells and cursor after one feed; review: false positive, one feed, four cells and cursor | 31 |
| E20 | `tests/emulator_roundtrip.rs:33` `feed_answers_terminal_queries_from_one_place`, Large Assertion Blocks (1) | exact reply bytes to each terminal query; review: false positive, three distinct query examples | 31 |
| E21 | `tests/emulator_roundtrip.rs:49` `snapshot_roundtrips_colors_and_attributes`, Large Assertion Blocks (1) | colors and attributes checked cell by cell after a snapshot round trip; review: false positive, independent oracles | 31 |
| E22 | `tests/emulator_roundtrip.rs:63` `snapshot_roundtrips_wide_characters_and_cursor_position`, Large Assertion Blocks (1) | wide characters and cursor position after a round trip; review: false positive, coupled wide-character state | 31 |
| E23 | `tests/emulator_roundtrip.rs:75` `snapshot_roundtrips_alt_screen_and_input_modes`, Large Assertion Blocks (1) | alternate screen and input modes after a round trip; review: false positive, one snapshot state | 31 |
| E24 | `tests/emulator_roundtrip.rs:87` `snapshot_does_not_replay_side_effects`, Large Assertion Blocks (1) | the absence of replayed side effects is the contract; review: false positive, two negative assertions; title stimulus not forbidden (separate question) | 31 |
| E31 | `tests/codescene_count/scan.rs:98` `scan_ignores_working_tree_edits_and_untracked_files`, Large Assertion Blocks (1) | the same report before and after working-tree edits; review: false positive, one before/after contrast | 31 |
| E32 | `tests/codescene_count/scan.rs:130` `scan_index_uses_the_staged_tree_and_records_no_commit`, Large Assertion Blocks (1) | the staged tree, stated by literal content markers; review: false positive, one staged-tree experiment | 31 |
| E33 | `tests/codescene_count/scan.rs:184` `scan_resolves_a_commit_and_a_bare_tree`, Large Assertion Blocks (1) | commit and tree forms of one scan; review: false positive, one commit-versus-tree contrast | 31 |
| E35 | `tests/confine/plan_basics.rs:3` `assert_one_unresolved`, Large Assertion Blocks (1) | the four fields of one unresolved entry; review: false positive, one record, named helper | 31 |
| E36 | `tests/confine/plan_basics.rs:234` `plan_keeps_missing_harness_data_persistent_by_default`, Large Assertion Blocks (1) | one plan for absent harness data; review: false positive, one persistence outcome | 31 |
| E38 | `tests/daemon/status_reporting.rs:129` `assert_status`, Large Assertion Blocks (1) | six fields of one status reply, asserted together; review: false positive, one status frame | 31 |
| E39 | `tests/activity.rs:41` `working_transition_repeats_until_announced`, Code Duplication | a distinct observation script of one state machine, with its own expected values and `announced` calls; review: false positive, one timed trace | 21 |
| E40 | `tests/activity.rs:54` `idle_transition_repeats_until_announced`, Code Duplication | same as E39; review: false positive, one timeline (coverage note: one pre-ACK observation) | 21 |
| E41 | `tests/activity.rs:67` `short_working_flap_coalesces_back_to_announced_idle`, Code Duplication | same as E39; review: false positive, distinct timeline | 21 |
| E57 | `src/daemon/session_request.rs:40` `validate_session_inputs`, Complex Conditional | three validity checks that share one error message; review: false positive, one rule | 17 |
| E61 | `tests/common/fake_discord/http.rs:67` `serve_until_stopped`, Bumpy Road Ahead (2) | one short accept loop with a stop signal; review: false positive, one accept loop lifecycle | fixed by spec 3j217 |
| E62 | `tests/docs_examples.rs:1` `toml_blocks`, Bumpy Road Ahead (2) | one linear reader of fenced TOML blocks; review: false positive, one scanner | 33 |
| E65 | `tests/messaging/limits_and_envelopes.rs:192` `input_reports_are_not_typing_but_incomplete_or_user_bytes_are`, Large Assertion Blocks (1) | a literal input table of typing detection; review: false positive, one byte-stream predicate | 31 |
| E66 | `tests/messaging/limits_and_envelopes.rs:215` `malformed_sgr_mouse_reports_count_as_typing`, Large Assertion Blocks (1) | each malformed SGR report spelled out; review: false positive, six distinct malformed literals | 31 |
| E68 | `tests/messaging/limits_and_envelopes.rs:280` `valid_bot_name_enforces_pattern`, Large Assertion Blocks (1) | accepted and rejected bot names; review: false positive, one grammar with boundaries | 31 |
| E70 | `tests/picker/view.rs:158` `picker_view_filters_by_session_name_and_team_then_cancels`, Large Assertion Blocks (1) | filter, backspace and cancel as one scenario; review: false positive, one state timeline | 31 |
| E74 | `tests/picker/view.rs:477` `refilter_empty_selection_with_lines`, Large Assertion Blocks (1) | a helper that pins the empty selection and restored lines; review: false positive, one named precondition | 31 |
| E76 | `tests/refs_and_list.rs:342` `default_list_is_lean_and_details_show_cwd_and_command`, Large Assertion Blocks (1) | plain and detailed list output; review: false positive, one session, two output forms | 31 |
| E78 | `tests/refs_and_list.rs:530` `list_as_applies_mutual_agent_allow`, Large Assertion Blocks (1) | the peer visibility an allow list gives; review: false positive, one visibility matrix | 31 |
| E82 | `tests/team/lifecycle.rs:513` `team_down_with_a_missing_explicit_name_prints_the_hint_and_exits_zero`, Large Assertion Blocks (1) | the exact output for a missing explicit name; review: false positive, one command, three checks | 31 |
| E83 | `tests/team/lifecycle.rs:585` `team_up_notes_lost_messages_before_conflict_lines`, Large Assertion Blocks (1) | the lost-message note before the conflict after a restart; review: false positive, one ordering (fixture duplication is elsewhere) | 31 |
| E85 | `tests/daemon/status_reporting.rs:9` `activity_age_preserves_same_state_and_resets_on_transition`, Large Assertion Blocks (2) | one timed state progression; review: false positive, one age timeline | 31 |
| E88 | `tests/daemon_cli/daemon_lifecycle.rs:73` `stop_refuses_to_end_sessions_without_a_terminal`, Large Assertion Blocks (1) | the exact refusal and the forced stop; review: false positive, one refusal sequence | 31 |
| E89 | `tests/daemon_cli/daemon_lifecycle.rs:298` `background_rejects_invalid_daemon_config_before_child_or_log`, Large Assertion Blocks (1) | an invalid config leaves no effects; review: false positive, rejection before side effects | 31 |
| E92 | `tests/delivery.rs:419` `hold_delivery_never_injects_and_kill_fails_open_messages`, Large Assertion Blocks (1) | a held message never injects and fails on kill; review: false positive, one message's hold, no injection, termination | 31 |
| E93 | `tests/delivery.rs:604` `wrapped_receipt_upgrades_evidence_and_duplicate_is_allowed`, Large Assertion Blocks (1) | receipt evidence and a duplicate receipt; review: false positive, receipt upgrade then idempotency | 31 |
| E97 | `tests/discord/rest.rs:156` `rest_rejects_invalid_guild_without_requests`, Large Assertion Blocks (1) | an invalid guild rejected before any request; review: false positive, four distinct API methods | 31 |
| E98 | `tests/discord/rest.rs:212` `rest_retries_rate_limits_with_body_value_and_cap_and_stops_at_three`, Large Assertion Blocks (1) | retry count and time bounds under rate limits; review: false positive, one retry contract | 31 |
| E99 | `tests/human_inbound/gateway_capability.rs:300` `human_inbound_wire_shape_is_stable`, Code Duplication | the literal wire shape of its own request variant; review: false positive, literal wire JSON | 27 |
| E100 | `tests/human_inbound/gateway_capability.rs:314` `bot_inbound_wire_shape_is_stable`, Code Duplication | same as E99; review: false positive, distinct bot field | 27 |
| E101 | `tests/quota/omp_usage_parsing.rs:4` `parses_omp_usage_windows`, Code Duplication | its own literal JSON and expected map (two windows, one window); review: false positive, two typed windows | 34 |
| E102 | `tests/quota/omp_usage_parsing.rs:121` `omp_usage_may_report_one_window`, Code Duplication | same as E101; review: false positive, distinct one-window fixture | 34 |
| E103 | `tests/slack/watch/events.rs:41` `watch_converts_ts_to_microseconds`, Code Duplication | one literal timestamp conversion; review: false positive, exact timestamp conversion; no longer reported since spec 3j204 (partners got shorter, this test was not redesigned) | 39 |
| E104 | `tests/slack/watch/events.rs:147` `watch_unescapes_the_three_entities_once`, Code Duplication | one literal single-pass unescape; review: false positive, exact single-pass unescape; no longer reported since spec 3j204 (partners got shorter, this test was not redesigned) | 39 |
| E105 | `tests/slack/watch/events.rs:225` `watch_accepts_message_without_channel_type`, Code Duplication | an event without `channel_type`, spelled out; review: false positive, payload omits channel_type on purpose | 39 |
| E106 | `tests/slack/watch/events.rs:245` `watch_accepts_message_when_thread_ts_equals_ts`, Code Duplication | an event with `thread_ts` equal to `ts`, spelled out; review: false positive, equal thread_ts and ts on purpose | 39 |
| E114 | `tests/confine/harnesses/wrap.rs:77` `codex_wrap_without_a_socket_dir_emits_the_exact_argv`, Large Method (115) | the exact bwrap argv spelled in order is the test; review: false positive, ordered bwrap argv oracle | 20 |
| E119 | `tests/confine/plan_limits.rs:1` file level, Low Cohesion | independent tests of one subject: limits and error precedence; review: false positive, one cohesive set of limits | 23 |
| E124 | `tests/attach_cli/viewer.rs:1` file level, Low Cohesion | independent tests of one subject: viewer mode; review: false positive, one viewer state machine | 24 |
| E126 | `src/team/confine_table.rs:1` file level, String Heavy Function Arguments | string inputs by nature: TOML labels, paths and error attribution; review: false positive, raw strings before validation | 16 |
| E128 | `src/messaging/validation.rs:1` file level, String Heavy Function Arguments | string inputs by nature: validating text is the module's job; review: false positive, text parsing at the trust boundary | 16 |
| E129 | `src/messaging/envelope.rs:1` file level, String Heavy Function Arguments | string inputs by nature: wire text. Finding gone since spec 3j190 (named `Envelope` fields) | 16 |
| E132 | `src/grant.rs:1` file level, String Heavy Function Arguments | string inputs by nature: the literal grant table's paths and environment keys; review: false positive, declarative textual grants | 5b |
| E134 | `tests/confine/grants_links_and_env.rs:1` file level, String Heavy Function Arguments | string inputs by nature: grant names, paths, environment and argv; review: false positive, literal argv contract | 32 |
| E135 | `tests/delivery.rs:1` file level, String Heavy Function Arguments | string inputs by nature: prompt, subject, body and evidence literals; review: false positive, external literal contract | 32 |
| E136 | `tests/hook.rs:1` file level, String Heavy Function Arguments | string inputs by nature: serialized protocol, event and prompt text; review: false positive, raw malformed input | 32 |
| E137 | `tests/statusline/daemon_reports.rs:1` file level, String Heavy Function Arguments | string inputs by nature: token, id and arguments of the command line; review: false positive, typed bytes, explicit text inputs | 32 |
| E138 | `src/daemon/reports.rs:1` file level, Overall Code Complexity | short linear handlers; the mean comes from `?` and early returns; review: false positive, named verdict branches | 13 |
| E143 | `tests/common/mod.rs:451` `new_agent`, Excess Number of Function Arguments (5) | five distinct inputs, delegated to a named `TeamAgent`; review: false positive, distinct typed roles | 32 |
| E144 | `tests/common/pty.rs:83` `spawn_inner`, Excess Number of Function Arguments (5) | the inputs of a spawn: program, argv, home, cwd, environment; review: false positive, recognizably distinct adapter inputs | 32 |
| E146 | `extension/omp.ts:285` `expireReceipts`, Complex Method (9) | one explicit receipt-expiry state machine; review: false positive, distinct expiry guards | 37 |
| E147 | `extension/omp.ts:625` `session_start`, Complex Method (9) | the session-start guards in their required order; review: false positive, ordered checks (does not waive I33) | 37 |
| E192 | `extension/omp.ts:1` file level, Overall Code Complexity | a file-wide average: receipt expiry and session start are short ordered guards (E146, E147) and the other callbacks share the per-session bridge and receipt state; splitting only to lower the average adds a loading and state boundary; review: justified aggregate-metric exception, not a claim that the file is optimal (bot:majel, 2026-12-31, read at `ad7a952`) | 37 |
| E160 | `tests/messaging/paste_and_teams.rs:135` `team_visibility_is_symmetric_and_defaults_to_public_for_ungrouped`, Large Method (88) | one visibility truth table with shared symmetric assertions; the length is input rows; review: false positive, one symmetric visibility table | queue, 2026-12-23 |
| E180 | `tests/discord/rest.rs:14` Large Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | the shared helper holds the literal request body, order, kind and parent checks; review: false positive, one channel creation oracle | 31 |
| E185 | `tests/picker/view.rs:1` file level, Duplicated Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | three distinct filter-state transitions that state the literal state; review: false positive, independent transitions, explicit oracle; no longer reported since `1162e60` | 31 |
| E187 | `tests/gateway.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | literal event, identity and text fixtures; review: false positive, typed clients, literal routing fixtures | 32 |

## Reopened (2026-12-25)

The owner ruled the refactor unfinished: debt that would be fixed in a new project is fixed here too. An independent
source review at `ebdb72b`, relayed by the owner's assistant (a reading of the code, not a rescan, not re-verified row
by row by the architect), classed E1 to E189 except the cleared E129. The rows below are no longer exceptions. Rows
still under "Approved exceptions" are the review's false positives, with its reason added.

| Id | Finding | Review note | Status |
| --- | --- | --- | --- |
| E5 | `src/store.rs:804` `open_system_message`, Code Duplication | open-state predicate (pending/delivering) duplicated; name it, keep both queries and plans | predicate defined once (spec 3j195); the finding still reports: the two queries differ and stay separate; awaiting owner |
| E6 | `src/store.rs:839` `has_earlier_open`, Code Duplication | same predicate as E5; keep earlier-seq order | as E5 (spec 3j195); awaiting owner |
| E17 | `tests/status/styling_and_edges.rs:1` file level, Duplicated Assertion Blocks | same bar construction for three geometries; small labelled table | fixed by spec 3j216 |
| E25 | `tests/prefix.rs:38` `formats_prefixes_and_round_trips`, Large Assertion Blocks (1) | split the round-trip property from the canonical and fallback format table | open; no longer reported since `1162e60`, the design point still stands |
| E27 | `tests/prefix.rs:238` `status_line_command_survives_split_reads_and_flushes_input`, Large Assertion Blocks (1) | split prior-byte forwarding order from split prefix and resume | open; no longer reported since `1162e60`, the design point still stands |
| E28 | `tests/prefix.rs:259` `feed_until_command_stops_right_after_first_command`, Large Assertion Blocks (1) | split consumed tail, buffered split read and bracketed paste | open; no longer reported since `1162e60`, the design point still stands |
| E29 | `tests/codescene_count/scan.rs:43` `scan_accepts_a_not_applicable_score_and_keeps_it_in_scores`, Large Assertion Blocks (1) | exact expected score rows instead of three substring matches; keep N/A and summary | fixed by spec 3j203 |
| E30 | `tests/codescene_count/scan.rs:82` `scan_passes_only_supported_regular_files_to_cs`, Large Assertion Blocks (1) | file selection, invocation flags and cwd isolation are independent tests | open; spec 3j203 trial: the three-way split clears it but all halves read one args.log from one run, not adopted |
| E34 | `tests/codescene_count/scan.rs:383` `scan_with_a_rules_file_reports_raw_findings_and_what_the_rules_change`, Large Assertion Blocks (1) | successful rules report and rejected rules command are independent | open; spec 3j203 moved the invalid-rules run into its own test, the successful report test is still flagged |
| E37 | `tests/confine/plan_basics.rs:284` `run_dbus_default_hide_is_not_skipped_when_missing`, Large Assertion Blocks (1) | host dbus presence picks the tested branch; test both through a controlled path | open |
| E48 | `tests/auto_confine/git_config_limits.rs:83` `global_auto_rejects_worktree_git_config_directory`, Code Duplication | sibling decoy, meta and worktree setup repeated; named fixture | fixed by spec 3j198 |
| E49 | `tests/auto_confine/git_config_limits.rs:94` `global_auto_rejects_worktree_git_config_symlink_to_directory`, Code Duplication | same fixture as E48; keep the symlink trigger and cache-only expectation | fixed by spec 3j198 |
| E52 | `tests/agy_wiring.rs:237` `trusted_workspaces_include_symlink_and_canonical_paths`, Code Duplication | repeated trusted-workspace setup; keep the symlink and independent expected paths | fixed by spec 3j198 |
| E53 | `tests/agy_wiring.rs:258` `trusted_workspaces_include_canonical_dot_paths`, Code Duplication | as E52; keep the canonical dot path | fixed by spec 3j198 |
| E54 | `tests/daemon_cli/peer_exit_watch.rs:104` `daemon_ended_peer_does_not_trigger_an_exit_message`, Code Duplication | watcher configuration and peer shared with E55 | fixed by spec 3j198 |
| E55 | `tests/daemon_cli/peer_exit_watch.rs:199` `team_down_peer_does_not_trigger_an_exit_message`, Code Duplication | as E54; explicit team down and no delivery | fixed by spec 3j198 |
| E58 | `tests/common/pty.rs:359` in `drop`, Complex Conditional | unwrap, into_inner, drop chain equals dropping the taken Arc; keep order before the reader join | fixed by spec 3j196 |
| E59 | `tests/daemon_cli/main.rs:66` in `screen_contains_until`, Complex Conditional | share the failed-command, poll, timeout loop with E60 | fixed by spec 3j196 |
| E60 | `tests/daemon_cli/screen.rs:8` in `assert_screen`, Complex Conditional | as E59; keep equality versus contains and the diagnostics | fixed by spec 3j196 |
| E63 | `tests/messaging/limits_and_envelopes.rs:40` `message_validation_uses_spec_precedence_and_codes`, Large Assertion Blocks (1) | separate rejected inputs, accepted boundaries and exact envelope text | fixed by spec 3j199 |
| E64 | `tests/messaging/limits_and_envelopes.rs:153` `envelope_rendering_and_paste_are_byte_exact`, Large Assertion Blocks (1) | rendering, paste, escape and origin are independent interfaces; keep byte goldens | fixed by spec 3j199 |
| E67 | `tests/messaging/limits_and_envelopes.rs:259` `bot_origin_and_envelope_are_exact`, Large Assertion Blocks (1) | sender classification does not feed explicit bot rendering; separate tests | fixed by spec 3j199 |
| E69 | `tests/picker/view.rs:83` `picker_view_toggles_headers_and_folds_from_a_session`, Large Assertion Blocks (2) | session no-ops are checked together with the header fold; check each action | fixed by spec 3j199 |
| E72 | `tests/picker/view.rs:297` `picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it`, Large Assertion Blocks (2) | filtered select ignored and filter restart are independent; two tests; spec 3j199: still flagged, clearing it needed a variable bound only to break the run | open |
| E73 | `tests/picker/view.rs:315` `picker_view_backspace_to_empty_uses_reconcile_empty_with_folded_team`, Large Assertion Blocks (1) | capture the initial lines and compare on clear; spec 3j199: still flagged, clearing it needed a variable bound only to break the run | open |
| E77 | `tests/refs_and_list.rs:395` `list_reports_explicit_omp_and_generated_generic_harnesses`, Large Assertion Blocks (1) | extract the generated-name parser; correlate row name and harness | fixed by spec 3j215 |
| E79 | `tests/refs_and_list.rs:543` `list_as_accepts_session_id_like_its_name`, Large Assertion Blocks (1) | repeats the E78 matrix; compare stable name and id columns | fixed by spec 3j215 |
| E81 | `tests/team/lifecycle.rs:218` `exited_conflicts_prevent_every_spawn_and_down_removes_exited_sessions`, Large Assertion Blocks (1) | separate atomic spawn refusal from exited cleanup | open; spec 3j209 split the file and the finding stopped being reported because the rule counts per file; the test is unchanged |
| E84 | `tests/confine/plan_basics.rs:11` `plan_skips_missing_and_unhides_existing_home_secrets_read_only`, Large Assertion Blocks (1) | separate default boundaries from missing-path reporting | fixed by spec 3j215 |
| E86 | `tests/daemon/status_reporting.rs:552` `team_attachment_status_lists_sorted_members_and_exited_state`, Large Assertion Blocks (1) | assert sorted name, id, exited triples in one traversal | fixed by spec 3j206; the file's two other blocks (E38, E85) also stop being reported because the rule counts per file, and are not fixed |
| E90 | `tests/daemon_cli/daemon_lifecycle.rs:388` `config_show_is_read_only_on_fresh_root`, Large Assertion Blocks (1) | equality implies the count, an absent root its descendants; separate output and read-only contracts | fixed by spec 3j215 |
| E91 | `tests/delivery.rs:366` `human_draft_survives_detach_and_release_resumes_delivery`, Large Assertion Blocks (1) | one summary snapshot before detach | fixed by spec 3j214 |
| E94 | `tests/delivery.rs:797` `two_rejections_retire_one_message_and_allow_the_next`, Large Assertion Blocks (1) | name the terminal rejection verdict and shared retry prelude | fixed by spec 3j214 |
| E95 | `tests/delivery.rs:873` `three_corruptions_hold_until_release_even_after_human_submit`, Large Assertion Blocks (1) | shared retry and verdict, id parameter instead of string substitution | fixed by spec 3j214 |
| E96 | `tests/discord/rest.rs:125` `rest_rejects_path_injection_and_oversized_text_without_requests`, Large Assertion Blocks (1) | invalid channel, name and text are separate contracts | open; 2026-12-31 trial: splitting channel ids, names and text into three tests clears this block and raises Code Duplication findings, not adopted |
| E107 | `tests/slack/watch/credentials.rs:55` `watch_treats_ratelimited_and_server_errors_as_transient`, Code Duplication | share recovery plumbing and error script with E108 | fixed by spec 3j200 |
| E108 | `tests/slack/watch/credentials.rs:249` `watch_retries_a_non_fatal_error_code`, Code Duplication | as E107 | fixed by spec 3j200 |
| E112 | `tests/quota/omp_usage_daemon.rs:332` `failed_omp_usage_poll_is_not_retried_every_check`, Code Duplication | OMP fake-session setup and cleanup repeated; narrow owned fixture | fixed by spec 3j200 |
| E113 | `tests/quota/omp_usage_daemon.rs:492` `omp_wrapper_named_bun_is_not_polled`, Code Duplication | same fixture as E112; keep executable name and zero polls | fixed by spec 3j200 |
| E116 | `tests/refs_and_list.rs:110` `kill_exited_removes_only_exited_sessions_and_frees_names`, Large Method (76) | named helper for the incidental detached-shell launch | fixed by spec 3j214 |
| E117 | `tests/agy_plugin.rs:75` `Stub::new`, Large Method (98) | embedded fake CLI script and 16 replacements; a script fixture | fixed by spec 3j214 |
| E118 | `tests/privilege.rs:85` `check_root_refusal`, Bumpy Road Ahead (2) | display name controls cleanup; typed case data, keep aggregation | accepted 2026-12-31 (delegate): spec 3j257 made cleanup intent explicit; the Bumpy Road stays |
| E120 | `tests/team/parse_sessions.rs:1` file level, Low Cohesion | CLI flag grammar and confinement parsing are independent modules | fixed by spec 3j216 |
| E121 | `tests/config/gateway_file.rs:1` file level, Low Cohesion | file IO, provider identity and bot policy are separate modules | fixed by spec 3j211 |
| E122 | `tests/confine/harness_config.rs:1` file level, Low Cohesion | separate real bwrap write tests from plan-only tests | fixed by spec 3j211 |
| E123 | `tests/daemon/session_creation.rs:1` file level, Low Cohesion | validation, lifecycle, harness permissions and launch grouped by subject | fixed by spec 3j210 |
| E125 | `tests/relay/pairing.rs:1` file level, Low Cohesion | CLI pairing process tests separate from state callbacks | fixed by spec 3j211 |
| E131 | `src/slack.rs:1` file level, String Heavy Function Arguments | spec 3j254 typed the two tokens; see "E131, what remains" below | changed by spec 3j258, finding remains; awaiting owner |
| E140 | `src/slack/watch.rs:1` file level, Overall Code Complexity | envelope decoding separate from reconnect and ACK lifecycle | fixed by spec 3j216 |
| E141 | `tests/omp_extension/delivery_receipts.test.mjs:1` file level, Overall Code Complexity | second server in the same test; split callback order from FIFO order | fixed by spec 3j213 |
| E145 | `tests/attach_model/main.rs:22` `test_model`, Excess Number of Function Arguments (5) | opaque bool fixture modes; named options | fixed by spec 3j212 |
| E148 | `tests/omp_extension/harness.mjs:172` `teardown`, Complex Method (10) | repeated cleanup collection and unguarded restore; ordered helper (precedence change separate) | fixed by spec 3j213 |
| E149 | `tests/table.rs:10` `base_message`, Excess Number of Function Arguments (5) | five positional strings; named fixture defaults | fixed by spec 3j207 |
| E150 | `tests/explain.rs:58` `start_command`, Excess Number of Function Arguments (5) | adjacent optional switches; named launch options | fixed by spec 3j205 |
| E151 | `tests/explain.rs:82` `start_session`, Excess Number of Function Arguments (5) | forward the E150 options | fixed by spec 3j205 |
| E152 | `tests/slack/watch.rs:84` `message_envelope`, Excess Number of Function Arguments (5) | five positional envelope strings; named fields | fixed by spec 3j204 |
| E153 | `tests/gateway_bots.rs:24` `bot_event`, Excess Number of Function Arguments (5) | repeated bot id and name pair; named actors, keep mismatch cases | fixed by spec 3j204 |
| E154 | `tests/claude_channel.rs:1` file level, Low Cohesion | split startup checks from live receipt and delivery | fixed by spec 3j208 |
| E156 | `tests/daemon/status_reporting.rs:1` file level, Low Cohesion | pure timing units separate from daemon cases | fixed by spec 3j211 |
| E157 | `tests/team/lifecycle.rs:1` file level, Low Cohesion | validation and flag selection separate from up/down lifecycle | fixed by spec 3j209 |
| E158 | `tests/bridge/main.rs:749` `the_bridge_relays_the_three_tools`, Large Method | discovery listing independent of send, ACK, status | open; spec 3j212: splitting the test loses the check that four tool calls work in sequence on one bridge connection |
| E159 | `tests/daemon_cli/notice_pins.rs:227` `setup_heartbeat_peers`, Large Method | launch, attach and queue preconditions as named phases, no new sleeps | open; spec 3j212 trial: the only shape that clears it is a single-caller helper that exists for the line count |
| E161 | `tests/codex/main.rs:103` `Case::launch`, Large Method (79) | fake executable install separate from the racing spawn and join | fixed by spec 3j212 |
| E162 | `tests/quota/daemon_limits.rs:24` `status_line_session_sized`, Excess Number of Function Arguments (5) | one script-plus-geometry screen sample | open; spec 3j212: a screen struct with named constants clears it but reports two Code Duplication findings; the inline form clears it and was not chosen |
| E163 | `tests/daemon/attach_streams.rs:1` file level, Low Cohesion (approved 2026-12-24 at `f5c25c8`) | raw protocol geometry separate from takeover, backpressure, render, exit | fixed by spec 3j210 |
| E164 | `tests/daemon/attach_streams.rs:1` file level, Overall Function Size (approved 2026-12-24 at `f5c25c8`) | share the attach success setup | fixed by spec 3j210 |
| E165 | `tests/slack/watch/reconnect.rs:23` Code Duplication (approved 2026-12-24, line at `17df600`) | share the recovery server script | fixed by spec 3j201 |
| E166 | `tests/slack/watch/reconnect.rs:440` Code Duplication (approved 2026-12-24, line at `17df600`) | as E165; keep the trigger | fixed by spec 3j201 |
| E169 | `tests/human_inbound/rate_limits.rs:125` Code Duplication (approved 2026-12-24, line at `17df600`) | share the third-owner-send steps | fixed by spec 3j201 |
| E170 | `tests/human_inbound/rate_limits.rs:170` Code Duplication (approved 2026-12-24, line at `17df600`) | as E169; keep both windows and the code | fixed by spec 3j201 |
| E171 | `tests/slack/bots.rs:89` Code Duplication (approved 2026-12-24, line at `17df600`) | human sentinel repeated; named fixture | fixed by spec 3j202 |
| E172 | `tests/slack/bots.rs:163` Code Duplication (approved 2026-12-24, line at `17df600`) | as E171 | fixed by spec 3j202 |
| E173 | `tests/slack/bots.rs:274` Code Duplication (approved 2026-12-24, line at `17df600`) | repeated actor and envelope construction; keep raw literals | fixed by spec 3j202 |
| E174 | `tests/slack/bots.rs:193` Code Duplication (approved 2026-12-24, line at `17df600`) | split invalid input from valid mention formatting | fixed by spec 3j202 |
| E175 | `tests/slack/bots.rs:222` Code Duplication (approved 2026-12-24, line at `17df600`) | as E174 | fixed by spec 3j202 |
| E183 | `tests/quota/daemon_limits.rs:185` Code Duplication (approved 2026-12-24, line at `d3d4c43`) | shared post-ready invariant with E184 | fixed by spec 3j208 |
| E184 | `tests/quota/daemon_limits.rs:218` Code Duplication (approved 2026-12-24, line at `d3d4c43`) | as E183 | fixed by spec 3j208 |
| E186 | `tests/explain.rs:1` file level, Low Cohesion (approved 2026-12-24, line at `d3d4c43`) | command tests group five behaviours; split by behaviour | fixed by spec 3j209 |
| E188 | `tests/gateway_bots.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | coupled bot id and name fixture | open; spec 3j213 trial: the fixture pairing named here was done in spec 3j204; the remaining strings are inputs and expected literals |
| E189 | `tests/slack/watch.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | named fields in the envelope helper; keep raw ability | open; spec 3j213 trial: the envelope helper takes three arguments since spec 3j204; the rest are JSON fixtures and `SlackConfig::new` |

### Uncertain

| Id | Finding | Review note | Status |
| --- | --- | --- | --- |
| E18 | `tests/status/team_line.rs:1` file level, Duplicated Assertion Blocks | actual duplicate spans not established; get them or split truncation and overflow tests | investigated 2026-12-31: the blocks span the team-rule, worked-example and empty-members tests (removing any of the three clears it); moving the one-column checks into their own test leaves it; open |
| E142 | `src/prefix.rs:1` file level, Primitive Obsession | public u8 prefix does not carry the validity contract; clarify arbitrary-byte intent | investigated 2026-12-31: the `u8` arguments are raw input bytes; production prefixes only come from `parse_prefix`, and a prefix type would leave the byte-stream functions; open, dismissal is the owner's call |

### Tradeoffs awaiting explicit acceptance

| Id | Finding | Review note | Status |
| --- | --- | --- | --- |
| E42 | `tests/activity.rs:79` `disabled_working_direction_advances_reference_silently`, Code Duplication | mirrored setup with E43; explicit direction reads better than a boolean | awaiting owner |
| E43 | `tests/activity.rs:91` `disabled_idle_direction_advances_reference_silently`, Code Duplication | as E42 | awaiting owner |
| E50 | `tests/status_layout.rs:188` `region_at_terminal_width_is_one_column`, Code Duplication | exact clipped ANSI bytes and hit region are a purposeful golden | awaiting owner |
| E51 | `tests/status_layout.rs:204` `team_and_member_control_characters_are_sanitized`, Code Duplication | literal sanitized names and hit region | awaiting owner |
| E75 | `tests/refs_and_list.rs:286` `messages_by_name_match_id_and_retained_messages_survive_kill`, Large Assertion Blocks (1) | one message lifecycle | awaiting owner |
| E80 | `tests/team/lifecycle.rs:166` `prefixed_team_down_uses_full_names_and_hints_only_for_explicit_missing_names`, Large Assertion Blocks (1) | integration continuity across wrong names and repeat | awaiting owner |
| E87 | `tests/daemon_cli/daemon_lifecycle.rs:15` `background_start_detaches_and_logs`, Large Assertion Blocks (1) | startup smoke couples readiness and log; its elapsed check is not a timeout (separate) | awaiting owner |
| E109 | `tests/gateway_away_tags.rs:127` `gateway_outbound_has_no_tags_when_the_feature_is_off`, Code Duplication | specific remote scenario; a matrix would obscure it | awaiting owner |
| E110 | `tests/gateway_away_tags.rs:157` `gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag`, Code Duplication | distinct send-only owner policy | awaiting owner |
| E111 | `tests/gateway_away_tags.rs:190` `gateway_outbound_bot_reply_gets_no_away_tags`, Code Duplication | setup may merit a small helper, the case stays | awaiting owner |
| E155 | `tests/confine/grants_runtime.rs:1` file level, Low Cohesion | cross-family grant matrix; splitting separates cases | awaiting owner |
| E176 | `tests/slack/watch/credentials.rs:221` Code Duplication (approved 2026-12-24, line at `17df600`) | stage-specific script is clear | awaiting owner |
| E177 | `tests/slack/watch/credentials.rs:233` Code Duplication (approved 2026-12-24, line at `17df600`) | as E176 | awaiting owner |

### Changed, finding remains

The agreed change is made (`404d7c4`, spec 3j192: both tests call one `assert_becomes_viewer_at`), and `cs` still
reports the pair as duplicated because the two stimuli are alike. Proposed as exceptions; the Review note is the one
the row had before the change.
E56 and E127 (`212b801`, spec 3j193) are changed too: a limit's source carries its key, and the allow-list check
takes the team scope whole; `cs` still reports `resolve_limits` as long and `resolve.rs` as string-heavy.

| Id | Finding | Review note | Status |
| --- | --- | --- | --- |
| E46 | `tests/attach_model/input.rs:62` `an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer`, Code Duplication | share the original-deadline tick and three intents with E47 | awaiting owner |
| E47 | `tests/attach_model/input.rs:93` `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer`, Code Duplication | as E46; focus offsets and forwarding stay explicit | awaiting owner |
| E56 | `src/config/daemon_file.rs:288` `resolve_limits`, Large Method (90) | ten sources in a positional array zipped to keys; named key and source pairs | awaiting owner |
| E127 | `src/team/resolve.rs:1` file level, String Heavy Function Arguments | `TeamScope` passed split into flags and strings; pass it whole | awaiting owner |

### Fixed

| Id | Commit | Change |
| --- | --- | --- |
| E26 | `1162e60` | one table for all eight commands (spec 3j191) |
| E71 | `1162e60` | state checked after each ignored key (spec 3j191) |
| E181 | `1162e60` | category and channel tests split (spec 3j191) |
| E133 | `212b801` | a named reset attempt replaces two adjacent name arguments (spec 3j193) |
| E8 | `f57b4b2` | the root and the team file's location passed as one team value (spec 3j194) |
| E115 | `f57b4b2` | the validation test takes its defaults from the shared helper (spec 3j194) |
| E11, E12 | `404d7c4` | one rejects-then-recovers helper (spec 3j192) |
| E15, E16 | `404d7c4` | one status-line command helper (spec 3j192) |
| E44, E45 | `404d7c4` | one named pending-idle-notice prelude (spec 3j192) |

## Next-fix queue (not exceptions)

Agreed on 2026-12-23: these findings get ordinary specs, for readability, with no promise that a row clears. Lines are
at `dfb6599`. A spec that finds a change would not read better says so instead of making it.
Spec 3j173 cleared 10 rows (`quota/agy_status.rs` 5, `suggest.rs` 4, `hook.rs` duplicated assertion blocks 1).
Spec 3j188 cleared 4 (`agy_wiring.rs` 2, `prop_messaging.rs` 2).
The other 13 duplication and 2 assertion findings of this queue are exceptions E165 to E179.

No finding is left in the queue; what remains of it is exceptions E180 to E184.

Open follow-up, no finding: `show_daemon` (`src/config/daemon_file.rs`) still zips `KEYS` with `loaded.sources` by
position and ignores the name each source carries (spec 3j193 fixed only where the pairs are made).

New since spec 3j193, this finding only (not the file or the rule): `tests/daemon_cli/main.rs:1` String Heavy Function
Arguments, a module ratio that `start_daemon_with_info_log(home, extra_args: &[&str])` pushed over the threshold. The
module's string arguments are CLI argument words and expected output, none an interchangeable domain value. The owner's
assistant reviewed the signature and callers and would keep it (2026-12-25); not yet an approval by the owner.

| Kind | Note |
| --- | --- |
| Test name, no finding | `tests/slack/watch/reconnect.rs` `watch_reconnects_after_a_disconnect_envelope_with_a_new_url` serves the same URL twice; it pins a second connection, not a changed URL. Rename when the file is next touched |

## Ambiguous (undecided)

None. The five decided on 2026-12-24 are exceptions E185 to E189 (E189 was the noted `slack/watch.rs` finding).

## Blocked (not exceptions)

None. I33 was resolved on 2026-12-31 (spec 3j251). Of the six findings that waited on it, spec 3j251 removed one
Large Method and spec 3j252 the other four in `tests/omp_smoke.rs`; `extension/omp.ts:1` Overall Code Complexity
is exception E192. The accounting below is of the `1126674` scan, taken before that.

E7 (`Client::attach`, five arguments) was fixed by spec 3j253 on 2026-12-31. The `client` module is an internal
seam (AGENTS.md, Versioning; `publish = false`), so the earlier note calling the signature change an owner
proposal was wrong.

E130 (`src/discord.rs`) was fixed by spec 3j254 on 2026-12-31: typed gateway tokens.

E131, what remains (after spec 3j258; not claimed as a false positive): channel and category ids are now
`ChannelId` and `CategoryId` through the `ChatProvider` seam, relay and the gateway core. A probe that typed
the ids in `src/slack.rs` too left the finding, and only a third type for channel names cleared it; that type
would exist for the metric only. The remaining strings are channel names, message text and `Slack::call`'s
token and method. Proposed: accept the finding.

## Accounting of the whole-tree scan at `1126674` (98 findings)

Made by matching path and rule with the rows above; line numbers and function names were not compared, and no
finding was re-read for it.

| Disposition | Findings | Rows |
| --- | --- | --- |
| Approved exception | 67 | under "Approved exceptions" and the 2026-12-31 section below |
| Open after the 2026-12-31 review | 3 | E56, E127, E155 |
| Open: a change was proposed; some were trialled and did not clear the finding | 20 | E7, E30, E34, E72, E73, E96, E118, E130, E131, E139, E158, E159, E162, E167, E168, E178, E179, E182, E188, E189 |
| Marked to investigate | 2 | E18, E142 |
| Blocked on backlog I33 | 6 | five in `tests/omp_smoke.rs`, `extension/omp.ts` Overall Code Complexity |

## Exceptions approved by the owner's delegate, 2026-12-31

bot:majel, under the owner's standing delegation for evidence-based review, after reading the source at
`1126674`. These are narrow exceptions for these rows, not a suppression of the rule for tests. The rows above
keep their text; where they say "awaiting owner", this section supersedes it.

| ID | Why it is kept |
| --- | --- |
| E5, E6 | distinct `EXISTS` queries (system subject against earlier sequence); `is_open_sql` is already shared |
| E42, E43 | distinct mirrored notice timelines |
| E46, E47 | the original-deadline assertion is already shared; the consumed and forwarded stimuli differ |
| E50, E51 | explicit, independent golden bytes and hit regions |
| E109, E110, E111 | separate feature-off, send-only and bot-reply policies with shared send and assert helpers; a boolean matrix would hide the behavior |
| E176, E177 | distinct HTTP stage, scripts and connection-count expectations |
| E190 | `tests/daemon_cli/main.rs` String Heavy Function Arguments: actual command-line words and expected output, not interchangeable domain fields |

E56, E127 and E155 stay open: each has a real improvement to try.

## After spec 3j248 (2026-12-31)

E127: `kind` is now the `ReferenceKind` type; `src/team/resolve.rs` is still reported. E56: `show_daemon` looks
sources up by key; `resolve_limits` is still reported (ten helper calls, one per limit). Both stay open until a
better design shows up. The new test also raised a Low Cohesion finding on `tests/config/daemon_file.rs`; spec 3j250
removed it by giving the show and template tests their own file.

E155 is fixed by spec 3j249 (the grant tests are split by domain); the scan has 98 findings again.

## Dispositions by the owner's delegate at `26ef283` (2026-12-31)

bot:majel, after reading the code of the rows below. These supersede "open" in the rows above. Accepted rows are
narrow trade-offs for that row, not a suppression of the rule.

| ID | Accepted, why |
| --- | --- |
| E30 | one invocation's argv, file-list and cwd contract in five direct checks; splitting repeats the scan or shares an artifact |
| E72 | one transition: filter, ignored select on a header, restart |
| E73 | two backspaces and the restored folded state are one transition |
| E96 | every invalid input must leave the same fake request log empty; a split adds duplication. Reassess if E131 touches it |
| E158 | discovery, list, send, receipt ACK and status on one bridge connection are the contract; rename the test if misleading, keep all pins |
| E159 | literal launch arguments and ordered setup of one heartbeat; a single-caller extraction for line count does not help |
| E188 | remaining channel, text and tag literals are readable and distinct |
| E189 | tokens are typed now; three raw envelope fields and JSON literals, which wrapping would hide. Recheck if E131 changes them |

Still open, with the direction to try:

| ID | Direction |
| --- | --- |
| E118 | cleanup is chosen by the case's display name: put cleanup intent in the case data, keep the all-cases failure list and cleanup on unexpected success. A remaining Bumpy Road on the resulting collector is acceptable |

E139 (`src/relay_files.rs`) was fixed by spec 3j255.

Spec 3j257 fixed E167 and E168 (one table of the two send windows) and gave E118 explicit cleanup intent; its
remaining Bumpy Road is accepted as the direction above allows.

Spec 3j256 split these: E179 is fixed. E178 (the limits block) and E182 (the header block of one request) are
split, and what stays reported is accepted as the direction above allows.

## State at `0004e41` (84 findings)

Specs 3j259 and 3j260 followed the sections above. 3j259 fixed E56 and E127, which the older tables
still show as open, and E155 was already fixed by spec 3j249. 3j260 changed no finding.
E25, E27, E28 and E81 are no longer reported.

All 84 findings of the scan of the `0004e41` code map to one row each (by path, rule and function; the
older rows' line numbers have drifted). 3j259 and 3j260 added no finding.

| Disposition | Findings | Rows |
| --- | --- | --- |
| Approved exceptions (the table above) | 54 | the rest |
| Accepted by the owner's delegate, earlier | 25 | E5, E6, E30, E42, E43, E46, E47, E50, E51, E72, E73, E96, E109 to E111, E118, E158, E159, E176 to E178, E182, E188 to E190 |
| Accepted by the owner's delegate, below | 5 | E18, E34, E131, E142, E162 |

Accepted by bot:majel under the owner's delegation for individual findings, after reading the rows at
`a68896d`. No rule, configuration or suppression change.

| ID | Why it is kept |
| --- | --- |
| E18 | each test holds distinct literal ANSI golden output around shared framing |
| E34 | one dual-pass scan whose raw, suppressed and added results and call counts must agree; splitting runs the scan twice |
| E142 | `format_prefix` accepts any byte and the input functions take raw bytes; one validated prefix type would join two contracts |
| E162 | five distinct arguments, geometry already typed as `Size`; a struct trial cleared it and reported two Code Duplication findings |
| E131 | a justified trade-off on a file-level average, not a false positive (see "E131, what remains") |

E37 is no longer reported, so it is not among the 84. What it pointed at is test debt: the host's
`/run/dbus` decides which branch of the test runs. The only seam found is a new field on the public
`confine::Host`, set at every construction site, for a rule that only keeps a missing `/run/dbus` out
of the skipped-path report. It is not a tested contract; see `docs/verification-debt.md`.

## Sonar

| # | Finding | Why | Recorded in | Status |
| --- | --- | --- | --- | --- |
| 9 | `typescript:S4158` at `extension/omp.ts:472` (`TOOLS` always empty) | `TOOLS` is a placeholder filled at render time | spec 3al section 8 | proposed, owner pending |
| 10 | `typescript:S8786` at `extension/omp.ts:403` | bounded 2048-byte input | spec 3al section 8 | proposed, owner pending |
| 11 | `rust:S2629` at `src/store.rs:167` | was: `error` is an `anyhow::Error` inside an `Err` arm; `with_context` exists only on `Result` and `Option` | spec 3al section 8 | resolved by the 3it follow-up: `close` builds the join context with `Err(shutdown_error).with_context(\|\| ..)`, so the finding is fixed, not dismissed |
| 12 | `javascript:S7747`, `javascript:S9382` in `tests/omp_extension/harness.mjs` | splice-while-iterating loop, two bounded retry loops | spec 3al section 8 | already marked false positive on the owner's instruction (2026-10-16) |

## What the owner decides

For each CodeScene row: approve a rules-file entry (rule weight or threshold, per path glob such as `tests/**`),
or reject it and the finding is fixed. Rows 1 to 5b were re-checked by the architect on 2026-12-01 (see the Verified column); rows 1 to 3 hold,
rows 4, 5 and 5b were narrowed because the same files carry real findings the classification had lumped in.
| 26 | Code Duplication on `tests/human_inbound/rate_limits.rs` (`:125` and `:170`, the single-agent outbound window test and the sender-precedence test, after spec 3j145 cleared the Large Method rows) | each is about 20 lines (start, sender, pair, accept loop, one refused send, one assertion); they differ in one limit and their literals and pin distinct behaviors (the sender window alone; the sender window winning over the total window). A parameterized helper would hide two named behaviors behind a table of limits | spec 3j145 section 1 | proposed, owner pending |
| 27 | Code Duplication on `tests/human_inbound/gateway_capability.rs` (the two wire-shape tests, `human_inbound_wire_shape_is_stable` and `bot_inbound_wire_shape_is_stable`, after spec 3j147 gave them one shared `assert_wire_roundtrip`) | each test is a request literal, a JSON literal and one helper call; they differ in the request variant and its literal, which is the data under test. Merging them into one parameterized test would put two wire contracts under one name and lose the per-variant test name | spec 3j147 section 1 | proposed, owner pending |
| 28 | Code Duplication on `tests/human_inbound/bot_reply.rs` at `:155` and `:230` (`bot_reply_counts_against_the_human_outbound_window` and `bot_reply_shares_sender_rate_window_with_human_outbound`, after spec 3j149) | the two tests have one shape (a two-field `Limits`, the remote fixture, two accepted sends, one refusal) and pin different windows through different limits and refusal texts (the human-outbound window with a limit of 2 over 5, the sender window with a limit of 2 under 10); merging them into one parameterized test would put two rate windows under one name | spec 3j149 section 1 | proposed, owner pending |
| 29 | Code Duplication on `tests/mcp/line_limits.rs` at `:24` and `:38` (`mcp_rejects_oversized_line_and_resumes` and `mcp_discards_the_rest_of_an_oversized_line`, after spec 3j161) | each test is a two-to-four line way of sending an oversized line (one write with a newline; 600 000-byte chunks then a newline) followed by the same four-line tail (request too large, a ping answered, stdin closed, a clean exit); they pin different reader paths (the rest of an oversized line is discarded or not). Merging them into one parameterized test would put two reader paths under one name, and a helper for the four-line tail would only move the pair | spec 3j161 section 5 | superseded: fixed by spec 3j192 as E11, E12 |
| 30 | Large Method on `src/config/daemon_file.rs::resolve_limits` (90 lines, threshold 70) | a flat mapping of ten config keys to ten `Limits` fields and their sources, in evaluation order; no branch. Local closures over `path` were tried in spec 3j166 and left 79 lines; a split into counter and duration halves would pass a bag of values between helpers | spec 3j166 Amendment 1 | architect read the function and ran the scan, 2026-12-22 |
| 31 | Large and Duplicated Assertion Blocks in tests, all 64 rows of triage group E (16 files; extends rows 4 and 10 beyond the files they name) | each block is literal expected values or one linear scenario (state transitions, CLI output, HTTP requests); a table, loop or single-use wrapper would hide what the test pins | per-row read on 124ce0b | developer read each flagged test (one, `daemon_lifecycle.rs::config_show_is_read_only_on_fresh_root`, not to its last line); architect spot-checked, 2026-12-22 |
| 32 | Excess Number and String Heavy Function Arguments in test helpers, 16 rows of triage group G: `test_model`, `new_agent`, `spawn_inner`, `run_binary_with_context`, `start_command`, `start_session`, `bot_event`, `picker_entry`, `status_line_session_sized`, `base_message`, and the file-level ratio in `grants_links_and_env.rs`, `delivery.rs`, `gateway.rs`, `gateway_bots.rs`, `hook.rs`, `statusline/daemon_reports.rs` | field-by-field constructors of an existing type, thin wrappers over an existing spec struct, or inputs that are strings by nature; a parameter object would duplicate the type it builds. The three real rows of the group (`create_confined_with_team`, `create_confined_with_token`, `bridged_omp_session`) are not listed: they get a spec | per-row read on 124ce0b | developer read each; architect spot-checked, 2026-12-22 |
| 33 | Bumpy Road, Complex Conditional, Complex Method and Overall Code Complexity in test support (triage group I): `fake_discord/http.rs::serve_until_stopped`, `common/pty.rs` `Drop`, `daemon_cli/main.rs::screen_contains_until`, `daemon_cli/screen.rs::assert_screen`, `attach_ready` in `delivery.rs` and `hook.rs`, `docs_examples.rs`, `delivery_receipts.test.mjs`, `harness.mjs` teardown | each is a short poll or accept loop with one stop rule, a flat condition, linear tests, or a best-effort teardown where every step must run; a split adds single-caller wrappers. The composer-ready condition shared by `delivery.rs` and `hook.rs` is real duplication and belongs to group F | per-row read on 124ce0b | developer read each; architect spot-checked, 2026-12-22 |
| 34 | Code Duplication in tests, the rows of triage group F left after spec 3j168: `agy_wiring.rs`, `attach_model/input.rs`, `daemon_cli/peer_exit_watch.rs`, `gateway_away_tags.rs`, `messaging/harness_wiring/status_line.rs`, `presence/presence_clock.rs`, `prop_messaging.rs`, `quota/agy_status.rs`, `quota/daemon_limits.rs`, `quota/omp_usage_daemon.rs`, `quota/omp_usage_parsing.rs`, `slack/bots.rs`, `status_layout.rs`, `suggest.rs` | parallel test cases that differ in inputs and literal expectations; a table or helper would hide what each test pins. `daemon_limits.rs`'s shared send step was tried and dropped: it cleared nothing and added a string-argument finding (row 16's ratio) | per-row read on 760f86b | developer read each; architect spot-checked, 2026-12-22 |
| 35 | Large Method and Overall Function Size in tests (triage group H): `agy_plugin.rs` (`Stub::new`), `bridge/main.rs` x2, `codex/main.rs`, `daemon/attach_streams.rs`, `daemon_cli/activity_notices.rs`, `daemon_cli/notice_pins.rs`, `discord/rest.rs`, `messaging/paste_and_teams.rs`, `omp_extension.rs`, `quota/omp_usage_daemon.rs`, `refs_and_list.rs`, `table.rs`, `wire/messaging.rs`, `wire/requests.rs` | each is one scenario, one literal table or one fixture; length comes from literals and a split would separate a step from what it asserts (`omp_smoke.rs` rows stay blocked on backlog I33) | per-row read on 86a37fc | developer read each; architect read the evidence, 2026-12-22 |
| 36 | Low Cohesion in tests (triage group J): `attach_cli/viewer.rs`, `claude_channel.rs`, `config/gateway_file.rs`, `confine/grants_runtime.rs`, `confine/harness_config.rs`, `confine/wrap_and_sockets.rs`, `daemon/attach_streams.rs`, `daemon/status_reporting.rs`, `explain.rs`, `relay/config_loading.rs`, `relay/pairing.rs`, `team/lifecycle.rs`, `team/parse_sessions.rs` | each file covers one subject; independent tests share no local helper, which is what the metric counts | per-file read on 86a37fc | developer read each; architect read the evidence, 2026-12-22 |
