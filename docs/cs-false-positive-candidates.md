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
| E1 | `src/store.rs:279` `Store::fail_open`, Code Duplication | a thin async wrapper that owns its borrowed arguments for one database operation; a generic wrapper would obscure ownership and the call | 1 |
| E2 | `src/store.rs:300` `Store::list`, Code Duplication | same as E1 | 1 |
| E3 | `src/store.rs:318` `Store::open_system_message`, Code Duplication | same as E1 | 1 |
| E4 | `src/store.rs:338` `Store::has_earlier_open`, Code Duplication | same as E1 | 1 |
| E5 | `src/store.rs:804` `open_system_message`, Code Duplication | an independent SQL `EXISTS` contract (daemon sender and subject); combining predicates would only remove syntactic repetition | 2 |
| E6 | `src/store.rs:839` `has_earlier_open`, Code Duplication | an independent SQL `EXISTS` contract (an earlier sequence number) | 2 |
| E7 | `src/client.rs:155` `Client::attach`, Excess Number of Function Arguments (5) | the receiver and four inputs with distinct meanings | 14 |
| E8 | `src/commands/team/dry_run.rs:67` `dry_run_report`, Excess Number of Function Arguments (5) | five distinct inputs to one report; a parameter bag would be ceremony | 15 |
| E9 | `tests/emulator_render/full_render.rs:18` `default_origin_full_render_preserves_original_bytes`, Code Duplication | an independent literal terminal-output contract, deliberately not generated by the code under test | 19 |
| E10 | `tests/emulator_render/full_render.rs:29` `shifted_origin_full_render_positions_every_row`, Code Duplication | same as E9, for a shifted row origin | 19 |
| E11 | `tests/mcp/line_limits.rs:24` `mcp_rejects_oversized_line_and_resumes`, Code Duplication | one oversized write; the shared error, pong and exit checks are already helpers, and the I/O sequence stays explicit | 29 |
| E12 | `tests/mcp/line_limits.rs:38` `mcp_discards_the_rest_of_an_oversized_line`, Code Duplication | a distinct reader path: the line arrives in 300,000-byte chunks | 29 |
| E13 | `tests/presence/presence_clock.rs:31` `viewer_attachments_do_not_count_as_presence`, Code Duplication | its own viewer-to-interactive transitions, with explicit boundary assertions | 34 |
| E14 | `tests/presence/presence_clock.rs:63` `multiple_interactive_attachments_keep_presence_until_the_last_ends`, Code Duplication | its own contract (presence lasts until the last attachment ends), with explicit boundary assertions | 34 |
| E15 | `tests/messaging/harness_wiring/status_line.rs:79` `project_settings_status_line_wins_when_local_is_absent`, Code Duplication | one fallback precedence; which sources are removed and what wins stay visible | 34 |
| E16 | `tests/messaging/harness_wiring/status_line.rs:93` `global_settings_status_line_is_used_when_only_it_remains`, Code Duplication | same as E15, with the local and project sources removed | 34 |
| E17 | `tests/status/styling_and_edges.rs:1` file level, Duplicated Assertion Blocks | literal terminal output (exact bytes and style spans) is an independent oracle, not a copy of the renderer's logic | 31 |
| E18 | `tests/status/team_line.rs:1` file level, Duplicated Assertion Blocks | literal terminal bytes and click regions are an independent oracle, not a copy of the renderer's logic | 31 |
| E19 | `tests/emulator_roundtrip.rs:21` `feed_places_text_and_moves_the_cursor`, Large Assertion Blocks (1) | literal cells and cursor after one feed | 31 |
| E20 | `tests/emulator_roundtrip.rs:33` `feed_answers_terminal_queries_from_one_place`, Large Assertion Blocks (1) | exact reply bytes to each terminal query | 31 |
| E21 | `tests/emulator_roundtrip.rs:49` `snapshot_roundtrips_colors_and_attributes`, Large Assertion Blocks (1) | colors and attributes checked cell by cell after a snapshot round trip | 31 |
| E22 | `tests/emulator_roundtrip.rs:63` `snapshot_roundtrips_wide_characters_and_cursor_position`, Large Assertion Blocks (1) | wide characters and cursor position after a round trip | 31 |
| E23 | `tests/emulator_roundtrip.rs:75` `snapshot_roundtrips_alt_screen_and_input_modes`, Large Assertion Blocks (1) | alternate screen and input modes after a round trip | 31 |
| E24 | `tests/emulator_roundtrip.rs:87` `snapshot_does_not_replay_side_effects`, Large Assertion Blocks (1) | the absence of replayed side effects is the contract | 31 |
| E25 | `tests/prefix.rs:38` `formats_prefixes_and_round_trips`, Large Assertion Blocks (1) | one round-trip table and literal formatted names | 31 |
| E26 | `tests/prefix.rs:80` `recognizes_each_command`, Large Assertion Blocks (1) | each prefix command named with its literal bytes | 31 |
| E27 | `tests/prefix.rs:238` `status_line_command_survives_split_reads_and_flushes_input`, Large Assertion Blocks (1) | one split-read scenario with its exact actions | 31 |
| E28 | `tests/prefix.rs:259` `feed_until_command_stops_right_after_first_command`, Large Assertion Blocks (1) | exact consumed counts and actions per feed | 31 |
| E29 | `tests/codescene_count/scan.rs:43` `scan_accepts_a_not_applicable_score_and_keeps_it_in_scores`, Large Assertion Blocks (1) | one scan run and the literal report lines | 31 |
| E30 | `tests/codescene_count/scan.rs:82` `scan_passes_only_supported_regular_files_to_cs`, Large Assertion Blocks (1) | which files reach `cs`, read from the fake's log | 31 |
| E31 | `tests/codescene_count/scan.rs:98` `scan_ignores_working_tree_edits_and_untracked_files`, Large Assertion Blocks (1) | the same report before and after working-tree edits | 31 |
| E32 | `tests/codescene_count/scan.rs:130` `scan_index_uses_the_staged_tree_and_records_no_commit`, Large Assertion Blocks (1) | the staged tree, stated by literal content markers | 31 |
| E33 | `tests/codescene_count/scan.rs:184` `scan_resolves_a_commit_and_a_bare_tree`, Large Assertion Blocks (1) | commit and tree forms of one scan | 31 |
| E34 | `tests/codescene_count/scan.rs:383` `scan_with_a_rules_file_reports_raw_findings_and_what_the_rules_change`, Large Assertion Blocks (1) | the whole rules-file report set as literal files | 31 |
| E35 | `tests/confine/plan_basics.rs:3` `assert_one_unresolved`, Large Assertion Blocks (1) | the four fields of one unresolved entry | 31 |
| E36 | `tests/confine/plan_basics.rs:234` `plan_keeps_missing_harness_data_persistent_by_default`, Large Assertion Blocks (1) | one plan for absent harness data | 31 |
| E37 | `tests/confine/plan_basics.rs:284` `run_dbus_default_hide_is_not_skipped_when_missing`, Large Assertion Blocks (1) | both outcomes of one default hide, by host | 31 |
| E38 | `tests/daemon/status_reporting.rs:129` `assert_status`, Large Assertion Blocks (1) | six fields of one status reply, asserted together | 31 |
| E39 | `tests/activity.rs:41` `working_transition_repeats_until_announced`, Code Duplication | a distinct observation script of one state machine, with its own expected values and `announced` calls | 21 |
| E40 | `tests/activity.rs:54` `idle_transition_repeats_until_announced`, Code Duplication | same as E39 | 21 |
| E41 | `tests/activity.rs:67` `short_working_flap_coalesces_back_to_announced_idle`, Code Duplication | same as E39 | 21 |
| E42 | `tests/activity.rs:79` `disabled_working_direction_advances_reference_silently`, Code Duplication | same as E39 | 21 |
| E43 | `tests/activity.rs:91` `disabled_idle_direction_advances_reference_silently`, Code Duplication | same as E39 | 21 |
| E44 | `tests/activity.rs:103` `pending_idle_notice_survives_unsettled_working_observation`, Code Duplication | same as E39 | 21 |
| E45 | `tests/activity.rs:114` `returning_to_reference_before_announcement_cancels_notice`, Code Duplication | same as E39 | 21 |
| E46 | `tests/attach_model/input.rs:62` `an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer`, Code Duplication | a distinct input case of the viewer idle timer, with literal intents | 34 |
| E47 | `tests/attach_model/input.rs:93` `a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer`, Code Duplication | same as E46 | 34 |
| E48 | `tests/auto_confine/git_config_limits.rs:83` `global_auto_rejects_worktree_git_config_directory`, Code Duplication | two named layouts of the worktree `config` entry | 22 |
| E49 | `tests/auto_confine/git_config_limits.rs:94` `global_auto_rejects_worktree_git_config_symlink_to_directory`, Code Duplication | same as E48 | 22 |
| E50 | `tests/status_layout.rs:188` `region_at_terminal_width_is_one_column`, Code Duplication | its own literal line bytes and click regions | 34 |
| E51 | `tests/status_layout.rs:204` `team_and_member_control_characters_are_sanitized`, Code Duplication | same as E50 | 34 |
| E52 | `tests/agy_wiring.rs:237` `trusted_workspaces_include_symlink_and_canonical_paths`, Code Duplication | a distinct path form (symlink, dot path) with its expected workspaces | 34 |
| E53 | `tests/agy_wiring.rs:258` `trusted_workspaces_include_canonical_dot_paths`, Code Duplication | same as E52 | 34 |
| E54 | `tests/daemon_cli/peer_exit_watch.rs:104` `daemon_ended_peer_does_not_trigger_an_exit_message`, Code Duplication | a distinct way the daemon ends a peer, each named | 34 |
| E55 | `tests/daemon_cli/peer_exit_watch.rs:199` `team_down_peer_does_not_trigger_an_exit_message`, Code Duplication | same as E54 | 34 |
| E56 | `src/config/daemon_file.rs:288` `resolve_limits`, Large Method (90) | a flat mapping of ten keys to fields and sources with no branch | 30 |
| E57 | `src/daemon/session_request.rs:40` `validate_session_inputs`, Complex Conditional | three validity checks that share one error message | 17 |
| E58 | `tests/common/pty.rs:359` in `drop`, Complex Conditional | the ownership steps that must all succeed before the PTY is dropped | 33 |
| E59 | `tests/daemon_cli/main.rs:66` in `screen_contains_until`, Complex Conditional | the three stop rules of one poll loop | 33 |
| E60 | `tests/daemon_cli/screen.rs:8` in `assert_screen`, Complex Conditional | the three stop rules of one poll loop | 33 |
| E61 | `tests/common/fake_discord/http.rs:67` `serve_until_stopped`, Bumpy Road Ahead (2) | one short accept loop with a stop signal | 33 |
| E62 | `tests/docs_examples.rs:1` `toml_blocks`, Bumpy Road Ahead (2) | one linear reader of fenced TOML blocks | 33 |
| E63 | `tests/messaging/limits_and_envelopes.rs:40` `message_validation_uses_spec_precedence_and_codes`, Large Assertion Blocks (1) | literal validation codes and messages | 31 |
| E64 | `tests/messaging/limits_and_envelopes.rs:153` `envelope_rendering_and_paste_are_byte_exact`, Large Assertion Blocks (1) | byte-exact envelope and paste output | 31 |
| E65 | `tests/messaging/limits_and_envelopes.rs:192` `input_reports_are_not_typing_but_incomplete_or_user_bytes_are`, Large Assertion Blocks (1) | a literal input table of typing detection | 31 |
| E66 | `tests/messaging/limits_and_envelopes.rs:215` `malformed_sgr_mouse_reports_count_as_typing`, Large Assertion Blocks (1) | each malformed SGR report spelled out | 31 |
| E67 | `tests/messaging/limits_and_envelopes.rs:259` `bot_origin_and_envelope_are_exact`, Large Assertion Blocks (1) | the exact bot envelope and remote-sender cases | 31 |
| E68 | `tests/messaging/limits_and_envelopes.rs:280` `valid_bot_name_enforces_pattern`, Large Assertion Blocks (1) | accepted and rejected bot names | 31 |
| E69 | `tests/picker/view.rs:83` `picker_view_toggles_headers_and_folds_from_a_session`, Large Assertion Blocks (2) | literal view lines across toggle and fold | 31 |
| E70 | `tests/picker/view.rs:158` `picker_view_filters_by_session_name_and_team_then_cancels`, Large Assertion Blocks (1) | filter, backspace and cancel as one scenario | 31 |
| E71 | `tests/picker/view.rs:281` `picker_view_ignores_filter_keys_outside_filter_mode_and_backspace_on_an_empty_query`, Large Assertion Blocks (1) | filter keys that must be ignored | 31 |
| E72 | `tests/picker/view.rs:297` `picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it`, Large Assertion Blocks (2) | filter text landing on a header | 31 |
| E73 | `tests/picker/view.rs:315` `picker_view_backspace_to_empty_uses_reconcile_empty_with_folded_team`, Large Assertion Blocks (1) | backspace to an empty query restores folded teams | 31 |
| E74 | `tests/picker/view.rs:477` `refilter_empty_selection_with_lines`, Large Assertion Blocks (1) | a helper that pins the empty selection and restored lines | 31 |
| E75 | `tests/refs_and_list.rs:286` `messages_by_name_match_id_and_retained_messages_survive_kill`, Large Assertion Blocks (1) | one daemon scenario: by name, by id and after kill | 31 |
| E76 | `tests/refs_and_list.rs:342` `default_list_is_lean_and_details_show_cwd_and_command`, Large Assertion Blocks (1) | plain and detailed list output | 31 |
| E77 | `tests/refs_and_list.rs:395` `list_reports_explicit_omp_and_generated_generic_harnesses`, Large Assertion Blocks (1) | explicit and generated harness in one listing | 31 |
| E78 | `tests/refs_and_list.rs:530` `list_as_applies_mutual_agent_allow`, Large Assertion Blocks (1) | the peer visibility an allow list gives | 31 |
| E79 | `tests/refs_and_list.rs:543` `list_as_accepts_session_id_like_its_name`, Large Assertion Blocks (1) | name and id give the same listing | 31 |
| E80 | `tests/team/lifecycle.rs:166` `prefixed_team_down_uses_full_names_and_hints_only_for_explicit_missing_names`, Large Assertion Blocks (1) | full names, hint and repeat of `team down` in order | 31 |
| E81 | `tests/team/lifecycle.rs:218` `exited_conflicts_prevent_every_spawn_and_down_removes_exited_sessions`, Large Assertion Blocks (1) | a conflict starts nothing, then cleanup | 31 |
| E82 | `tests/team/lifecycle.rs:513` `team_down_with_a_missing_explicit_name_prints_the_hint_and_exits_zero`, Large Assertion Blocks (1) | the exact output for a missing explicit name | 31 |
| E83 | `tests/team/lifecycle.rs:585` `team_up_notes_lost_messages_before_conflict_lines`, Large Assertion Blocks (1) | the lost-message note before the conflict after a restart | 31 |
| E84 | `tests/confine/plan_basics.rs:11` `plan_skips_missing_and_unhides_existing_home_secrets_read_only`, Large Assertion Blocks (1) | one plan's coupled security invariants, down to the bwrap read-only binds | 31 |
| E85 | `tests/daemon/status_reporting.rs:9` `activity_age_preserves_same_state_and_resets_on_transition`, Large Assertion Blocks (2) | one timed state progression | 31 |
| E86 | `tests/daemon/status_reporting.rs:552` `team_attachment_status_lists_sorted_members_and_exited_state`, Large Assertion Blocks (1) | one team snapshot: order, scope and exited members | 31 |
| E87 | `tests/daemon_cli/daemon_lifecycle.rs:15` `background_start_detaches_and_logs`, Large Assertion Blocks (1) | one background start and its log | 31 |
| E88 | `tests/daemon_cli/daemon_lifecycle.rs:73` `stop_refuses_to_end_sessions_without_a_terminal`, Large Assertion Blocks (1) | the exact refusal and the forced stop | 31 |
| E89 | `tests/daemon_cli/daemon_lifecycle.rs:298` `background_rejects_invalid_daemon_config_before_child_or_log`, Large Assertion Blocks (1) | an invalid config leaves no effects | 31 |
| E90 | `tests/daemon_cli/daemon_lifecycle.rs:388` `config_show_is_read_only_on_fresh_root`, Large Assertion Blocks (1) | the whole `config show` text and no files written | 31 |
| E91 | `tests/delivery.rs:366` `human_draft_survives_detach_and_release_resumes_delivery`, Large Assertion Blocks (1) | a draft hold through detach and release, in order | 31 |
| E92 | `tests/delivery.rs:419` `hold_delivery_never_injects_and_kill_fails_open_messages`, Large Assertion Blocks (1) | a held message never injects and fails on kill | 31 |
| E93 | `tests/delivery.rs:604` `wrapped_receipt_upgrades_evidence_and_duplicate_is_allowed`, Large Assertion Blocks (1) | receipt evidence and a duplicate receipt | 31 |
| E94 | `tests/delivery.rs:797` `two_rejections_retire_one_message_and_allow_the_next`, Large Assertion Blocks (1) | two rejections, then the next message, in order | 31 |
| E95 | `tests/delivery.rs:873` `three_corruptions_hold_until_release_even_after_human_submit`, Large Assertion Blocks (1) | three blocked submissions, hold and release, in order | 31 |
| E96 | `tests/discord/rest.rs:125` `rest_rejects_path_injection_and_oversized_text_without_requests`, Large Assertion Blocks (1) | invalid path and text rejected before any request | 31 |
| E97 | `tests/discord/rest.rs:156` `rest_rejects_invalid_guild_without_requests`, Large Assertion Blocks (1) | an invalid guild rejected before any request | 31 |
| E98 | `tests/discord/rest.rs:212` `rest_retries_rate_limits_with_body_value_and_cap_and_stops_at_three`, Large Assertion Blocks (1) | retry count and time bounds under rate limits | 31 |
| E99 | `tests/human_inbound/gateway_capability.rs:300` `human_inbound_wire_shape_is_stable`, Code Duplication | the literal wire shape of its own request variant | 27 |
| E100 | `tests/human_inbound/gateway_capability.rs:314` `bot_inbound_wire_shape_is_stable`, Code Duplication | same as E99 | 27 |
| E101 | `tests/quota/omp_usage_parsing.rs:4` `parses_omp_usage_windows`, Code Duplication | its own literal JSON and expected map (two windows, one window) | 34 |
| E102 | `tests/quota/omp_usage_parsing.rs:121` `omp_usage_may_report_one_window`, Code Duplication | same as E101 | 34 |
| E103 | `tests/slack/watch/events.rs:41` `watch_converts_ts_to_microseconds`, Code Duplication | one literal timestamp conversion | 39 |
| E104 | `tests/slack/watch/events.rs:147` `watch_unescapes_the_three_entities_once`, Code Duplication | one literal single-pass unescape | 39 |
| E105 | `tests/slack/watch/events.rs:225` `watch_accepts_message_without_channel_type`, Code Duplication | an event without `channel_type`, spelled out | 39 |
| E106 | `tests/slack/watch/events.rs:245` `watch_accepts_message_when_thread_ts_equals_ts`, Code Duplication | an event with `thread_ts` equal to `ts`, spelled out | 39 |
| E107 | `tests/slack/watch/credentials.rs:55` `watch_treats_ratelimited_and_server_errors_as_transient`, Code Duplication | a distinct reply script: HTTP 500 and rate limit | 39 |
| E108 | `tests/slack/watch/credentials.rs:249` `watch_retries_a_non_fatal_error_code`, Code Duplication | a distinct reply script: a non-fatal error code | 39 |
| E109 | `tests/gateway_away_tags.rs:127` `gateway_outbound_has_no_tags_when_the_feature_is_off`, Code Duplication | its own named contract (feature off: no tags) over shared helpers | 34 |
| E110 | `tests/gateway_away_tags.rs:157` `gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag`, Code Duplication | its own named contract (send-only sender: the owner tag only) over shared helpers | 34 |
| E111 | `tests/gateway_away_tags.rs:190` `gateway_outbound_bot_reply_gets_no_away_tags`, Code Duplication | its own named contract (bot reply: the bot tag only) over shared helpers | 34 |
| E112 | `tests/quota/omp_usage_daemon.rs:332` `failed_omp_usage_poll_is_not_retried_every_check`, Code Duplication | its own fake script and attempt count (one failed attempt, no attempt) | 34 |
| E113 | `tests/quota/omp_usage_daemon.rs:492` `omp_wrapper_named_bun_is_not_polled`, Code Duplication | same as E112 | 34 |
| E114 | `tests/confine/harnesses/wrap.rs:77` `codex_wrap_without_a_socket_dir_emits_the_exact_argv`, Large Method (115) | the exact bwrap argv spelled in order is the test | 20 |
| E115 | `tests/daemon_cli/activity_notices.rs:249` `daemon_new_session_activity_validation_rejects_invalid_requests`, Large Method (72) | a table of invalid requests and the no-session check after each | 35 |
| E116 | `tests/refs_and_list.rs:110` `kill_exited_removes_only_exited_sessions_and_frees_names`, Large Method (76) | one lifecycle: exit, `kill --exited`, name reuse | 35 |
| E117 | `tests/agy_plugin.rs:75` `Stub::new`, Large Method (98) | a fake script literal and its marker paths (closest call of the batch) | 35 |
| E118 | `tests/privilege.rs:85` `check_root_refusal`, Bumpy Road Ahead (2) | one command's checks collected without an early return | 40 |
| E119 | `tests/confine/plan_limits.rs:1` file level, Low Cohesion | independent tests of one subject: limits and error precedence | 23 |
| E120 | `tests/team/parse_sessions.rs:1` file level, Low Cohesion | independent tests of one subject: the team-file parser | 36 |
| E121 | `tests/config/gateway_file.rs:1` file level, Low Cohesion | independent tests of one subject: `gateway.toml` | 36 |
| E122 | `tests/confine/harness_config.rs:1` file level, Low Cohesion | independent tests of one subject: the harness-config grant and overlay | 36 |
| E123 | `tests/daemon/session_creation.rs:1` file level, Low Cohesion | independent tests of one subject: the `NewSession` request | 25 |
| E124 | `tests/attach_cli/viewer.rs:1` file level, Low Cohesion | independent tests of one subject: viewer mode | 24 |
| E125 | `tests/relay/pairing.rs:1` file level, Low Cohesion | independent tests of one subject: pairing | 36 |
| E126 | `src/team/confine_table.rs:1` file level, String Heavy Function Arguments | string inputs by nature: TOML labels, paths and error attribution | 16 |
| E127 | `src/team/resolve.rs:1` file level, String Heavy Function Arguments | string inputs by nature: raw names and references before validation | 16 |
| E128 | `src/messaging/validation.rs:1` file level, String Heavy Function Arguments | string inputs by nature: validating text is the module's job | 16 |
| E129 | `src/messaging/envelope.rs:1` file level, String Heavy Function Arguments | string inputs by nature: wire text. Finding gone since spec 3j190 (named `Envelope` fields) | 16 |
| E130 | `src/discord.rs:1` file level, String Heavy Function Arguments | string inputs by nature: provider IDs, token and URL strings | 16 |
| E131 | `src/slack.rs:1` file level, String Heavy Function Arguments | string inputs by nature: provider IDs, tokens and URLs; `Slack::new` could swap its three strings, narrowed by the token prefix checks in `relay_files` | 16 |
| E132 | `src/grant.rs:1` file level, String Heavy Function Arguments | string inputs by nature: the literal grant table's paths and environment keys | 5b |
| E133 | `src/daemon.rs:1` file level, String Heavy Function Arguments | string inputs by nature: runtime credentials, addresses and ids | 16 |
| E134 | `tests/confine/grants_links_and_env.rs:1` file level, String Heavy Function Arguments | string inputs by nature: grant names, paths, environment and argv | 32 |
| E135 | `tests/delivery.rs:1` file level, String Heavy Function Arguments | string inputs by nature: prompt, subject, body and evidence literals | 32 |
| E136 | `tests/hook.rs:1` file level, String Heavy Function Arguments | string inputs by nature: serialized protocol, event and prompt text | 32 |
| E137 | `tests/statusline/daemon_reports.rs:1` file level, String Heavy Function Arguments | string inputs by nature: token, id and arguments of the command line | 32 |
| E138 | `src/daemon/reports.rs:1` file level, Overall Code Complexity | short linear handlers; the mean comes from `?` and early returns | 13 |
| E139 | `src/relay_files.rs:1` file level, Overall Code Complexity | small fail-closed readers and writers of token and pairing files | 38 |
| E140 | `src/slack/watch.rs:1` file level, Overall Code Complexity | one socket lifecycle: backoff, auth and events | 38 |
| E141 | `tests/omp_extension/delivery_receipts.test.mjs:1` file level, Overall Code Complexity | linear tests of the receipt, ack and nack lifecycle | 33 |
| E142 | `src/prefix.rs:1` file level, Primitive Obsession | the primitives are raw terminal bytes; `parse_prefix` validates them | 38 |
| E143 | `tests/common/mod.rs:451` `new_agent`, Excess Number of Function Arguments (5) | five distinct inputs, delegated to a named `TeamAgent` | 32 |
| E144 | `tests/common/pty.rs:83` `spawn_inner`, Excess Number of Function Arguments (5) | the inputs of a spawn: program, argv, home, cwd, environment | 32 |
| E145 | `tests/attach_model/main.rs:22` `test_model`, Excess Number of Function Arguments (5) | five distinct model inputs; revisit if a caller confuses the two flags | 32 |
| E146 | `extension/omp.ts:285` `expireReceipts`, Complex Method (9) | one explicit receipt-expiry state machine | 37 |
| E147 | `extension/omp.ts:625` `session_start`, Complex Method (9) | the session-start guards in their required order | 37 |
| E148 | `tests/omp_extension/harness.mjs:172` `teardown`, Complex Method (10) | teardown that attempts every step and keeps the first failure | 33 |
| E149 | `tests/table.rs:10` `base_message`, Excess Number of Function Arguments (5) | a literal builder of the five required strings; its nine calls read as table rows | queue, 2026-12-23 |
| E150 | `tests/explain.rs:58` `start_command`, Excess Number of Function Arguments (5) | the values of the `new` command line, optional ones kept visible; very few calls | queue, 2026-12-23 |
| E151 | `tests/explain.rs:82` `start_session`, Excess Number of Function Arguments (5) | the shell-string form that forwards to `start_command`; very few calls | queue, 2026-12-23 |
| E152 | `tests/slack/watch.rs:84` `message_envelope`, Excess Number of Function Arguments (5) | the values that differ between wire envelopes, spelled at each call | queue, 2026-12-23 |
| E153 | `tests/gateway_bots.rs:24` `bot_event`, Excess Number of Function Arguments (5) | the fields of a bot event as literals, a contract distinct from `human_event` | queue, 2026-12-23 |
| E154 | `tests/claude_channel.rs:1` file level, Low Cohesion | one subject: the Claude channel launch and receipt route | queue, 2026-12-23 |
| E155 | `tests/confine/grants_runtime.rs:1` file level, Low Cohesion | one subject: what each grant exposes at runtime | queue, 2026-12-23 |
| E156 | `tests/daemon/status_reporting.rs:1` file level, Low Cohesion | one subject: the semantics of reported status | queue, 2026-12-23 |
| E157 | `tests/team/lifecycle.rs:1` file level, Low Cohesion | one subject: the team lifecycle commands | queue, 2026-12-23 |
| E158 | `tests/bridge/main.rs:749` `the_bridge_relays_the_three_tools`, Large Method | one scenario: list, send, acknowledge, read the status | queue, 2026-12-23 |
| E159 | `tests/daemon_cli/notice_pins.rs:227` `setup_heartbeat_peers`, Large Method | one scenario's setup, already in its own function | queue, 2026-12-23 |
| E160 | `tests/messaging/paste_and_teams.rs:135` `team_visibility_is_symmetric_and_defaults_to_public_for_ungrouped`, Large Method (88) | one visibility truth table with shared symmetric assertions; the length is input rows | queue, 2026-12-23 |
| E161 | `tests/codex/main.rs:103` `Case::launch`, Large Method (79) | one ordered fixture transaction (env, spawn, early-failure select, socket bind, response); a further split adds coupling and hides the race and cleanup contract | queue, 2026-12-24 |
| E162 | `tests/quota/daemon_limits.rs:24` `status_line_session_sized`, Excess Number of Function Arguments (5) | five independent fixture inputs; `size` already groups the geometry as `emulator::Size`, and a further wrapper would hide what each test varies | queue, 2026-12-24 |
| E163 | `tests/daemon/attach_streams.rs:1` file level, Low Cohesion (approved 2026-12-24 at `f5c25c8`) | one subject, the streamed attach protocol: geometry, takeover, backpressure, snapshot and exit, scroll; the trials are independent end-to-end cases that share little fixture state | queue, 2026-12-24 |
| E164 | `tests/daemon/attach_streams.rs:1` file level, Overall Function Size (approved 2026-12-24 at `f5c25c8`) | each test is one end-to-end attach scenario; the short daemon and session setup is already clear, and extracting steps to shorten the median would hide the ordering the takeover, backpressure and exit tests pin | queue, 2026-12-24 |
| E165 | `tests/slack/watch/reconnect.rs:23` Code Duplication (approved 2026-12-24, line at `17df600`) | its own server script for one way the first connection fails; the client tail is already shared | 39 |
| E166 | `tests/slack/watch/reconnect.rs:440` Code Duplication (approved 2026-12-24, line at `17df600`) | same as E165, for an oversized frame | 39 |
| E167 | `tests/human_inbound/bot_reply.rs:156` Code Duplication (approved 2026-12-24, line at `17df600`) | pins one rate window through its limits and refusal; merging would hide which window refused | 28 |
| E168 | `tests/human_inbound/bot_reply.rs:231` Code Duplication (approved 2026-12-24, line at `17df600`) | same as E167, for the sender window | 28 |
| E169 | `tests/human_inbound/rate_limits.rs:125` Code Duplication (approved 2026-12-24, line at `17df600`) | the sender window alone; a parameterized helper would hide the named behaviour | 26 |
| E170 | `tests/human_inbound/rate_limits.rs:170` Code Duplication (approved 2026-12-24, line at `17df600`) | the sender window winning over the total window; same reason as E169 | 26 |
| E171 | `tests/slack/bots.rs:89` Code Duplication (approved 2026-12-24, line at `17df600`) | one drop rule (unlisted bot) with literal envelopes and a visible ack check | 34 |
| E172 | `tests/slack/bots.rs:163` Code Duplication (approved 2026-12-24, line at `17df600`) | one drop rule (own user id), as E171 | 34 |
| E173 | `tests/slack/bots.rs:274` Code Duplication (approved 2026-12-24, line at `17df600`) | one drop rule (mention of another user), as E171 | 34 |
| E174 | `tests/slack/bots.rs:193` Code Duplication (approved 2026-12-24, line at `17df600`) | `send_tagged` with one tag and escaping: its own inputs and literal output | 34 |
| E175 | `tests/slack/bots.rs:222` Code Duplication (approved 2026-12-24, line at `17df600`) | `send_tagged` with several tags in order and its rejection cases | 34 |
| E176 | `tests/slack/watch/credentials.rs:221` Code Duplication (approved 2026-12-24, line at `17df600`) | fatal token codes at `auth.test`: its own reply script and 0 connections opened | 39 |
| E177 | `tests/slack/watch/credentials.rs:233` Code Duplication (approved 2026-12-24, line at `17df600`) | fatal token codes at `open_connection`: another HTTP stage and 1 connection opened | 39 |
| E178 | `tests/messaging/limits_and_envelopes.rs:10` Large Assertion Blocks (approved 2026-12-24, line at `17df600`) | literal limits and the state table. A two-test split reads fine but left the finding in place; no maintenance saving justifies it | 31 |
| E179 | `tests/messaging/limits_and_envelopes.rs:225` Large Assertion Blocks (approved 2026-12-24, line at `17df600`) | literal name, host and address rules. A two-test split added a third block and finding | 31 |
| E180 | `tests/discord/rest.rs:14` Large Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | the shared helper holds the literal request body, order, kind and parent checks | 31 |
| E181 | `tests/discord/rest.rs:52` Large Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | `rest_creates_a_missing_category_and_channel`: two literal request bodies in order | 31 |
| E182 | `tests/discord/rest.rs:132` Large Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | `rest_send_has_headers_mentions_and_fixed_limits`: the accepted send contract (headers, mention suppression, exact accepted size); rejection has its own test | 31 |
| E183 | `tests/quota/daemon_limits.rs:185` Code Duplication (approved 2026-12-24, line at `d3d4c43`) | setup is already shared; the Claude fixture, quota notice and identical-delivery assertions are this test's own | 32 |
| E184 | `tests/quota/daemon_limits.rs:218` Code Duplication (approved 2026-12-24, line at `d3d4c43`) | as E183, with the OMP fixture | 32 |
| E185 | `tests/picker/view.rs:1` file level, Duplicated Assertion Blocks (approved 2026-12-24, line at `d3d4c43`) | three distinct filter-state transitions that state the literal state | 31 |
| E186 | `tests/explain.rs:1` file level, Low Cohesion (approved 2026-12-24, line at `d3d4c43`) | one command's observable states; a probed split kept the finding and added a String Heavy one | 23 |
| E187 | `tests/gateway.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | literal event, identity and text fixtures | 32 |
| E188 | `tests/gateway_bots.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | as E187 | 32 |
| E189 | `tests/slack/watch.rs:1` file level, String Heavy Function Arguments (approved 2026-12-24, line at `d3d4c43`) | the shared Slack envelope fixture with literal fields; this is the finding backlog I32 records | 39 |

