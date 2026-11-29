# Spec 3ia: new-session validation reads like one piece of code

## 0. Status

LOCKED after consultant reviews m_9957 and m_9962 (all findings applied; no third review). Context `a2amx-3ia-session-request-tidy`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Not a cs spec: it removes what a maintainer would trip over in `src/daemon/session_request.rs`; spec 3hy moved that code verbatim and left metric-era leftovers.

Scope (may edit): `src/daemon/session_request.rs`, `src/daemon/launch.rs` (`check_team_and_name` and its one call in `create_session` only), `tests/daemon/session_creation.rs` (add named pins; change exactly the three assertions named in section 3).
Does not touch: the wire `Request`, `messaging.rs`, any error text, `team.rs`, `commands/launch.rs`, `docs/backlog.md` (a historic record; its mentions of the old names stay), `AGENTS.md` (the module row stays accurate).

## 1. Why

`session_request.rs` mixes two error styles (`Option<String>` for the watch, allow and team checks; `Result<_, String>` for the rest), keeps a one-condition helper with one caller (`has_valid_geometry`), a three-call sequencer in its own function beside the function that builds its argument (`validate_new_session_params`), a two-line composer with one caller (`validate_team_scope`) and two single-caller functions for two loops (`validate_watch_lists`, `validate_watch_entries`). One pure check, the session's own name, sits in `launch.rs::check_team_and_name`, run under the creation gate with the checks that need the registry. A reader has to open both files to learn what a valid NewSession is, and meets both error styles one hop away.

Rejected here: renaming the module and a named wire struct for `NewSession` (a wire change, own spec); any message text change.

## 2. Target shape

1. Every validator in `session_request.rs` and the registry check in `launch.rs` returns `Result<(), String>` (`Result<Option<Duration>, String>` where it yields the heartbeat). `create_session` keeps `Err(message) => return Ok(Response::Error { message })` at its one call (it returns `anyhow::Result<Response>`; `?` on a `String` error would turn a client error into an internal one), as the call to `admit` already does. Messages are byte-identical.
2. `has_valid_geometry` is inlined into `validate_session_inputs` (one condition, one caller).
3. `validate_new_session_params` is folded into `validate_new_session_request`: build the `NewSessionValidation`, call `validate_session_inputs`, `validate_team_and_role`, `validate_confinement_preconditions` in that order, return the heartbeat. The struct stays (14 borrowed fields; without it each validator takes 6 to 8 arguments).
4. `validate_team_scope` is removed: `validate_team_and_role` calls `validate_team_allow_scope(scope)?` and `validate_session_agent_allow_scope(scope, name)?` itself. `validate_watch_entries` is merged into `validate_watch_lists` (one function, two loops: control_from entries, then watch entries).
5. The own-name check (`messaging::validate_name(name)`, same error text) moves into `validate_session_inputs`, directly after the geometry check and before everything else that can mention the name. `check_team_and_name` keeps the two checks that need the running registry and is renamed `check_against_registry`: team settings conflict (running sessions only), then "session name {name} is already in use" (every registered session, exited ones included).
6. Precedence, stated completely. Unchanged: nested confine, geometry, then (inside `admit`) reset steps, control_from and watch lists, heartbeat, activity, team scope, role, remote, cwd; then under the gate team conflict, then name in use. Changed: an invalid own name now beats reset steps, control_from/watch entries, heartbeat, activity, team scope, role, remote/cwd preconditions and the team conflict (before: all of those first, the name after the conflict). Reason: a name is checked before it is quoted in a message (`session {name}: ...`, `session {name} watches itself`), and an invalid name no longer takes the creation gate. No message text changes.
7. B2 stays: `validate_session_agent_allow_scope` says "allow needs a private team" for the agents list (an old text, frozen by tests). Add a one-line comment saying so, so no one "fixes" it here.

## 3. Pins (first)

