# Spec 3hy: function and module health of the daemon session launch

## 0. Status

LOCKED.

Scope (edit): `src/daemon/launch.rs`, new `src/daemon/session_request.rs`, `src/daemon.rs` (one `mod session_request;` line), `AGENTS.md` (module table: the `daemon` row gains `daemon/session_request.rs`), tests only for Step A gaps (section 2). Does not touch: `plan_confinement`, `prepare_codex`, `start_session_tasks`, `sample_activity`, the channel dialog functions, `kill_session`, `spawn_session`, `into_session_spec`, `messaging`, `confine`, `src/team/**`, `src/commands/launch.rs`, any other file.

Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context_id `a2amx-3hy-daemon-launch-health`. Baseline: whole-tree `cs` warnings 831 (HEAD 0c5c638). Public test seams: `Request::NewSession` over the daemon connection (`tests/daemon/session_creation.rs`, `tests/daemon/confine.rs`, `tests/teams/team_validation.rs`, `tests/human_inbound/remote_mode.rs`).

## 1. Why

`cs check src/daemon/launch.rs` reports (score 8.20): `:1` Low Cohesion, `:311` Excess Number of Function Arguments (`apply_session_identity_env`, 5 counting `self`), `:385` Large Method (`create_session`, 72 lines).

- About 210 lines of `launch.rs` (`:19-34` the `NewSessionValidation` struct, `:107-119` `split_confine`, `:181-288` and `:458-545` the `validate_*` family) are pure functions over a request: no `self`, no lock, no I/O. They are one responsibility (is this `NewSession` request acceptable) beside session preparation, task spawning and kill. Moving them into their own module is the cohesion fix; `launch.rs` keeps the work that needs the runtime.
- `apply_session_identity_env` needs `self` only for `self.host_name`, to build the address it exports. The caller can compute the address (copy: the caller computes the derived value) and the function becomes a free function of three arguments.
- `create_session` is 72 lines against a 70 threshold. The two admission steps at its top (`split_confine`, then `validate_new_session_request`) are one decision, "admit the raw request", and become one call.

Rejected: splitting `start_session_tasks`/`sample_activity`/channel dialog into a `session_tasks` module (not flagged, not needed to clear a finding; separate follow-up if Low Cohesion remains). Rejected: reusing `src/team/validate.rs` checks (they validate `TeamSession` file entries and return `anyhow` errors with other texts; the daemon texts are pinned and differ).

## 2. Step A: pins (first, green on the old code)

The validation messages and their precedence are already pinned by `tests/daemon/session_creation.rs:4` `new_session_validation_messages_and_precedence`, `:312` `failed_validation_does_not_burn_session_number_and_precedence_is_exact`, `tests/daemon/confine.rs` (nested confinement, `expected new_session`), `tests/teams/team_validation.rs` (team scope messages), `tests/human_inbound/remote_mode.rs` (remote needs confined). The developer lists, for each error literal (messages with their pins as the consultant found them: `new_session_validation_messages_and_precedence` `session_creation.rs:4`, `failed_validation_...precedence_is_exact` `:312`, `team: {error}` exact at `:465`, `nested confinement` exact at `tests/daemon/confine.rs:232`, team scope literals in `tests/teams/team_validation.rs`; candidates still to check: `session {watcher} watches itself` (only `tests/daemon_cli/daemon_lifecycle.rs:264`, `contains("watches itself")`, so the `session ` prefix is unpinned), `control_from entry`, `watch entry`, the role and reset-step validation) in the moved family (section 6 claims table), the test that fails if that literal changes, and adds a pin only for a literal with none. Candidates to check first: `control_from entry`, `watch entry`, the role validation, the reset-steps validation, the `activity` validation prefixed `session {unnamed}:`, `session id space exhausted` (no seam: expected survivor). New pins are green on the old code and run before any edit.

The identity-env behavior is already pinned through the child's environment by `tests/broker/sessions_and_naming.rs:615` `session_identity_env_named_with_role`, `:637` `_unnamed_without_role` (expects `sN@host-a` and an empty role), `:652` `_overrides_request_env`, `:677` `_ignores_daemon_ambient_role` and `:701` `_confined_session`. The Codex role carrier read before the strip is pinned in `tests/codex/` (`A2AMX_ROLE` hits in `tests/codex/main.rs` and `tests/codex/app_server_launch.rs`); the developer names the exact test, and adds a pin only if none fails when the carrier read is removed. `tests/daemon/session_creation.rs:551` covers channel env and `NO_AUTHORIZE` stripping, not identity.

## 3. Step B: target shape

