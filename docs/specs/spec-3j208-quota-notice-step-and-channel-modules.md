# Spec 3j208: one shared quota-notice step, and the Claude channel tests by behaviour

## 0. Status

LOCKED.

Scope: `tests/quota/daemon_limits.rs`; `tests/claude_channel.rs` (removed) and the new
`tests/claude_channel/{main,startup,delivery,receipt}.rs`. Main checkout, branch `develop`, base
`a945b59`. Context: `a2amx-codescene-triage-2026-12-22`. Reference:
`target/scratch/3j208-trial/trial.diff`.

## 1. Why

Ledger E183/E184: the two "recipient is out of quota" tests repeat the same step (a holding
sender sends to the exhausted and the healthy agent, and the notice must change no hold), so the
invariant they share is written twice and only the expected notice differs.
Ledger E154: `tests/claude_channel.rs` (736 lines) mixes three behaviours, startup wiring,
delivery over the channel, and receipt observation, with the receipt helpers on the shared case.

Rejected: a five-argument assertion helper that takes the expected notice (adds Excess Number of
Function Arguments and hides the literal).

## 2. `tests/quota/daemon_limits.rs`

`async fn notice_without_hold_change(admin, root, exhausted: (&str, &str), healthy: (&str, &str))
-> Option<String>`, each pair being (session id, address). It creates the holding sender
`agent-sender`, sends to both, asserts that the healthy send carries no notice and that both the
acceptance holds and the two sessions' `hold_reason` are equal, and returns the exhausted
recipient's notice. It destructures each pair into
named `(id, address)` locals. Each test waits for quota exactly as today (both sessions in the
Claude test, only the exhausted one in the OMP test, whose healthy screen never reports quota).
Each of the two tests keeps its own `assert_eq!` on the notice literal. The
OMP test's sender name changes from `agent-omp-sender` to `agent-sender`; nothing asserts it.

## 3. `tests/claude_channel/`

`main.rs` holds the crate attributes, `#[path = "../common/mod.rs"] mod common;`, imports, `ENVELOPE_TEXT`, `Case`, `McpProcess` and the
module declarations, as `tests/quota/main.rs` does. `startup.rs` (5 tests), `delivery.rs` (4) and
`receipt.rs` (6, with the two `Case` methods only they use, `list_messages` and `report`) hold the
tests. Every test function and every helper keeps its name and body; only the module path, the
`use` lines and the visibility needed across modules change.

## 4. Out of scope

`tests/common/`, `src/`, every other test, ledger, changelog, `docs/codescene-triage.md`.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test quota -- --list` is unchanged. `cargo test --test claude_channel -- --list`
  has the same 16 tests, 15 of them now under `startup::`, `delivery::` or `receipt::`.
- Every function of the old channel file is in the new files with an identical body (a script
  compares them, ignoring `pub` markers).
- CodeScene compare: the two Code Duplication findings and the Low Cohesion finding are gone and
  nothing is added; each new file has no finding.
- Mutants, isolated, one at a time. Each must be caught by **both** refactored tests
  (`send_message_reports_an_exhausted_recipient_and_delivery_is_unchanged` and
  `send_message_reports_omp_limit_without_changing_delivery`), not merely by any quota test:
  the recipient notice dropped and a notice given when there is none (`src/daemon/admission.rs`),
  and the session summary's `hold_reason` (not `Accepted.recipient_hold`) differing only for an
  exhausted recipient (`src/daemon/views.rs`).

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| the two test pairs passed to the helper carry two distinct session ids | review of the diff | to check at acceptance |
| the two quota tests differ in setup, addresses and the expected literal only, apart from the sender name | `tests/quota/daemon_limits.rs:184-260` | read by architect |
| no file, config or workflow names the channel test file by path except documents | `grep -rn claude_channel` outside `target` | read by architect |
| trial: quota 60 passed, claude_channel 16 passed, fmt and clippy clean, the three findings cleared, new files 10.00 | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. Both changes are tagged `engineering`
by the consultant, although rows 34 and 36 of the ledger had judged these findings false
positives. Final run by the architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean.
CodeScene 142 to 139, no new finding. All mutants caught by both refactored tests (tester: the
three of section 5; architect: an acceptance hold set only for an exhausted recipient).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | section 5 let any quota test count as a kill, so lost coverage could be masked | a kill required in both refactored tests, before lock |
| draft review | consultant | section 5 did not say which `hold_reason` the third mutant changes | session summary named, before lock |
| draft review | consultant | the OMP test must not wait for quota on its healthy session | stated in section 2, before lock |
