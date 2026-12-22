# Spec 3j168: four repeated test steps get names

## 0. Status

LOCKED, 2026-12-22 (consultant pre-lock review: no findings). Location: main checkout, branch `develop`. Developer scope: `tests/common/mod.rs`,
`tests/delivery.rs`, `tests/hook.rs`, `tests/discord/gateway_session.rs`, `tests/quota/agy_status.rs`,
`tests/quota/daemon_limits.rs`. `AGENTS.md` carries the owner's uncommitted edit and stays untouched.

## 1. Why

Each of these repeats one step or one fixture verbatim; a reader has to compare the copies to learn
what differs between the tests. Other duplication findings in the same triage group are parallel
test cases that read better in full and are not in scope.

## 2. Target shape

Test names, test count and every assertion stay as they are.

1. `tests/common/mod.rs`: `pub fn composer_is_ready(screen: &Screen) -> bool`, the four-part condition
   (bracketed paste, visible cursor, `❯` at cell (2, 0), `─` at cell (3, 0)) that
   `tests/delivery.rs` and `tests/hook.rs` each write in `attach_ready`.
2. `tests/discord/gateway_session.rs`: `async fn resume_after_dispatch(dispatch: serde_json::Value) -> serde_json::Value`
   runs the two-connection fake gateway used by `gateway_resume_seq_tracks_filtered_message_dispatch`
   and `gateway_resume_seq_tracks_other_dispatch` (hello, identify, `READY` with `s` 1, `dispatch`,
   close; then capture the next handshake and close with 4004) and returns that handshake. Each test
   keeps its dispatch frame and its `op` 6 and `seq` assertions; the `op` 2 assertion stays inside the fake.
   The two `attach_ready` functions keep their own timeout messages.
3. `tests/quota/agy_status.rs`: `fn status_with_every_group(model_id: &str) -> serde_json::Value`, the
   status input that five tests build with the same `quota` object. Each test keeps its expected value.
4. `tests/quota/daemon_limits.rs`:
   `async fn accepted_hold_and_quota(sender: &mut Client, to: &str) -> (Option<String>, Option<String>)`
   sends subject `s`, message `m`, and returns `(recipient_hold, recipient_quota)`, panicking on any
   other response. The two tests that do this in a loop call it once per recipient.

## 3. Claims

| Claim | How |
| --- | --- |
| The two gateway tests differ only in the dispatch frame and the expected `seq` | read; developer confirms before extracting |
| The five `quota` objects are identical | read one, grep the rest; developer compares all five |

A false claim is a BLOCKED, not a parameter.

## 4. Verification (tester)

Scratch copy, bounded as `AGENTS.md` says; all mutants are isolated test code. Each makes a named
test fail or is classified.

- `composer_is_ready` returns `false`.
- `resume_after_dispatch` does not send `dispatch`.
- `status_with_every_group` ignores `model_id` and writes a fixed Claude id.
- `accepted_hold_and_quota` returns the two values swapped.

Also compare each removed block with the helper that replaces it, value for value.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`
  pass with `A2AMX_REQUIRE_NODE=1`; the number of tests is unchanged.
- `scripts/codescene-count.sh` scan and compare against the base show no new finding. The findings on
  the changed tests are expected to clear; one that remains is reported, not worked around.

## Amendment 1: item 4 is dropped

With `accepted_hold_and_quota` the scan reports a new String Heavy Function Arguments finding on
`tests/quota/daemon_limits.rs` and clears nothing there. `tests/quota/daemon_limits.rs` stays as it
was and leaves the scope; its mutant in section 4 goes with it.
## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED cycles: 0; amendments: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Architect review | architect (scan) | The fourth helper added a String Heavy finding and cleared nothing | Amendment 1: reverted |
| Architect review | architect | Loosening `composer_is_ready` survives `delivery` and `hook` | Debt ledger |
| Architect review | architect (scan) | Section 5 expected the findings on every changed test to clear; the five `agy_status.rs` duplications remain | Recorded, candidate row 34 |

Result: CodeScene 233 to 228, none added. All three helpers are `engineering`.