New named tests in `tests/daemon/session_creation.rs` (through the daemon with `Client::request`; no rows added to the existing tables). Expected invalid-name text: `invalid name "Bad_Name": expected [a-z0-9][a-z0-9-]{0,62}`.
- `invalid_own_name_does_not_burn_a_session_number` (contract: passes before and after).
- `invalid_own_name_precedes_a_team_settings_conflict` (RED on old code: old reports `team <t> is already running with different settings`).
- `invalid_own_name_precedes_reset_role_and_heartbeat_errors` (RED on old code): one request per case, each with own name `Bad_Name` and one other error, each expecting the invalid-name text: reset steps `["clear"]` (old: `reset step 1 must start with '/'`; this case kills every placement of the check except right after geometry), role `""` (old: `role must not be empty`), heartbeat 1 with no watch (old: `session Bad_Name: heartbeat needs a non-empty watch`).
- `zero_dimensions_precede_an_invalid_own_name` (contract, kills a swap with the geometry check).
- `nested_confine_precedes_an_invalid_own_name` (contract: `nested confinement requests are not allowed`).

Three existing assertions pin the old order. Two become duplicates of rows that already pin the same error with no name and are deleted, adding no rows (the new pin above covers the order they pinned): `tests/daemon/session_creation.rs:164-175` (role `""`, same as `:116-127`) and `:176-187` (heartbeat without watch, same as `:104-115`). The third, `:392-409` (watch entry before heartbeat), stays: drop its `*name = ...` line so the request keeps `base_request`'s `None`. Every other existing pin stays unchanged and green: `new_session_validation_messages_and_precedence`, `failed_validation_does_not_burn_session_number_and_precedence_is_exact` (name in use at `:555`), `concurrent_new_session_with_one_name_creates_exactly_one`, `tests/teams/team_validation.rs::new_session_team_validation_messages_and_precedence` and `new_session_team_conflict_precedes_in_use_name`.

## 4. Out of scope

Renaming `session_request.rs`; a typed `NewSession` wire struct (also ends the second destructure and the second `expected new_session` bail in `create_session`, `launch.rs:248-260`); moving the registry checks into `admit` (they need the registry); the CLI's own control_from and watch name checks (`commands/launch.rs:415-418`); splitting the large table tests (tests batch).

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `rg 'Option<String>' src/daemon/session_request.rs src/daemon/launch.rs` matches no validator or check return type; the one expected match is `apply_session_identity_env` in `launch.rs` (it returns the Codex role, not a check).
- `rg 'validate_name' src/daemon/launch.rs` matches nothing; `rg 'has_valid_geometry|validate_new_session_params|validate_team_scope|validate_watch_entries|check_team_and_name' src tests` matches nothing.
- cs: `session_request.rs` and `launch.rs` stay 10.00; whole tree not above 828.
- Mutation (tester, scratch copy), each killed by a named test: drop the own-name check; move it after the reset check (`invalid_own_name_precedes_reset_role_and_heartbeat_errors`, reset case); move it after the role check and after the heartbeat check (same pin, role and heartbeat cases); move it after the team conflict check (`invalid_own_name_precedes_a_team_settings_conflict`); swap it with geometry (`zero_dimensions_precede_an_invalid_own_name`); change one `?` in a merged watch-list loop (the watch rows of `new_session_validation_messages_and_precedence`); make the team conflict check include exited sessions (`tests/teams/team_validation.rs:362-391`, inside `new_session_team_conflict_precedes_in_use_name`).
- Design read (consultant): would a senior developer write these two files this way without the cs history? The review record says for each change whether it is engineering or cs-driven.

## Amendment 1

After the developer's BLOCKED (m_9967). The spec claimed that the own names in `tests/teams/team_validation.rs` are all valid and that file stays unchanged; both consultant reviews repeated it. One row is not: `new_session_team_conflict_precedes_in_use_name` (`tests/teams/team_validation.rs:344-348`) uses `"Bad_Name"` as the session's own name to test a bad entry in the session allow list. With the own-name check ahead of team scope the row now reports the own-name error, which is the intended order of section 2 item 6; the row's own intent is the allow-entry error.

1. Scope adds `tests/teams/team_validation.rs`, exactly that one row: change its own name (the first tuple element, also the assertion label) from `"Bad_Name"` to `"valid-owner"`; the team scope, the expected text and every other row stay unchanged.
2. Section 3 "stays unchanged" no longer lists `new_session_team_conflict_precedes_in_use_name` as unchanged apart from that one row.
3. `cs` on the inlined geometry check: `argv.is_empty() || cols == 0 || rows == 0` is a three-term guard clause with one error message. Inlining it is the clearer code; the Complex Conditional finding on `session_request.rs` (9.68) is accepted and recorded as accepted debt, not split (the old helper existed to avoid this finding). The whole-tree count must still not rise above 828.