1. New `src/daemon/session_request.rs` (private module of `daemon`, `mod session_request;` in `src/daemon.rs`). It holds, as free functions and the existing struct moved unchanged:
   - `pub(super) fn admit(request: Request) -> Result<Admitted, String>` where `pub(super) struct Admitted { pub(super) confine: Option<confine::ConfineRequest>, pub(super) request: Request, pub(super) heartbeat: Option<Duration> }` (the struct and its fields are `pub(super)` so the sibling `launch.rs` can name and read them, and so no private type appears in a `pub(super)` signature). It does exactly what `create_session` does at `:389-397` today: `split_confine`, then `validate_new_session_request(&request, confine.is_some())`, returning the first error unchanged.
   - Private to the module: `NewSessionValidation`, `split_confine`, `has_valid_geometry`, `validate_session_inputs`, `validate_team_and_role`, `validate_confinement_preconditions`, `validate_new_session_params`, `validate_new_session_request`, `validate_watch_entries`, `validate_watch_lists`, `validate_allow_entries`, `validate_team_allow_scope`, `validate_session_agent_allow_scope`, `validate_team_scope`. Bodies, messages and call order are unchanged; they lose the `Self::` receiver only. No function body is rewritten.
2. `launch.rs`: `create_session` begins `let mut admitted = match session_request::admit(request) { Ok(admitted) => admitted, Err(message) => return Ok(Response::Error { message }) };` (four lines under rustfmt) and reads `&mut admitted.request`, `admitted.confine` and `admitted.heartbeat` at the use sites (disjoint field borrows and moves). Do not destructure into a struct pattern: rustfmt prints it vertically and `create_session` stays over 70 lines. `team_settings_conflict` and `check_team_and_name` stay in `launch.rs` (they read `self.sessions`).
3. `apply_session_identity_env` becomes a free function `fn apply_session_identity_env(address: String, role: Option<&str>, env: &mut Vec<(String, String)>) -> Option<String>` in `launch.rs`; its one caller first binds `let address = messaging::address(name.as_deref(), &id.0, &self.host_name);` and then calls it on one line (an inline argument makes rustfmt print one argument per line and adds three lines). The function sits outside `impl Runtime`, next to `into_session_spec`. Line budget: counted after `cargo fmt`, `create_session` is 72 - 5 + 0 = 67 lines (margin 3); the developer reports the `cs` figure. `launch.rs` drops `use std::collections::HashSet` (only `validate_allow_entries` used it); `session_request.rs` imports `HashSet`, `Duration`, `confine`, `messaging` and `wire::Request`. The comment at `launch.rs:597-599` naming `apply_session_identity_env` stays valid. Body otherwise unchanged (the `A2AMX_SESSION` push receives the argument).
4. Behavior byte-identical: same messages, same order of checks, same order of the creation gate (`begin_creation` after validation, `check_team_and_name` inside the gate).
5. `AGENTS.md` module table: the `daemon` row's `daemon/launch.rs` entry loses "validation" and a new entry names `daemon/session_request.rs` (session request admission: the nested-confine split and every `NewSession` validation message, pure; not message admission, which is `daemon/admission.rs`).

Expected `cs`: `launch.rs` `:311` and `:385` clear; Low Cohesion may remain (state it in the report; do not chase it with further moves in this spec). `session_request.rs` must be cs clean: the largest function `validate_session_inputs` is cc 7 by hand count (base 1, geometry if +1, `if let` +1, `if ... &&` +2, `if let ... && let` +2; 8 if `cs` counts the `.map` closure), threshold 9. The new file concentrates `&str`/`&[String]` parameters (about 11 of 23), so a file-level `String Heavy Function Arguments` finding is possible: the developer runs `cs` on the new file before finishing; if it fires, the developer reports it and does not add helpers or suppressions, and the architect decides (the finding would be accepted only if the whole-tree count still falls).

## 4. Out of scope

Any behavior or message change; `start_session_tasks`, `sample_activity`, channel dialog, `kill_session`, `plan_confinement`, `prepare_codex`; a `session_tasks` module; `src/team/validate.rs`; the changelog (no user-visible change).

## 5. Trust boundary

`NewSession` requests come from authenticated clients; the moved code is the admission check for them. The change moves it without altering any check, so no new path. Acceptance names the existing abuse-case pins (nested confinement, remote without confinement, confinement without cwd) as contract tests that must pass unchanged.

## 6. Acceptance

- `cargo test > <log> 2>&1`, sum the `test result` lines: 0 failed; confined tests run, not skipped (bwrap present).
- `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`.
- `CS_DISABLE_VERSION_CHECK=1 cs check src/daemon/launch.rs src/daemon/session_request.rs`: no `:311` or `:385` finding; `session_request.rs` clean; whole-tree count below 831.
- Literal check by the tester: the sorted multiset of string literals extracted from `git show HEAD:src/daemon/launch.rs` equals that of the new `launch.rs` plus `session_request.rs` (the tester shows the extraction command). The moved bodies are token-identical after removing `Self::` and running `cargo fmt` (indentation and rustfmt reflow differ; tokens do not). `git diff` does not show the untracked new file: the tester uses `git diff --no-index /dev/null src/daemon/session_request.rs`.
- Mutation check by the tester only (scratch `target/scratch/3hy/`): each error literal in the moved family changed (the pin named per literal), the check order of `validate_new_session_params` swapped, `validate_team_allow_scope` and `validate_session_agent_allow_scope` swapped inside `validate_team_scope`, the heartbeat and activity checks swapped in `validate_session_inputs`, `admit` passing `true` or `confine.is_none()` as `confined`, `admit` validating before `split_confine`, `session ` dropped from the watches-itself literal (expected survivor unless Step A adds a pin), `split_confine` nested check removed, `heartbeat` dropped from `Admitted`, `A2AMX_SESSION` address built from the id instead of the name (expected kill `sessions_and_naming.rs:615` or `:652`), role empty-string replaced by `None`-skip. The tester names the killing test per mutant; unreachable ones (`session id space exhausted`) are expected survivors.