## Next-fix queue (not exceptions)

Agreed on 2026-12-23: these findings get ordinary specs, for readability, with no promise that a row clears. Lines are
at `dfb6599`. A spec that finds a change would not read better says so instead of making it.
Spec 3j173 cleared 10 rows (`quota/agy_status.rs` 5, `suggest.rs` 4, `hook.rs` duplicated assertion blocks 1).
Spec 3j188 cleared 4 (`agy_wiring.rs` 2, `prop_messaging.rs` 2).
The other 13 duplication and 2 assertion findings of this queue are exceptions E165 to E179.

No finding is left in the queue; what remains of it is exceptions E180 to E184.

| Kind | Note |
| --- | --- |
| Test name, no finding | `tests/slack/watch/reconnect.rs` `watch_reconnects_after_a_disconnect_envelope_with_a_new_url` serves the same URL twice; it pins a second connection, not a changed URL. Rename when the file is next touched |

## Ambiguous (undecided)

None. The five decided on 2026-12-24 are exceptions E185 to E189 (E189 was the noted `slack/watch.rs` finding).

## Blocked (not exceptions)

Six findings, all waiting on backlog I33, because a change there needs a real OMP smoke run that passes:
five in `tests/omp_smoke.rs`, and `extension/omp.ts:1` Overall Code Complexity. The latter is not claimed to be a
false positive.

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
| 29 | Code Duplication on `tests/mcp/line_limits.rs` at `:24` and `:38` (`mcp_rejects_oversized_line_and_resumes` and `mcp_discards_the_rest_of_an_oversized_line`, after spec 3j161) | each test is a two-to-four line way of sending an oversized line (one write with a newline; 600 000-byte chunks then a newline) followed by the same four-line tail (request too large, a ping answered, stdin closed, a clean exit); they pin different reader paths (the rest of an oversized line is discarded or not). Merging them into one parameterized test would put two reader paths under one name, and a helper for the four-line tail would only move the pair | spec 3j161 section 5 | proposed, owner pending |
| 30 | Large Method on `src/config/daemon_file.rs::resolve_limits` (90 lines, threshold 70) | a flat mapping of ten config keys to ten `Limits` fields and their sources, in evaluation order; no branch. Local closures over `path` were tried in spec 3j166 and left 79 lines; a split into counter and duration halves would pass a bag of values between helpers | spec 3j166 Amendment 1 | architect read the function and ran the scan, 2026-12-22 |
| 31 | Large and Duplicated Assertion Blocks in tests, all 64 rows of triage group E (16 files; extends rows 4 and 10 beyond the files they name) | each block is literal expected values or one linear scenario (state transitions, CLI output, HTTP requests); a table, loop or single-use wrapper would hide what the test pins | per-row read on 124ce0b | developer read each flagged test (one, `daemon_lifecycle.rs::config_show_is_read_only_on_fresh_root`, not to its last line); architect spot-checked, 2026-12-22 |
| 32 | Excess Number and String Heavy Function Arguments in test helpers, 16 rows of triage group G: `test_model`, `new_agent`, `spawn_inner`, `run_binary_with_context`, `start_command`, `start_session`, `bot_event`, `picker_entry`, `status_line_session_sized`, `base_message`, and the file-level ratio in `grants_links_and_env.rs`, `delivery.rs`, `gateway.rs`, `gateway_bots.rs`, `hook.rs`, `statusline/daemon_reports.rs` | field-by-field constructors of an existing type, thin wrappers over an existing spec struct, or inputs that are strings by nature; a parameter object would duplicate the type it builds. The three real rows of the group (`create_confined_with_team`, `create_confined_with_token`, `bridged_omp_session`) are not listed: they get a spec | per-row read on 124ce0b | developer read each; architect spot-checked, 2026-12-22 |
| 33 | Bumpy Road, Complex Conditional, Complex Method and Overall Code Complexity in test support (triage group I): `fake_discord/http.rs::serve_until_stopped`, `common/pty.rs` `Drop`, `daemon_cli/main.rs::screen_contains_until`, `daemon_cli/screen.rs::assert_screen`, `attach_ready` in `delivery.rs` and `hook.rs`, `docs_examples.rs`, `delivery_receipts.test.mjs`, `harness.mjs` teardown | each is a short poll or accept loop with one stop rule, a flat condition, linear tests, or a best-effort teardown where every step must run; a split adds single-caller wrappers. The composer-ready condition shared by `delivery.rs` and `hook.rs` is real duplication and belongs to group F | per-row read on 124ce0b | developer read each; architect spot-checked, 2026-12-22 |
| 34 | Code Duplication in tests, the rows of triage group F left after spec 3j168: `agy_wiring.rs`, `attach_model/input.rs`, `daemon_cli/peer_exit_watch.rs`, `gateway_away_tags.rs`, `messaging/harness_wiring/status_line.rs`, `presence/presence_clock.rs`, `prop_messaging.rs`, `quota/agy_status.rs`, `quota/daemon_limits.rs`, `quota/omp_usage_daemon.rs`, `quota/omp_usage_parsing.rs`, `slack/bots.rs`, `status_layout.rs`, `suggest.rs` | parallel test cases that differ in inputs and literal expectations; a table or helper would hide what each test pins. `daemon_limits.rs`'s shared send step was tried and dropped: it cleared nothing and added a string-argument finding (row 16's ratio) | per-row read on 760f86b | developer read each; architect spot-checked, 2026-12-22 |
| 35 | Large Method and Overall Function Size in tests (triage group H): `agy_plugin.rs` (`Stub::new`), `bridge/main.rs` x2, `codex/main.rs`, `daemon/attach_streams.rs`, `daemon_cli/activity_notices.rs`, `daemon_cli/notice_pins.rs`, `discord/rest.rs`, `messaging/paste_and_teams.rs`, `omp_extension.rs`, `quota/omp_usage_daemon.rs`, `refs_and_list.rs`, `table.rs`, `wire/messaging.rs`, `wire/requests.rs` | each is one scenario, one literal table or one fixture; length comes from literals and a split would separate a step from what it asserts (`omp_smoke.rs` rows stay blocked on backlog I33) | per-row read on 86a37fc | developer read each; architect read the evidence, 2026-12-22 |
| 36 | Low Cohesion in tests (triage group J): `attach_cli/viewer.rs`, `claude_channel.rs`, `config/gateway_file.rs`, `confine/grants_runtime.rs`, `confine/harness_config.rs`, `confine/wrap_and_sockets.rs`, `daemon/attach_streams.rs`, `daemon/status_reporting.rs`, `explain.rs`, `relay/config_loading.rs`, `relay/pairing.rs`, `team/lifecycle.rs`, `team/parse_sessions.rs` | each file covers one subject; independent tests share no local helper, which is what the metric counts | per-file read on 86a37fc | developer read each; architect read the evidence, 2026-12-22 |
