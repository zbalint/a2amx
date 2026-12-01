# Spec 3im: one session lookup in `lookup`, and `kill` split into its two modes

## 0. Status

LOCKED after consultant review m_10332 (all findings applied; no second review: no rule changed). Context `a2amx-3im-session-lookup`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog classification batch F (consultant REPORT m_10166). A behaviour-preserving refactor of `src/lookup.rs` and `src/commands/sessions.rs`.

Scope (may edit): `src/lookup.rs`, `src/commands/sessions.rs`, `tests/lookup.rs` (new pins for `find`), and by Amendment 1 `tests/refs_and_list.rs`, `tests/confine_show.rs` (one new test each) and `docs/verification-debt.md`.
Does not touch: `src/cli.rs`, `src/commands.rs` (the `run_kill` argument list stays, section 1), `src/attach.rs`, `src/team.rs` (its own `resolve_reference` is a different function, over a team file), any existing assertion, CHANGELOG (no user-visible change), docs.

## 1. Why

Three places search the session list for a user's reference and each spells the search differently: `lookup::resolve_reference` (`src/lookup.rs:9`, by name only, returns the id or the reference unchanged), `run_list`'s `--as` viewer (`src/commands/sessions.rs:23-35`, by name, then by id) and `run_confine_show` (`:77-88`, by id or name in one `find`). `lookup::session_in_team` (`:21-28`) then resolves a reference to an id and searches the list a second time by that id. A reader has to check each copy to learn that they agree. They do agree in effect: a session name is validated to `[a-z0-9][a-z0-9-]{0,62}` and the names `s[0-9]+` are reserved for ids (`messaging::validate_name`, `src/messaging.rs:396-410`), so no name can equal another session's id and "name first, then id" and "either, in list order" select the same session.

`run_kill` (`:120-172`) is two commands in one function: with `--exited` it removes every exited session and reports per session; without it, it resolves one reference, asks for confirmation when the session is running, and kills it. clap makes the two exclusive (`src/cli.rs:140-153`: `exited` conflicts with `session`, `now` and `yes`; `session` is required unless `exited`), so the branches share only the client and the session list. `run_confine_show` renders one block per session inside its loop.

