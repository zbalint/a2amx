# Spec 3j10: team-file validation names its repeated steps (session errors, activity cycle search)

## 0. Status

DRAFT (pre-lock). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j10-2026-12-06`. Developer plan file: `target/scratch/3j10/plan.md`.
Developer: junior (behaviour-preserving moves in one 252-line module; the design is fixed below).

**Scope (may be edited):** `src/team/validate.rs`; named pins appended to `tests/team/team_config.rs` (the existing `activity notices would loop` test is there) and, if a pin needs another message path, `tests/team/reset_and_validation.rs`. No existing test is edited or moved.
**Does not touch:** `src/team.rs`, `src/team/directory.rs` (its own spec: it decides which directories a session may not run in, a safety path), `src/commands/`, `docs/` (no responsibility moves), `CHANGELOG.md` (no user-visible change), `Cargo.toml`, `.semgrep/`, `scripts/`, every other test.
Public test seam: `team::parse(text, cwd, flag)` as `tests/team/*` already uses it; no private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/team/validate.rs` has four: Complex Method (cc 9) and Bumpy Road (3 bumps) in `activity_cycle` (`:34`), and Code Duplication at `validate_session_reset` (`:190`) and `validate_session_heartbeat` (`:224`).

- `activity_cycle` does three jobs in one function with a nested `fn visit` inside it: build the "watched by" edges of the sessions that have an activity block, search them depth first for a cycle, and order the cycle's members by their place in the team file.
- Four validators repeat `.map_err(|error| anyhow::anyhow!("session {}: {error}", session.name))` five times (activity twice, reset, heartbeat, role); two of them also share an "if a value is present and its precondition fails" shape.

A senior developer would name the error prefix once and give the cycle search its three steps. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| Four validators (activity, reset, heartbeat, role) repeat the `"session {}: {error}"` map_err on a `Result<_, impl Display>` (`parse_interval`, `validate_reset_steps`, `validate_role`); `validate_session_name` and `validate_session_links` use different message formats and stay as they are. | `src/team/validate.rs:19,23,198,235,247` | read |
| `activity_cycle` has two callers' worth of behaviour: the edges point from a watched name to its watchers, only sessions with `activity.is_some()` add edges, and only watched names that exist in the team count. | `:34-52` | read |
| The cycle returned is ordered by position in the team file, so the message names members in file order whichever node the search entered first. | `:81-87`, `tests/team/team_config.rs:112,139` | read |
| `validate_sessions` and `validate_session_confine` have callers outside the module; every other function here is private. | `src/team.rs:16-17,307,746`, `src/commands/team.rs`, `src/commands/team/dry_run.rs` | read |
| The existing team tests pin the messages for: activity needs a watch, needs a duration, would loop (two and three members), one attach, watches itself, heartbeat needs a watch, reset empty, whitespace in command[0], append-system-prompt-file, remote needs confine, duplicate name, watch entry. They are the safety net for the error text; none was probed against a mutant. | `tests/team/*` | read (file names only; no claim of coverage: see section 4) |

## 3. Target shape

All in `src/team/validate.rs`; names are the contract, bodies may differ in detail.

1. `fn in_session<T, E: std::fmt::Display>(session: &TeamSession, result: Result<T, E>) -> anyhow::Result<T>`: maps the error to `session {name}: {error}`. The five `map_err` repeats become `in_session(session, parse_interval(value, "heartbeat"))?` (and likewise for reset steps, role, `activity working_after`, `activity idle_after`). `validate_session_name` and `validate_session_links` keep their own formats. This helper has five callers; it is not a single-use wrapper.
2. `fn watcher_edges(sessions: &[TeamSession]) -> HashMap<&str, Vec<&str>>` (free, pure): the edge map as today (watched name to the names of its watchers that have an activity block, watched names outside the team ignored).
3. `fn find_cycle<'a>(sessions: &'a [TeamSession], edges: &HashMap<&'a str, Vec<&'a str>>) -> Option<Vec<&'a str>>` holds the depth first search (the nested `visit` becomes a private free function `visit_node` next to it, same state values: unvisited, on stack, done), iterating the sessions in file order as today.
4. `activity_cycle` keeps its name and signature and only composes the two and sorts the cycle by file position (`cycle.sort_by_key(position in sessions)`, the `usize::MAX` fallback kept).
5. Flatten `validate_session_reset` and `validate_session_heartbeat`: early return on `None` (`let Some(x) = &session.f else { return Ok(()) };`), then the precondition `bail!`, then `in_session(...)`. The message text does not change.
6. Everything else (`validate_sessions` order of checks, `validate_session_confine_options`, `validate_session_remote_options`, `validate_session_confine`, `validate_session_command`, `validate_session_links`, `join_with_and`) is unchanged. The order of the checks inside `validate_sessions` is part of behaviour (the first failing check names the error) and must not change.

## 4. Behaviour preservation (pins)

The architect proposes these unpinned behaviours as named pins, written before the change and shown green on the current tree (the consultant attacks the list; expected values are literals worked by hand):

- `activity_cycle_ignores_a_watcher_without_an_activity_block`: `a` watches `b`, `b` watches `a`, only `a` has `activity`: no cycle, parse succeeds.
- `activity_cycle_ignores_a_watched_name_outside_the_team`: a session with activity watching a name that is not in the file and a ring that does not close: parse succeeds.
- `activity_cycle_names_members_in_file_order_when_the_search_enters_mid_ring`: a team file where the first session is not in the ring but watches a ring member (the search enters the ring from outside) and the ring members are listed in a different order than the edges: the message names them in file order.
- `session_errors_name_the_session`: one pin per message path that goes through `in_session` and has no test yet (to be listed by the consultant; candidates: heartbeat interval, role, reset step, activity working_after, activity idle_after), asserting the exact `session NAME: ...` prefix.

Mutation plan for the tester: each `?` and each early return in the moved functions; edges direction reversed; the `activity.is_some()` filter dropped; the `names.contains` filter dropped; the sort removed; `usize::MAX` fallback; each of the five `in_session` call sites losing the prefix; the order of the checks in `validate_sessions` swapped pairwise. Expected equivalent: none known.

## 5. Order of work, and acceptance

1. Add the pins, run `cargo test --test team` (and the other targets that touch the messages: `cargo test --test daemon_cli --test wire`) green before the change.
2. Make the change; no existing test edited.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, all clean.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/team/validate.rs tests/team/team_config.rs tests/team/reset_and_validation.rs`: no `warn:` in `src/team/validate.rs`, and no new `warn:` line in the test files that the pins introduced (compare with a scratch copy at the base commit; put pure tests in their own file only if a new warn appears).
5. `git status --short` shows only the assigned files.

## 6. Out of scope

Behaviour changes of any kind, `src/team/directory.rs`, the cs findings of the test files themselves (a later spec), a shared error-prefix helper for other modules.
