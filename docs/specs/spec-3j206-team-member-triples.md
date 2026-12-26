# Spec 3j206: one exact member list in the team attach status test

## 0. Status

LOCKED.

Scope: `tests/daemon/status_reporting.rs`, only
`team_attachment_status_lists_sorted_members_and_exited_state`. Main checkout, branch `develop`,
base `1fcca64`. Context: `a2amx-codescene-triage-2026-12-22`. Reference:
`target/scratch/3j206-trial/trial.diff` (its `status_reporting.rs` part).

## 1. Why

The test checks member names in one assertion, then ids and exited flags with `any`. It never pins
the id of `zeta` or that it is running, and an id could belong to another name. Ledger E86.
Rejected: splitting E81 into two tests (they would share one setup and the finding stays).

## 2. Change

The name-list `assert_eq!` becomes one `assert_eq!` over `(name, id, exited)`:
`("alpha", second, false)`, `("dead", exited, true)`, `("zeta", first, false)`. The two
`any(member.id == ..)` assertions and the `!any(other || ungrouped)` assertion are removed: the
exact three-element list implies them,
given that the daemon hands out distinct session ids. The `activity.is_some() || exited` assertion stays.
`other` and `ungrouped` are still created; their bindings are dropped (call the helpers without
`let`).

## 3. Out of scope

Every other test, `src/`, ledger, changelog. The file's Low Cohesion finding stays.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test daemon -- --list` is unchanged.
- CodeScene compare on the formatted file: this test's finding is gone and nothing is added. The
  two other Large Assertion Blocks findings in the file also stop being reported because the rule
  counts per file; they are not fixed and are not claimed.
- Mutants, isolated, one at a time, in `src/daemon/attach.rs` where the member list is built:
  the ids of `alpha` and `zeta` exchanged; `exited` always false; members unsorted; a session of another team
  included. Each fails this test, or is classified.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| the test makes five sessions, two of them outside team `demo` | `tests/daemon/status_reporting.rs:552-605` | read by architect |
| the trial passes daemon (84), fmt, clippy; lines 9 and 129 stop being reported untouched | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. The change is tagged `engineering` by the
consultant. Final run by the architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean.
CodeScene 146 to 143, no new finding; only one of the three is this change, the other two are the
per-file threshold (rows E38 and E85). All mutants caught (tester: the four of section 4, unsorted
done as a reversed sort; architect: the attaching session left out of the list).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | section 4 named `src/daemon/views.rs`; the member list is built in `src/daemon/attach.rs` | corrected before lock |
| draft review | consultant | the exclusion of outsiders follows from the exact list only if session ids are distinct | stated in section 2 before lock |