Target shape:
- `pub fn find<'a>(sessions: &'a [SessionSummary], reference: &str) -> Option<&'a SessionSummary>` in `src/lookup.rs`: the session whose name equals `reference`, else the one whose id equals it. One doc line states the precedence and why it cannot be ambiguous (reserved id names).
- `resolve_reference` becomes `find(sessions, reference).map_or_else(|| reference.to_owned(), |session| session.id.clone())`; `session_in_team` becomes `find(&sessions, reference).is_some_and(|session| session.team.is_some())` (no second search); `run_list`'s viewer lookup and `run_confine_show`'s selection call `find`.
- `run_kill` keeps its signature (`home, reference, exited, yes, now`; five arguments mirror the five CLI parameters and are accepted as is) and dispatches to two private functions: `kill_exited(client: &mut Client, sessions: &[SessionSummary]) -> anyhow::Result<()>` (the `--exited` body unchanged: output lines, stderr lines, the "no exited sessions" and the final error) and `kill_one(client, sessions, reference, yes, now)` (resolve, confirm when running, kill; five arguments, accepted for the same reason as `run_kill`'s: they pass the CLI parameters straight through). `kill_one` calls `find` once and derives both the id (`target.map_or_else(|| reference.clone(), |session| session.id.clone())`) and the running test (`target.is_some_and(|session| session.exit_code.is_none())`); today it resolves and then searches by id again (`:156-159`), the same double search removed from `session_in_team` (ids are unique, `launch.rs:170`, so the result is the same). The `kill requires a session or --exited` error stays where it is.
- `run_explain` (`:183-190`: resolve, a second connection, list again, find by id) is left as it is: collapsing it to one connection is a behaviour change, its own spec if wanted. `run_confine_show` renders each session through one private `fn confine_block(session: &SessionSummary) -> String` (the name line, the grants and the write list), the loop concatenating blocks.

Rejected: a `KillTarget` enum built at the dispatch (clap already guarantees the exclusive modes, so the enum would move an unreachable branch rather than remove one); changing `resolve_reference`'s public signature (a test and `kill` use it); a precedence change (the reserved-name rule makes it unobservable).

## 2. Pins and acceptance

Existing killers (read): `tests/lookup.rs::resolve_reference_maps_a_name_to_its_id_and_leaves_other_references` (name, id, unknown); `tests/refs_and_list.rs` `kill_exited_removes_only_exited_sessions_and_frees_names`, `kill_exited_reports_ids_and_handles_empty_selection`, `kill_exited_selector_validation`, `list_renders_and_filters_team_scope` (`--as` by name, unknown viewer) and `list_as_applies_mutual_agent_allow`; `tests/confine_show.rs` (by name `worker`, by id `s1`, no reference, `missing`); `tests/daemon_cli/kill_and_down.rs`. New pins first, shown passing on the current code (contract tests): in `tests/lookup.rs`, named tests for `find` (a name selects its session; an id selects its session; a reference equal to nothing returns `None`; an unnamed session is found by id; `find_prefers_a_name_over_an_id_when_both_match`: a session named `s2` beside a session whose id is `s2`, built by hand as `session_with_name` does, the first is returned), and one for `session_in_team` is not possible without a daemon (it takes a home): `attach` covers it (`src/attach.rs:99`); the developer names the test that does, or the tester classifies it.

Mutants (tester, scratch): `find` checks id before name (killed by the new pin below: observable at the `find` seam with a hand-built list although the daemon can never produce it); `find` returns the first session for any reference; `find` never falls back to the id; `resolve_reference` returns the reference instead of the id; `session_in_team` negated; `kill_exited` removes sessions with no exit code; `kill_exited` drops the final error on failure; `kill_one` skips the confirmation for a running session; `confine_block` drops the grants or the write line. Each must fail a named test or be classified.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `rg "fn find|fn resolve_reference" src/lookup.rs` shows both; `rg -U "\.(find|any)\(\|\w+\|\s*\{?\s*\w+\.(name|id)\b" src/commands/sessions.rs src/lookup.rs` matches only the body of `find` and the one `run_explain` search by id that is left (`sessions.into_iter().find(|summary| summary.id == session)`; other files, such as `src/commands/team.rs` and `dry_run.rs`, match this pattern and are out of scope; run it on the current tree before and after); whole-tree cs not above 810 and `cs check src/commands/sessions.rs` Complex Method findings reduced (the `run_kill` Excess Arguments stays, accepted); design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| Names cannot equal a session id | `src/messaging.rs:396-410` (`s[0-9]+` reserved) | read |
| clap makes `--exited` and a session exclusive and one of them required | `src/cli.rs:140-153` | read |
| `resolve_reference` has callers `run_kill`, `session_in_team`, `resolve_session` and `tests/lookup.rs` | `rg resolve_reference src tests` (the `src/team.rs` one is a different function) | probed |
| The three inline searches are `sessions.rs:23-35`, `:77-88` and `lookup.rs:23-28` | read | read |
| No test pins "id wins over name" or the reverse | `rg` over `tests/lookup.rs`, `tests/refs_and_list.rs`, `tests/confine_show.rs` | probed (consultant) |
| The inline searches also include `sessions.rs:156-159` (resolve, then by id) and `:183-190` (`run_explain`) | read (consultant) | read |
| The `kill requires a session or --exited` error is unreachable from the CLI | `src/cli.rs:140-153` | read (consultant) |

## 4. Out of scope

`src/team.rs`'s `resolve_reference`; any change to the CLI, the `kill` output or error texts, `attach::run`'s arguments, the daemon's own lookups (`daemon/registry.rs`).

## 5. Amendments

1. (Tester pass m_10343: E1, E11 survived, K2 no seam.) Architect dispositions. E1: `run_list --as <id>` (the viewer lookup falling back to the id) is a session-lookup path no test exercises; closed: a new test in `tests/refs_and_list.rs`, beside `list_as_applies_mutual_agent_allow`, runs `list --as s<N>` (the id of a session) and expects the same output as `--as <name>` of that session (literal expectations); shown PASSING on the current code, and failing for a viewer lookup by name only (scratch mutation, reported). E11: the `write: a, b` separator of `confine show` has only single-write fixtures; closed if one new test in `tests/confine_show.rs` can show a session with two writes cheaply (the developer looks at how the neighbouring tests create `write:` entries); if not cheap, a gap row in `docs/verification-debt.md` instead. K2 (the final `one or more exited sessions could not be removed` error of `kill_exited`): no failure-injection seam exists (the real daemon removes an exited session successfully and `kill_exited` is private): row in `docs/verification-debt.md`, class no seam, closing needs a daemon test hook that makes `kill` fail. Scope grows by the files named in section 0. Mutants for the tester's confirmation: viewer lookup by name only (E1), the write separator changed (E11).
