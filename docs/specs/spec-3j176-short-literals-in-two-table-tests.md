# Spec 3j176: show only what differs in the explain and team visibility tests

## 0. Status

LOCKED.

Scope: `tests/table.rs` and `tests/messaging/paste_and_teams.rs` only. No production code, no other test file, no docs.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `1f76751`. Public seams unchanged
(`a2amx::table::format_explain`, `a2amx::messaging::visible`). Context `a2amx-literal-builders-3j176-2026-12-23`.

## 1. Why

`explain_ready_states` and the three explain tests above it spell all twelve fields of `ExplainInfo` for every case, and
`team_visibility_is_symmetric_and_defaults_to_public_for_ungrouped` spells ten `TeamScope` and 24 `Party` values field
by field. A reader has to compare blocks line by line to find the one value a case is about. From the next-fix queue of
`docs/cs-false-positive-candidates.md` (Large Method rows); clearing a CodeScene row is not a goal. Rejected: a
table-driven or macro form (loses the literal expected output), splitting the tests (the repetition is the problem, not
the number of cases), and `Default` or builders on the production types.

## 2. `tests/table.rs`

Add above `explain_exited_session_is_one_line` a `fn open_explain() -> ExplainInfo`: id `s1`, address
`agent-plan@host-a`, `Harness::Generic`, no exit code, `ready: None`, `starting: false`, no activity, cause,
needs-input or hold, `pending: 0`, `reset: ResetVerdict { allowed: true, code: None, reason: None }`. A one-line doc
comment says it is a running session with nothing reported and an open reset gate.

Each test-site `ExplainInfo` literal (not the one in `open_explain`) becomes `ExplainInfo { <only the fields that differ>, ..open_explain() }` (or
`open_explain()` itself). Each case keeps the same field values as today; in particular the exited case keeps
`reset.allowed: false`, and the `waiting` case keeps its own id, address and harness. Expected strings, their order and
the test names are unchanged. The later assignments to `info.hold` and `info.reset` in the hold test stay.

## 3. `tests/messaging/paste_and_teams.rs`

Add file-level helpers next to the test:

- `fn private_scope(name: &str) -> TeamScope`: private, empty `allow` and `agents`.
- `fn party<'a>(name: Option<&'a str>, team: Option<&'a TeamScope>) -> Party<'a>`.

The `Party` and `TeamScope` imports may move from inside the test to the top of the file.

In the visibility test, each `TeamScope` binding keeps its name and value, written as `private_scope(..)` or
`TeamScope { <what differs: private: false, allow or agents>, ..private_scope(..) }`. Each `Party` literal becomes `party(..)`. The case list keeps its
order, its expected booleans and both `assert_eq!` directions. `one_sided_a` stays a separate binding although it
equals `agent_a`: the name says which case it serves.

## 4. Out of scope

The other tests of both files except where they build an `ExplainInfo`; `base_message`, `base_session`; production
code; any other long test; CodeScene results.

## 5. Acceptance

1. `cargo test --test table`: 12 passed. `cargo test --test messaging`: 80 passed. Test name lists unchanged.
2. The tester reads old against new field by field: every `ExplainInfo`, `TeamScope` and `Party` value is unchanged.
3. In a scratch copy under `target/scratch/3j176/` with its own `CARGO_TARGET_DIR`, two isolated production mutants
   each fail on an assertion: changing how `format_explain` renders a starting session's `ready` line (caught by
   `explain_ready_states`), and making `visible` accept a one-sided `agents` listing (caught by the visibility test).
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| four explain tests build `ExplainInfo` literals: one, one, one and four | `tests/table.rs:200-444` | read |
| `TeamScope` has `name`, `private`, `allow`, `agents`; `Party` has `name`, `team` and is `Copy`; no `Default` is used | `src/messaging.rs:83-96` | read |
| baselines: 12 and 80 tests pass | `cargo test --test table`, `--test messaging` at `1f76751` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, advisor model not stated). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the claimed line range ran past the end of the file; "every literal" also covered the baseline itself; the imports had to move; a positional `true` in `scope(name, true)` said nothing | fixed before lock; `private_scope(name)` replaced `scope(name, private)` |
| developer run | developer (Gemini Helium) | the scratch copy for mutants lacked `extension/`, which `src/omp.rs` includes, so the first mutant did not compile | copied; rerun |
| tester pass | tester (deepseek-v4.1-flash) | its report first said criteria 1 to 4 were observed, though the full suite was excluded from its assignment | corrected by the tester; the architect ran the suite |
| architect review | architect (Sonnet 5.6) | both Large Method rows remain (78 and 88 lines) | recorded in the queue; clearing was not a goal |

Checks: developer 2 mutants and full suite; tester compared all 7 `ExplainInfo`, 10 `TeamScope` and 24 `Party` values old against new and ran 3 mutants; architect 3 mutants, all caught (one-sided team allow accepted; a shared private team not visible; unknown activity cause reworded). Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2368 passed, 0 failed, 3 ignored. CodeScene 211 to 211, none added. Change tag: `engineering`.
