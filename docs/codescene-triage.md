# CodeScene triage

Triage of the 270 findings left after spec 3j163 (255 after spec 3j164, 245 after spec 3j165, 244 after spec 3j166, 233 after spec 3j167, 228 after spec 3j168, 226 after spec 3j169, 221 after spec 3j170)

Accounting at 214 (after spec 3j173): 207 are candidates in `cs-false-positive-candidates.md` (148 approved as exceptions on 2026-12-23; the other 59 are 45 in the next-fix queue there, 4 added by spec 3j172 and not reviewed, 3 left by spec 3j171 and 7 ambiguous), 2 are noted elsewhere (`render_envelope` excess arguments, a real design choice that needs the owner's go; String Heavy on `tests/slack/watch.rs`, backlog I32), 5 are blocked on backlog I33. No other finding is known to be worth a change.

The groups below are by shared cause. One spec takes a whole group or a
large part of one, never a single finding. Update the group here when a spec clears or reclassifies its rows; do not triage
again. Current rows: `scripts/codescene-count.sh scan --index`. The grouping is by path and rule; each spec still reads the code.

| Group | Findings | What |
| --- | --- | --- |
| A | 41 | Already in docs/cs-false-positive-candidates.md (no spec; owner decides at the end) |
| B | 12 | slack watch tests: candidate row 11 predates the file split; re-verify first |
| C | 3 | extension/omp.ts (done, 3j164) |
| D | 5 | Function-level and file-level leftovers in src/ (candidates to verify, render_envelope needs the owner) |
| E | 64 | Assertion blocks in tests (2-3 specs, by test area) |
| F | 41 | Duplicated test scenarios (2-3 specs) |
| G | 19 | Test helper argument shape (one spec) |
| H | 21 | Long test methods (merge into the specs for the same files) |
| I | 20 | Complex logic in test support code (one spec) |
| J | 18 | Low cohesion not yet listed (check each: fix or add as candidate) |

## A. Already in docs/cs-false-positive-candidates.md (no spec; owner decides at the end)

- `src/client.rs`: Excess Number of Function Arguments (candidate 14)
- `src/commands/team/dry_run.rs`: Excess Number of Function Arguments (candidate 15)
- `src/daemon.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/daemon/reports.rs`: Overall Code Complexity (candidate 13)
- `src/daemon/session_request.rs`: Complex Conditional (candidate 17)
- `src/discord.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/grant.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/messaging/envelope.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/messaging/validation.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/slack.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/store.rs`: Code Duplication x6 (candidate 1/12)
- `src/team/confine_table.rs`: String Heavy Function Arguments (candidate 5b/16)
- `src/team/resolve.rs`: String Heavy Function Arguments (candidate 5b/16)
- `tests/activity.rs`: Code Duplication x7 (candidate 21)
- `tests/auto_confine/git_config_limits.rs`: Code Duplication x2 (candidate 22)
- `tests/confine/harnesses/wrap.rs`: Large Method (candidate 20)
- `tests/confine/hides_and_finish_order.rs`: Low Cohesion (candidate 23)
- `tests/confine/plan_limits.rs`: Low Cohesion (candidate 23)
- `tests/daemon/session_creation.rs`: Low Cohesion (candidate 25)
- `tests/emulator_render/full_render.rs`: Code Duplication x2 (candidate 19)
- `tests/human_inbound/bot_reply.rs`: Code Duplication x2 (candidate 26-28)
- `tests/human_inbound/gateway_capability.rs`: Code Duplication x2 (candidate 26-28)
- `tests/human_inbound/rate_limits.rs`: Code Duplication x2 (candidate 26-28)
- `tests/mcp/line_limits.rs`: Code Duplication x2 (candidate 29)

## B. slack watch tests: candidate row 11 predates the file split; re-verify first

- `tests/slack/watch.rs`: Excess Number of Function Arguments
- `tests/slack/watch.rs`: String Heavy Function Arguments
- `tests/slack/watch/credentials.rs`: Code Duplication x4
- `tests/slack/watch/events.rs`: Code Duplication x4
- `tests/slack/watch/reconnect.rs`: Code Duplication x2

## C. extension/omp.ts (done in spec 3j164; 3 rows left and accepted)

- `extension/omp.ts`: Complex Method x2 (`expireReceipts` and the `session_start` handler, both cc 9)
- `extension/omp.ts`: Overall Code Complexity

## D. Function-level findings in src/ and build.rs (done in specs 3j165 and 3j166 except these five)

- `src/config/daemon_file.rs`: Large Method (candidate row 30)
- `src/messaging/envelope.rs`: Excess Number of Function Arguments
- `src/prefix.rs`: Primitive Obsession
- `src/relay_files.rs`: Overall Code Complexity
- `src/slack/watch.rs`: Overall Code Complexity

## E. Assertion blocks in tests (all candidates, row 31; no spec)

- `tests/codescene_count/scan.rs`: Large Assertion Blocks x6
- `tests/confine/plan_basics.rs`: Large Assertion Blocks x4
- `tests/daemon/status_reporting.rs`: Large Assertion Blocks x3
- `tests/daemon_cli/daemon_lifecycle.rs`: Large Assertion Blocks x4
- `tests/delivery.rs`: Large Assertion Blocks x5
- `tests/discord/rest.rs`: Large Assertion Blocks x5
- `tests/emulator_roundtrip.rs`: Large Assertion Blocks x6
- `tests/hook.rs`: Duplicated Assertion Blocks
- `tests/messaging/limits_and_envelopes.rs`: Large Assertion Blocks x8
- `tests/picker/view.rs`: Duplicated Assertion Blocks
- `tests/picker/view.rs`: Large Assertion Blocks x6
- `tests/prefix.rs`: Large Assertion Blocks x4
- `tests/refs_and_list.rs`: Large Assertion Blocks x5
- `tests/status/styling_and_edges.rs`: Duplicated Assertion Blocks
- `tests/status/team_line.rs`: Duplicated Assertion Blocks
- `tests/team/lifecycle.rs`: Large Assertion Blocks x4

## F. Duplicated test scenarios (spec 3j168 done; the rest are candidates, row 34)

- `tests/agy_wiring.rs`: Code Duplication x4
- `tests/attach_model/input.rs`: Code Duplication x2
- `tests/daemon_cli/peer_exit_watch.rs`: Code Duplication x2
- `tests/discord/gateway_session.rs`: Code Duplication x2
- `tests/gateway_away_tags.rs`: Code Duplication x3
- `tests/messaging/harness_wiring/status_line.rs`: Code Duplication x2
- `tests/presence/presence_clock.rs`: Code Duplication x2
- `tests/prop_messaging.rs`: Code Duplication x2
- `tests/quota/agy_status.rs`: Code Duplication x5
- `tests/quota/daemon_limits.rs`: Code Duplication x2
- `tests/quota/omp_usage_daemon.rs`: Code Duplication x2
- `tests/quota/omp_usage_parsing.rs`: Code Duplication x2
- `tests/slack/bots.rs`: Code Duplication x5
- `tests/status_layout.rs`: Code Duplication x2
- `tests/suggest.rs`: Code Duplication x4

## G. Test helper argument shape (candidates row 32, except `create_confined_*` and `bridged_omp_session`)

- `tests/attach_model/main.rs`: Excess Number of Function Arguments
- `tests/common/mod.rs`: Excess Number of Function Arguments x3
- `tests/common/pty.rs`: Excess Number of Function Arguments
- `tests/confine/grants_links_and_env.rs`: String Heavy Function Arguments
- `tests/delivery.rs`: String Heavy Function Arguments
- `tests/explain.rs`: Excess Number of Function Arguments x3
- `tests/gateway.rs`: String Heavy Function Arguments
- `tests/gateway_bots.rs`: Excess Number of Function Arguments
- `tests/gateway_bots.rs`: String Heavy Function Arguments
- `tests/hook.rs`: String Heavy Function Arguments
- `tests/picker/view.rs`: Excess Number of Function Arguments
- `tests/quota/daemon_limits.rs`: Excess Number of Function Arguments
- `tests/quota/omp_usage_daemon.rs`: Excess Number of Function Arguments
- `tests/statusline/daemon_reports.rs`: String Heavy Function Arguments
- `tests/table.rs`: Excess Number of Function Arguments

## H. Long test methods (2 done in spec 3j169; the rest are candidates, row 35)

- `tests/agy_plugin.rs`: Large Method x2
- `tests/bridge/main.rs`: Large Method x2
- `tests/codex/main.rs`: Large Method
- `tests/daemon/attach_streams.rs`: Overall Function Size
- `tests/daemon_cli/activity_notices.rs`: Large Method
- `tests/daemon_cli/notice_pins.rs`: Large Method
- `tests/discord/gateway_session.rs`: Overall Function Size
- `tests/discord/rest.rs`: Large Method
- `tests/explain.rs`: Large Method
- `tests/messaging/paste_and_teams.rs`: Large Method
- `tests/omp_extension.rs`: Large Method
- `tests/omp_smoke.rs`: Large Method x2
- `tests/quota/omp_usage_daemon.rs`: Large Method x2
- `tests/refs_and_list.rs`: Large Method
- `tests/table.rs`: Large Method
- `tests/wire/messaging.rs`: Large Method
- `tests/wire/requests.rs`: Large Method

## I. Complex logic in test support code (spec 3j167 done; `omp_smoke.rs` blocked on backlog I33; the rest are candidates, row 33)

- `tests/common/fake_codex.rs`: Complex Method
- `tests/common/fake_discord/guild.rs`: Bumpy Road Ahead
- `tests/common/fake_discord/guild.rs`: Complex Conditional
- `tests/common/fake_discord/http.rs`: Bumpy Road Ahead
- `tests/common/pty.rs`: Complex Conditional
- `tests/common/status_layout.rs`: Bumpy Road Ahead
- `tests/common/status_layout.rs`: Deep, Nested Complexity
- `tests/daemon_cli/main.rs`: Complex Conditional
- `tests/daemon_cli/screen.rs`: Complex Conditional
- `tests/delivery.rs`: Complex Conditional
- `tests/docs_examples.rs`: Bumpy Road Ahead
- `tests/hook.rs`: Complex Conditional
- `tests/omp_extension/delivery_receipts.test.mjs`: Overall Code Complexity
- `tests/omp_extension/harness.mjs`: Bumpy Road Ahead
- `tests/omp_extension/harness.mjs`: Complex Method
- `tests/omp_smoke.rs`: Bumpy Road Ahead (blocked: backlog I33)
- `tests/omp_smoke.rs`: Complex Conditional (blocked: backlog I33)
- `tests/omp_smoke.rs`: Complex Method (blocked: backlog I33)
- `tests/privilege.rs`: Bumpy Road Ahead
- `tests/privilege.rs`: Complex Method

## J. Low cohesion (five files split in spec 3j170; the rest are candidates, row 36)

- `tests/attach_cli/viewer.rs`: Low Cohesion
- `tests/broker/sessions_and_naming.rs`: Low Cohesion
- `tests/claude_channel.rs`: Low Cohesion
- `tests/config/gateway_file.rs`: Low Cohesion
- `tests/confine/git_dirs_and_roots.rs`: Low Cohesion
- `tests/confine/grants_runtime.rs`: Low Cohesion
- `tests/confine/harness_config.rs`: Low Cohesion
- `tests/confine/wrap_and_sockets.rs`: Low Cohesion
- `tests/daemon/attach_streams.rs`: Low Cohesion
- `tests/daemon/status_reporting.rs`: Low Cohesion
- `tests/explain.rs`: Low Cohesion
- `tests/gateway_background.rs`: Low Cohesion
- `tests/relay/config_loading.rs`: Low Cohesion
- `tests/relay/pairing.rs`: Low Cohesion
- `tests/team/lifecycle.rs`: Low Cohesion
- `tests/team/parse_sessions.rs`: Low Cohesion
- `tests/team/plan_and_status.rs`: Low Cohesion
- `tests/team/team_config.rs`: Low Cohesion
