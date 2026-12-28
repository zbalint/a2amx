# Spec 3j221: three small follow-ups

## 0. Status

LOCKED. Location: main checkout, branch `develop`, context `a2amx-codescene-triage-2026-12-22`.
Scope: `src/commands/team.rs` (`resolve_auto_grants` only), `src/delivery/tests.rs` (`finish` only),
`tests/config/daemon_file.rs`, `tests/config/client_file.rs` (new tests only). Does not touch other
code, `docs/`, `CHANGELOG.md` or `AGENTS.md` (owner's uncommitted edit). The architect removes the
ledger row at acceptance. No user-visible behaviour changes.

## 1. Why

- `resolve_auto_grants` repeats the body of `session_cwd`, which spec 3j194 gave the same
  `TeamContext`, so two places decide a session's working directory.
- `finish` in the delivery tests discards the join result, so a delivery loop that panicked after
  the awaited state was recorded passes the test.
- A `docs/verification-debt.md` row: no test passes an override of 0 to `load_daemon`
  (`owner_away_secs`) or `load_client` (`viewer_after_secs`).

## 2. `src/commands/team.rs`

In `resolve_auto_grants`, replace the `resolved_dir` expression (the `session.cwd ... map_or_else`
chain) with `let resolved_dir = session_cwd(team, session);`. Nothing else.

## 3. `src/delivery/tests.rs`

```rust
async fn finish(task: tokio::task::JoinHandle<()>, store: Store) -> anyhow::Result<()> {
    task.abort();
    let joined = task.await;
    let closed = store.close().await;
    if let Err(error) = joined {
        anyhow::ensure!(
            error.is_cancelled(),
            "delivery loop failed: {error} (store close: {closed:?})"
        );
    }
    closed
}
```

The store is closed in every case: `close` joins the store's thread, and dropping the store would only
detach it.

## 4. Config override tests

Two new named tests; existing tests are not edited.

- `tests/config/daemon_file.rs`, `an_owner_away_override_of_zero_beats_the_file`: file
  `owner_away="2m"`, override `owner_away_secs: Some(0)`; `limits.away_secs` is 0 and the
  `owner_away` source is `Source::Override`.
- `tests/config/client_file.rs`, `a_viewer_after_override_of_zero_turns_the_viewer_off`: file
  `viewer_after = "10m"`, override `viewer_after_secs: Some(0)`; `viewer_after` is `None` and
  `sources[1]` is `("viewer_after", Source::Override)`.

## 5. Claims

| claim | file:line or test | verified |
| --- | --- | --- |
| `session_cwd(team, &TeamSession)` joins `session.cwd` onto `team.dir`, or returns `team.dir` | `src/commands/team.rs:314-319` | read |
| `resolve_auto_grants` computes the same expression | `src/commands/team.rs:38-41` | read |
| `finish` is defined once in the delivery tests and only aborts, joins and closes | `src/delivery/tests.rs:158-162` | read |
| the daemon override 0 is accepted by `WholeSecondsOrZero` | `src/config.rs` `DurationRule::bounds`; `src/config/daemon_file.rs:413-426` | read |
| the client override 0 resolves to `None` | `src/config/client_file.rs` `load_client` | read |

## 6. Out of scope

`show_daemon`, `resolve_limits`, any other ledger row, any new helper.

## 7. Acceptance

No red phase: the two tests pin current behaviour.

1. `cargo test --lib delivery::`, `cargo test --test config`, `cargo test --test auto_confine`.
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path. Run each
   config mutant with the new test's name as the filter.
   - M1 (isolated): in `src/config/daemon_file.rs`, the rule at the override (the second
     `WholeSecondsOrZero`, not the file's) becomes `WholeSeconds`: the new daemon test fails.
   - M2 (isolated): in `load_client`, the override mapping becomes
     `.map(|value| Some(Duration::from_secs(value)))`: the new client test fails.
   - M3 (not isolated): `resolve_auto_grants` uses `team.dir.to_owned()` for `resolved_dir`. Run
     `cargo test --test auto_confine` and `cargo test --test team`; name the test that fails. Report
     skipped tests separately from survival. If none fails, say so and do not add a test; the
     architect classifies and records it.
   - P1 (isolated probe, scratch copy of `src/delivery/tests.rs`): a temporary test spawns a task
     that panics, yields in a bounded loop until `task.is_finished()`, and passes it to `finish` with a
     healthy store. The new `finish` returns `Err` starting `delivery loop failed:`; the old one
     returns `Ok`.

## Amendment 1: pin that automatic grants are detected in the session's own directory

M3 survived: every auto-confine and team test passes when `resolve_auto_grants` scans `team.dir`
instead of the session's directory. The detected grants decide what confinement exposes, so the gap
is closed here instead of recorded. Scope adds `tests/auto_confine/dry_run_reports.rs`, one new
test, no edit to existing tests or helpers.

`auto_grants_are_detected_in_the_sessions_own_directory`: `global_auto_dirs()`; create
`dirs.project.path()/sub` and write `sub/Cargo.toml` (the project root gets no marker); overwrite
`dirs.state.path().join("config/team.toml")` with the text of `global_auto_file` plus
`cwd = <the absolute path of sub, TOML-quoted with {:?}>` on the session, as
`consent_prompts.rs` `write_team` does. `dirs.run(&["team", "up", "--dry-run"])` succeeds and its
stdout contains `  cargo: Cargo.toml found\n`.

Acceptance: the test passes on the current code; `cargo test --test auto_confine`, the full suite,
clippy and fmt. M3 (not isolated) now fails this test, and so does M3b (not isolated): `session_cwd` returning
`team.dir.to_owned()`.

## Amendment 2: pin that a relative `cwd` in a `--file` team is scanned against the file's directory

The tester's mutant survived: `resolved_dir` joining a relative `session.cwd` onto the invoking
directory instead of `team.dir` passes every test. Amendment 1 pins an absolute `cwd` only. One more
new test in `tests/auto_confine/dry_run_reports.rs`, no edit to existing tests or helpers:

`auto_grants_resolve_a_relative_cwd_against_the_team_files_directory`: `global_auto_dirs()`; create
`dirs.project.path()/conf/sub`, write `conf/sub/Cargo.toml` (no marker elsewhere, and no
`project/sub`); write `conf/team.toml` with the text
`team = "t"\n[confine]\nenabled = true\nauto = true\n[[session]]\nname = "worker"\ncommand = ["cat"]\ncwd = "sub"\n`.
`dirs.run(&["team", "up", "--dry-run", "--file", <path of conf/team.toml>])` (invoked from the
project root) succeeds and its stdout contains `  cargo: Cargo.toml found\n`.

Acceptance: the test passes on the current code; `cargo test --test auto_confine`, the full suite,
clippy and fmt. Mutant M4 (not isolated): `resolved_dir` becomes
`session.cwd.as_deref().map_or_else(|| team.dir.to_owned(), |path| std::env::current_dir().unwrap_or_default().join(path))`
(scratch copy only); this test fails.

The four surviving mutants of the `finish` test helper (store not closed on a path, panic reported as
success) get no test: pinning them means testing a test helper. The architect records them in
`docs/verification-debt.md`.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), single model slot, no advisor; tester
opencode-go/deepseek-v4.1-flash (OMP), advisor model not exposed. BLOCKED cycles: 0 (two
amendments, neither from a BLOCKED). All changes engineering. CodeScene 98 to 98.
Developer's last snapshot: 2398 passed, 0 failed, 3 ignored. Mutants M1-M4 and M3b killed;
tester's own D1, C1 and absent-cwd killed. Architect mutants (bounded, scratch snapshot): the relative path left unjoined, and joined onto
the invoking directory, both killed by the relative-path test.
The tester did not run again after Amendment 2; its test is the one the tester's surviving mutant
asked for, and the developer and the architect each ran that mutant against it.
Survivors: the tester's F1-F4 in the `finish` test helper, class gap, in
`docs/verification-debt.md`. The ledger row for the override zero values is removed.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the drafted `finish` returned on a panic before closing the store; the probe did not guard against the abort winning; two mutant wordings were inexact | fixed before lock |
| implementation | developer | M3 survived: no test showed grants are detected in the session's directory | Amendment 1, one test |
| tester pass | tester | a relative `cwd` joined onto the invoking directory instead of the team file's survived | Amendment 2, one test |
| tester pass | tester | four mutants of the `finish` test helper survive; the spec's probe alone does not pin the store close | ledger row |
