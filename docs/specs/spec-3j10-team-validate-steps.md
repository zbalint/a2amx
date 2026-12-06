# Spec 3j10: team-file validation names its repeated steps (session errors, activity cycle search)

## 0. Status

ACCEPTED (implementation committed with this record). Locked after consultant review (section 7); amendment 1 and the section 8 scope changes below. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j10-2026-12-06`. Developer plan file: `target/scratch/3j10/plan.md`.
Developer: junior (behaviour-preserving moves in one 252-line module; the design is fixed below).

**Scope (may be edited):** `src/team/validate.rs`; named pins appended to `tests/team/team_config.rs` (the existing `activity notices would loop` test is there), `tests/team/reset_and_validation.rs` and `tests/team/dry_run.rs`. No existing test is edited. (Scope change 1, section 8: the pure `parse_characterizes_*` tests and `assert_validation_error` move to the new `tests/team/validation_errors.rs`, with `mod validation_errors;` in `tests/team/main.rs`.)
**Does not touch:** `src/team.rs`, `src/team/directory.rs` (its own spec: it decides which directories a session may not run in, a safety path), `src/commands/`, `docs/` (no responsibility moves), `CHANGELOG.md` (no user-visible change), `Cargo.toml`, `.semgrep/`, `scripts/`, every other test.
Public test seam: `team::parse(text, cwd, flag)` as `tests/team/*` already uses it; no private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/team/validate.rs` has four: Complex Method (cc 9) and Bumpy Road (3 bumps) in `activity_cycle` (`:34`), and Code Duplication at `validate_session_reset` (`:190`) and `validate_session_heartbeat` (`:224`).

- `activity_cycle` does three jobs in one function with a nested `fn visit` inside it: build the "watched by" edges of the sessions that have an activity block, search them depth first for a cycle, and order the cycle's members by their place in the team file.
- Five validators repeat `.map_err(|error| anyhow::anyhow!("session {}: {error}", session.name))` six times (activity twice, reset, heartbeat, role, `validate_session_confine`); two of them also share an "if a value is present and its precondition fails" shape.

A senior developer would name the error prefix once and give the cycle search its three steps. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| Five validators (activity twice, reset, heartbeat, role, `validate_session_confine`) repeat the `"session {}: {error}"` map_err six times, on `Result<_, impl Display>` values (`parse_interval`, `validate_reset_steps`, `validate_role`, `validate_prompt_options`); `validate_session_name` and `validate_session_links` use different message formats and stay as they are. | `src/team/validate.rs:25,29,166,199,233,241` | read, and probed by grep |
| `activity_cycle` has two callers' worth of behaviour: the edges point from a watched name to its watchers, only sessions with `activity.is_some()` add edges, and only watched names that exist in the team count. | `:34-52` | read |
| The cycle returned is ordered by position in the team file, so the message names members in file order whichever node the search entered first. | `:81-87`, `tests/team/team_config.rs:112,139` | read |
| `validate_sessions` and `validate_session_confine` have callers outside the module; every other function here is private. | `src/team.rs:16-17,307,746`, `src/commands/team.rs`, `src/commands/team/dry_run.rs` | read |
| `assert_validation_error` (`tests/team/reset_and_validation.rs:162`) compares with `contains`, so a pin names the full `session NAME: ...` text. Probed: heartbeat interval, role, reset step, empty reset and the check precedence already have prefixed assertions (`parse_characterizes_invalid_heartbeat`, `_invalid_role`, `_invalid_reset_step`, `_empty_reset`, `_check_precedence`; `tests/team/lifecycle.rs:717` through the CLI). Not pinned: the prefix of `activity idle_after` (`team_config.rs:77` checks only the suffix), `activity working_after` (no test produces it), the `validate_session_confine` prefix (`dry_run.rs:271` matches only a suffix), and `validate_session_confine_options` (no team test combines a confined claude command with `--append-system-prompt-file`; `tests/confine/notices_and_preflight.rs:257,271` call the unprefixed `harness::validate_prompt_options`). | `tests/team/*` | probed (consultant) |
| `resolve_team_sessions` runs before `validate_sessions` (`src/team.rs:306-307`), so a precedence case whose second error is an unknown link name pins resolution order, not validator order. | `src/team.rs:306,692` | read (consultant) |

## 3. Target shape

All in `src/team/validate.rs`; names are the contract, bodies may differ in detail.

1. `fn in_session<T, E: std::fmt::Display>(session: &TeamSession, result: Result<T, E>) -> anyhow::Result<T>`: maps the error to `session {name}: {error}`. The six `map_err` repeats (including `validate_session_confine`) become `in_session(session, parse_interval(value, "heartbeat"))?` (and likewise for reset steps, role, `activity working_after`, `activity idle_after`). `validate_session_name` and `validate_session_links` keep their own formats. It must format the text (`anyhow!("session {}: {error}", name)`), never `.context(..)`: with `context`, `to_string()` would print only `session NAME` and the pins compare `to_string()`. This helper has six callers; it is not a single-use wrapper.
2. `fn watcher_edges(sessions: &[TeamSession]) -> HashMap<&str, Vec<&str>>` (free, pure): the edge map as today (watched name to the names of its watchers that have an activity block, watched names outside the team ignored). Each `Vec` keeps push order, the file order of the watchers; it decides which cycle the search reaches first.
3. `fn find_cycle<'a>(sessions: &'a [TeamSession], edges: &HashMap<&'a str, Vec<&'a str>>) -> Option<Vec<&'a str>>` holds the depth first search, starting from the sessions in file order (never from the map's keys: with two cycles the message would depend on hash order) and stopping at the first cycle found (the `break` stays); the nested `visit` becomes a private free function `visit_node` next to it, same state values: unvisited, on stack, done), iterating the sessions in file order as today.
4. `activity_cycle` keeps its name and signature and only composes the two and sorts the cycle by file position (`cycle.sort_by_key(position in sessions)`, the `usize::MAX` fallback kept).
5. Flatten `validate_session_reset` and `validate_session_heartbeat`: early return on `None` (`let Some(x) = &session.f else { return Ok(()) };`), then the precondition through `ensure` (item 7), then `in_session(...)` as the tail expression. The message text does not change.
7. (Amendment 1, after the developer's BLOCKED m_11507: with item 5 as first written the two functions stay near-identical and CodeScene still reports duplication at both.) `fn ensure(session: &TeamSession, condition: bool, rule: &str) -> anyhow::Result<()>` bails `session {name}: {rule}` when `condition` is false. Callers (every guard whose message is `session {name}: <fixed text>`): the two preconditions in `validate_activity` (`activity needs a non-empty watch`, `activity needs at least one duration`), `validate_session_command` (the empty-command message; the whitespace message carries two arguments and stays a `bail!`), `validate_session_reset`, `validate_session_heartbeat`, `validate_session_remote_options`. Six callers, so it is not a single-use wrapper. A scratch probe by the architect (reset and heartbeat only) gives `src/team/validate.rs` score 10.00 and no `warn:`. Message texts and the order of checks do not change; the `unwrap_or` shapes of item 1 stay.
6. Everything else, except the `map_err` of `validate_session_confine` (item 1), (`validate_sessions` order of checks, `validate_session_confine_options`, `validate_session_remote_options`, `validate_session_command`, `validate_session_links`, `join_with_and`) is unchanged. The order of the checks inside `validate_sessions` is part of behaviour (the first failing check names the error) and must not change.

## 4. Behaviour preservation (pins)

The consultant probed the existing assertions (section 2). These pins are added before the change and shown green on the current tree; expected values are literals worked by hand. The activity pins go in `tests/team/team_config.rs` next to the existing cycle test, the prefix pins in `tests/team/reset_and_validation.rs` through `assert_validation_error`:

- `activity_cycle_ignores_a_watcher_without_an_activity_block`: `a` watches `b`, `b` watches `a`, only `a` has `activity`: parse succeeds (kills dropping the `activity.is_some()` filter; the existing third case has `b` without a watch and does not).
- `activity_cycle_ignores_a_watched_name_outside_the_team`: a session with activity watching `/other` (a bare unknown name is rejected earlier by `team.rs:692`) and a ring that does not close: parse succeeds. A plain pin; dropping the `names.contains` filter is equivalent (below).
- `activity_cycle_entered_from_outside_the_ring_names_only_the_ring`: file order `x` (command `sh`, no watch), `a` (watch `b`, activity), `b` (watch `c`, activity), `c` (watch `a` and `x`, activity). Edges `b->a`, `c->b`, `a->c`, `x->c`; the search from `x` reaches the ring through `c`. Expected message `activity notices would loop between demo-a, demo-b and demo-c`. Kills losing the `stack[start..]` slice (the message would include `demo-x`) and dropping the sort (`demo-c, demo-b and demo-a`).
- `activity_cycle_reports_the_ring_reached_first_in_file_order`: two separate mutual pairs, `a`/`b` then `c`/`d`; expected `demo-a and demo-b`.
- `parse_characterizes_invalid_activity_working_after` and `parse_characterizes_invalid_activity_idle_after` in `reset_and_validation.rs`: input like `[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nactivity = { working_after = '0s' }` (and `idle_after`), expecting the full text `session demo-worker: invalid activity working_after "0s": ...` (probe the exact tail once and copy it as a literal).
- `parse_rejects_confinement_with_append_system_prompt_file_naming_the_session`: a team file with a confined claude session whose command contains `--append-system-prompt-file`, expecting `session demo-worker: confinement cannot be combined with --append-system-prompt-file` (closes the unpinned `validate_session_confine_options` path).
- The `validate_session_confine` prefix: the existing dry-run test (`dry_run.rs:271`) matches only a suffix. Add a named test in `tests/team/dry_run.rs` asserting the `session NAME: ` prefix with the exact name the fixture resolves to (probe it); do not edit the existing test.

Mutation plan for the tester: each `?` and each early return in the moved functions; edges direction reversed; the `activity.is_some()` filter dropped; the sort removed; the `stack[start..]` slice dropped; the `break` removed; each of the six `in_session` call sites losing the prefix; `in_session` using `.context(..)`; the search iterating the edge map's keys. Equivalent in advance (do not record as gaps): dropping the `names.contains` filter (a name outside the team never watches anything, so it is never reached), the `usize::MAX` fallback of the sort (every cycle member is a team session), and removing either "done" marker of the search (`state.insert(node, 2)` or the `Some(2)` arm; performance only). Not in this spec's reach: swapping the order of checks in `validate_sessions` pairwise. Pinned pairs: duplicate before command, command before attach, attach before reset, heartbeat before activity, activity before role, empty watch before heartbeat interval. Unpinned: reset before links, links before heartbeat, activity before confine options, confine options before remote, remote before role; `validate_sessions` is unchanged here, and the architect records those as one gap row in `docs/verification-debt.md` (the owner approves it staying open, since it concerns validation order on a launch path).

## 5. Order of work, and acceptance

1. Add the pins, run `cargo test --test team` (and the other targets that touch the messages: `cargo test --test daemon_cli --test wire`) green before the change.
2. Make the change; no existing test edited.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, all clean.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/team/validate.rs tests/team/team_config.rs tests/team/reset_and_validation.rs`: no `warn:` in `src/team/validate.rs`, and no new `warn:` line in the test files that the pins introduced (compare with a scratch copy at the base commit; put pure tests in their own file only if a new warn appears).
5. `git status --short` shows only the assigned files.

## 6. Out of scope

Behaviour changes of any kind, `src/team/directory.rs`, the cs findings of the test files themselves (a later spec), a shared error-prefix helper for other modules.

## 7. Review record (pre-lock)

Consultant findings, all accepted: (F1) the draft's claims row said the prefixes were pinned; probed, three are and two are not, and the append-system-prompt-file path has no team test; (F2) the "enter the ring from outside" pin as drafted could not reach the ring (edges point from watched to watcher); the file order in section 4 is the worked one; (F3) three mutants are equivalent; (F4) six map_err repeats, not five, including `validate_session_confine`; (F5) `in_session` must format, not `.context`, and the search must start from file order and keep its `break`; (F6) the precedence tests pin resolution order for some pairs, so the pairwise-swap mutant is a known gap row, not a mutant; (F7) the append-system-prompt-file validator is now pinned here; (F8) pin 1 confirmed needed. Amendment 1 (developer BLOCKED, architect probe): item 7, `ensure`.

## 8. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 (amendment 1, `ensure`).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft | architect | Claimed existing tests pin the `session NAME:` prefixes (three of five are not); the "enter the ring from outside" pin could not reach the ring | consultant F1, F2: corrected before the lock (`#review-miss`: probe assertions, not test names) | engineering |
| Draft review | consultant | Equivalent mutants unnamed, six `map_err` repeats not five, `in_session` must format not `.context`, resolution order pinned by precedence cases | all absorbed (section 7) | engineering |
| Implementation | developer | BLOCKED: the locked let-else + bail! + `in_session` shape left a CodeScene Code Duplication warn on the reset and heartbeat validators | amendment 1: `ensure(session, condition, rule)` with six callers; probed in a scratch copy (10.00) before the amendment | cs-driven, but the result reads clearer (one error format named once) |
| Architect review | architect | The three new parse pins gave `tests/team/reset_and_validation.rs` a new Low Cohesion warn (8.81 to 7.78) | fix request 1: pure parse tests moved to `tests/team/validation_errors.rs` (10.00); spec scope amended (section 0) | cs-driven (two responsibilities in one test file: the async daemon tests and the pure parse tests) |
| Tester pass | tester | Gap: reversing the push order in `watcher_edges` survived (no fixture with two watchers of one watched name) | pin `activity_cycle_follows_watchers_in_file_order_from_a_shared_watched_name` (fix request 2) | engineering |
| Tester pass | tester | Gap: four check-order swaps survived (reset/links, links/heartbeat, activity/confine options, remote/role) | four pins `parse_checks_*_before_*` (fix request 2); the architect had planned a debt row and closed them instead | engineering |
| Tester pass | tester | Name/duplicate and confine-options/remote swaps are equivalent (a session cannot fail both); the spec had listed confine-options/remote as unpinned | recorded as equivalent, no pin | engineering |
| Tester pass | tester | The spec did not say the scope included moving existing tests | section 0 amended | engineering |

Surviving mutants, all named: equivalent: dropping the `names.contains` filter, either DFS done marker, the `usize::MAX` sort fallback, the name/duplicate and confine-options/remote swaps, and the `join_with_and` empty and single arms (unreachable through `team::parse`). The map-key start-order mutant is killed with probability 1 - 2^-32 per run by the 32-parse loop (the developer saw 10 of 10 killed): a randomized seam, no debt row. No verification-debt row is added.

Result: `cargo test --test team` 144 passed; the developer's whole `cargo test` 1870 passed before the final pins and the architect's fresh whole run is recorded in the commit. `src/team/validate.rs` cs 10.00 with no warn; `tests/team/validation_errors.rs` 10.00; `tests/team/team_config.rs` and `tests/team/dry_run.rs` keep only their base warns (same count, shifted line numbers).