## 7. Claims

| claim | file:line or test | verified how |
| --- | --- | --- |
| cs findings on launch.rs are `:1`, `:311`, `:385` | `cs check src/daemon/launch.rs` | run today on 0c5c638 |
| the validate family has no caller outside launch.rs | grep of `split_confine`, `validate_new_session`, `has_valid_geometry`, `validate_session_inputs`, `validate_team_and_role`, `validate_confinement_preconditions`, `NewSessionValidation`, `apply_session_identity_env`, `team_settings_conflict`, `check_team_and_name` over src and tests | run: the only hit outside launch.rs is a comment naming `team_settings_conflict` at `tests/teams/team_validation.rs:362` |
| `src/daemon/` has no subdirectories, modules are flat files declared in `src/daemon.rs:21-33` | `ls src/daemon`, `src/daemon.rs` | read |
| the validate functions use no `self` | `launch.rs:107-119`, `:181-288`, `:458-545` (`plan_confinement` `:123-179` takes `&self` and stays) | read (associated fns without receiver; `team_settings_conflict` and `check_team_and_name` are the two that read `self.sessions` and stay) |
| `apply_session_identity_env` has one caller and uses `self` only for `host_name` | `launch.rs:311-329`, `:420` | read |
| error literals are pinned by named tests | table to be filled by the developer (section 2) | pending |

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (consultant session, model not exposed to the architect); developer Gemini 4 Hydrogen (Medium) on antigravity (no advisor); tester opencode-go/deepseek-v4.1-flash on OMP (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the target shape would not clear `create_session` Large Method: a struct-pattern destructure and an inline `messaging::address(...)` argument both grow under rustfmt (74 lines, still flagged) | spec changed to bind `admitted` whole and bind `address` first; line budget stated after `cargo fmt` (67) |
| draft review | consultant | `Admitted` visibility unstated: sibling-module field access and `-D warnings` (`private_interfaces`) need `pub(super)` | stated in section 3 |
| draft review | consultant | the acceptance `git diff` cannot see the untracked new file, and "byte for byte" was false after de-indentation and removing `Self::` | acceptance changed to a literal-multiset diff, token-identity after `cargo fmt`, and `git diff --no-index` |
| draft review | consultant | section 2 named the wrong test for the identity env (the real pins are `tests/broker/sessions_and_naming.rs:615-701`); the `session {watcher} watches itself` prefix had no exact pin; wrong line anchors (`:19-34`, `:107-119`) and a wrong claim about `self` use | section 2, section 7 and the anchors corrected; the pin added in Step A |
| draft review | consultant | a file-level `String Heavy Function Arguments` finding was possible on the new file | developer ran `cs` first; the file scored 10.00 |
| tester pass | tester (deepseek-v4.1-flash) | mutant M1 first targeted a substring test and survived; the exact pin is `tests/daemon/confine.rs:232` | rerun on the exact pin, killed; recorded as test-strength context |
| tester pass | tester (deepseek-v4.1-flash) | the tester printed environment variable names with `env \| cut -d= -f1` (no values) against the "no env/printenv" rule | recorded as a procedural deviation, no secret exposed |
| tester pass | tester (deepseek-v4.1-flash) | the tester's whole-tree file list omitted the four tracked `.semgrep/tests/*.rs` files; the count (828) was unaffected | corrected by the tester (m_9918) |
| architect review | consultant | F1: `create_session` mutates `admitted.request` through a borrow, then moves it; destructure `admitted` into locals | declined: rustfmt prints the three-field pattern vertically (about five lines), which would put `create_session` back over 70 lines |
| architect review | consultant | F2, F3, F4: the own-name `validate_name` in `check_team_and_name` belongs with the moved cluster but moving it changes error precedence; `validate_new_session_params`, `has_valid_geometry` and `validate_team_scope` are metric-era pass-throughs; the module mixes `Result<_, String>` and `Option<String>` errors | follow-ups, not in a move-only spec |
| push gate | architect | `cs delta` reports the pre-existing table test `new_session_validation_messages_and_precedence` (208 lines) twelve lines longer from the new self-watch pin row | accepted: the whole-tree count falls 831 to 828; the table is split in the later tests batch |

Mutation result: 33 mutants, 33 killed; `session id space exhausted` has no seam (expected survivor).
