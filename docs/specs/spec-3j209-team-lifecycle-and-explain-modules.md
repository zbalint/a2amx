# Spec 3j209: team lifecycle and explain tests as modules by behaviour

## 0. Status

LOCKED.

Scope: `tests/team/lifecycle.rs` (replaced by `tests/team/lifecycle/{mod,up,down,failures_and_warnings,validation}.rs`),
`tests/explain.rs` (replaced by `tests/explain/{main,cli,control,confined}.rs`), and the file path
in one row of `docs/verification-debt.md`. Main checkout, branch `develop`, base `c44a668`.
Context: `a2amx-codescene-triage-2026-12-22`. Reference:
`target/scratch/3j209-trial/trial.diff` for the team files and
`target/scratch/3j209-trial/trial-with-wait-explain.diff` for the explain files (each diff also
contains the other target; take hunks by path, and rename as §2 and §3 say).

## 1. Why

Ledger E157: `tests/team/lifecycle.rs` (865 lines) holds four subjects: `team up`, `team down`,
what happens when sessions already exist, fail or were lost, and argument and file validation.
Ledger E186: `tests/explain.rs` (860 lines) holds state lines, hold reasons and confinement
reports. Its two wait functions repeat one `explain` polling loop, and the name
`wait_claude_explain_ready` is wrong: a non-Claude test calls it.

Rejected: a two-way up/down split (the up module stays mixed); splitting explain while keeping
both wait functions (two Code Duplication findings appear).

## 2. `tests/team/lifecycle/`

`mod.rs` holds what `up` and `down` share (`LIVE_TEAM`) and the module declarations; `up.rs`
(7 tests), `down.rs` (5), `failures_and_warnings.rs` (6: exited conflicts, failed launches and
the lost-message warnings, the trial's `conflicts.rs`), `validation.rs` (2). Test names stay under `lifecycle::`.

## 3. `tests/explain/`

`main.rs` holds the crate attributes, `mod common` by path, shared imports, `run_binary`,
`start_process_daemon` and the module declarations; `cli.rs` (8 tests, what the `explain`
command prints; the trial's `state.rs`) with its launch and poll helpers; `control.rs` (6 tests,
the `Explain` control request; the trial's `holds.rs`) with its targets; `confined.rs` (2) with
`run_binary_with_context` and `bwrap_available`.

`wait_claude_explain_ready` and `wait_claude_explain_hold` become
`async fn wait_explain(home: &Path, target: &str, matches: impl Fn(&ExplainInfo) -> bool)`, the
same loop; each of the five call sites passes its predicate (`ready == Some(true)`, or reset
reason `"hold human_draft"`).

## 4. Every other body unchanged

All other test and helper functions keep their names and bodies; only module paths, `use` lines
and cross-module visibility change. The exception is the five `wait_explain` call expressions.

## 5. Out of scope

`tests/common/`, `src/`, other tests, ledger, changelog, `docs/backlog.md` (history).

## 6. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `--list` for the `team` and `explain` targets has the same tests; only module prefixes change.
- A function-body comparison shows no other difference than the two wait functions and their five
  call sites.
- CodeScene compare: E157, E186 and the four Large Assertion Blocks findings of the lifecycle
  file are gone, nothing added. The assertion findings go only because the rule counts per file:
  those four tests are not changed and rows E80 to E83 are not claimed fixed.
- Mutants, isolated, in `wait_explain`: (a) the predicate result replaced by false: every test
  that calls it fails by timeout; (b) the predicate ignored (return on the first report): this
  may survive, because the following steps race the daemon or sleep past it. A survivor is
  classified as unobservable and recorded; no flaky failure counts as a kill.

## 7. Claims

| claim | where | verified |
| --- | --- | --- |
| the only live document that names either file by path is `docs/verification-debt.md:158`; `docs/backlog.md` I19 is history | grep outside specs, ledger and triage | read by architect |
| trial: team 183 and explain 17 passed, fmt and clippy clean, new files 10.00 | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. Both splits and the merged poll are
tagged `engineering` by the consultant. Final run by the architect: 2388 passed, 0 failed, 3
ignored; fmt and clippy clean. CodeScene 139 to 133, no new finding; four of the six are the
lifecycle file's per-file Large Assertion Blocks (rows E80 to E83), whose tests are unchanged.

Mutants: predicate always false, killed by all three calling tests (tester). Predicate ignored:
survived, unobservable. It failed one of five runs on timing, which is not counted as a kill; the
two removed wait functions had the same property. Architect: the reset gate reason `hold ..`
reworded in `src/session/reset.rs`, killed by three explain tests.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | `conflicts.rs` did not describe two failed launches and a warning test | renamed `failures_and_warnings.rs`, before lock |
| draft review | consultant | `state.rs` and `holds.rs` did not match what their tests do | renamed `cli.rs` and `control.rs`, before lock |
| draft review | consultant | section 6 assumed a test kills the ignored-predicate mutant | survivor expected and classified; always-false mutant added, before lock |
| draft review | consultant | section 4 did not exempt the changed call expressions | exempted, before lock |
| tester pass | tester | the first full test run hit the tool deadline | rerun to completion, not a product failure |
