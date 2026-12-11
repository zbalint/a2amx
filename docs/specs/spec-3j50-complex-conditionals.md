# Spec 3j50: the native-busy condition gets a name

## 0. Status

LOCKED. Context id `a2amx-complex-cond-3j50-2026-12-11`. Location: main checkout, branch `develop`, from the commit that holds
this spec (base `012a394`, tree `32594d00cc0f23c38a87489e7b09dae244eef87e`).

Scope (edit): `src/session.rs` (one method in a new `impl NativeSlot` block: see section 2) and `src/session/reset.rs`.
Does not touch: any test, any other `src/` file (`src/daemon/session_request.rs` included, see section 1), `docs/`,
`AGENTS.md`, `.codescene/`, `Cargo.toml`. Public seam: the OMP reset gate (`busy` rejection), exercised by `tests/broker/reset_diagnostics.rs` and
`tests/broker/reset_in_flight.rs`; no new seam. Behaviour-preserving: no message text, code or order changes.

## 1. Why

The baseline report at `012a394` (`target/scratch/base-3j50`, `cs` 1.0.58, rules none, 804 findings, src 45) lists two
Complex Conditional findings in `src/`: `src/session/reset.rs` line 54 (`!idle || in_flight || waiting.is_some()`) and
`src/daemon/session_request.rs` line 40 (`argv.is_empty() || cols == 0 || rows == 0`). Each is three terms joined by `||`.

What a senior would write: in `reset.rs` the three terms are the definition of "the native bridge is busy" and the message
printed on the next lines says `native busy`; the fact belongs to `NativeSlot`, which owns the three fields, as one method.
The method has one caller, which is fine for a domain predicate; `native_reason` in `native.rs` is a different predicate
(delivery ignores `idle` and `waiting`) and stays. Tag: engineering.

The `session_request.rs` finding is NOT changed. Spec 3ia (`spec-3ia-session-request-tidy.md:19`) inlined a named
`has_valid_geometry` into this function on purpose (one condition, one caller); naming the dimensions again, only to clear a
finding, would undo that and add a negation. The single line reads the way its message does (a command and nonzero
dimensions). It is recorded as candidate 17 in `docs/cs-false-positive-candidates.md` for the owner, not fixed. (Consultant
design read, adopted.)

Alternatives rejected: a free function `is_busy(native: &NativeSlot)` in `reset.rs` (the fields are `NativeSlot`'s, and the
sibling `native_timing` already takes the slot); a local `has_dimensions` in `session_request.rs` (see above). Not touched: `String Heavy Function Arguments` on `src/daemon.rs` (candidate 16 for the
owner, `failed(code, message)` and the token and id parsers take strings by nature).

## 2. `src/session.rs` and `src/session/reset.rs`

Add to a new `impl NativeSlot` block next to the struct (`session.rs:147`):

```rust
/// The agent is mid-turn, or a delivery is unacknowledged or acknowledged but not yet received.
fn is_busy(&self) -> bool {
    !self.idle || self.in_flight || self.waiting.is_some()
}
```

In `reset.rs:54` replace the condition with `} else if state.native.is_busy() {`. The branch body is unchanged
(it still reads the three fields for the message). The method is private to `session` and its children, as the fields are.

## 3. Order of effects

Unchanged and pure: neither change touches the filesystem, authorization, a launch or a delivery step; a rejected request
leaves the same state as before (the reset gate rejects before the reset sequence).

## 4. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| the two findings are `session_request.rs:40` and `reset.rs:54`, `Complex Conditional` | `target/scratch/base-3j50/findings.tsv` | read |
| `NativeSlot` fields `idle`, `in_flight`, `waiting` are private to `session` and its children; `reset.rs` is `session::reset` | `session.rs:147-159`, `reset.rs:8` | read |
| `native_reason` (`native.rs:131`) tests different fields (`refused`, `connected`, `draft`, `in_flight`) and is not this expression | `native.rs:131-143` | read |
| the busy expression occurs once in `src/` | `rg 'in_flight' src` (reset.rs:54 is the only combined use) | probed |
| the `native busy: idle=.. in_flight=.. waiting=..` text is pinned with `idle=false in_flight=false` (line 64), `idle=true in_flight=true` (83, 99-134) | `tests/broker/reset_diagnostics.rs` | read |
| the `waiting` term is pinned by code, not by text: with the bridge idle (`idle=true`, `pending=false`) and a `Deliver` left unacknowledged, a reset is rejected `busy` (`in_flight` is false until the ack, `native.rs:92`); no test asserts the text `waiting=true` (`rg 'waiting=true' tests` finds nothing) | `tests/broker/reset_in_flight.rs:78` `reset_rejects_an_in_flight_native_delivery_as_busy` (consultant read, not run) | read |

## 5. Out of scope

`native_reason` and its checks; `session_request.rs` (candidate 17); `String Heavy Function Arguments` findings (candidate 16 and the other module-ratio rows);
any test; the `RateWindow` struct follow-up; every other finding.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass (judge: the
   architect's fresh run). `--test broker` passes before and after.
2. `scripts/codescene-count.sh compare` of the baseline against the staged tree shows the `reset.rs` `Complex Conditional` row gone (the
   `session_request.rs` row stays) and no added key (judge: the architect).
3. `git diff --stat` names only `src/session.rs` and `src/session/reset.rs`.
4. Mutation pass (tester, scratch snapshot, isolated, the bounded-run rules of AGENTS.md, full `cargo test`): M1 `is_busy`
   drops `!self.idle`; M2 drops `self.in_flight`; M3 drops `self.waiting.is_some()`; M4 `is_busy` always false; M8
   `is_busy` always true. Expected killers: M1 and M4 `reset_diagnostics.rs` (idle=false, in_flight=false rejects busy);
   M2 the same file (idle=true in_flight=true rows); M3 `reset_in_flight.rs:78`; M8 any successful OMP reset test. A
   survivor on this reset gate goes to the owner for approval before it stays open.

## Review record

Models: architect Claude Sonnet 5.5 (the restarted session that reviewed and committed; the lock was written by the earlier
architect session, model not recorded there); consultant Claude (model not recorded in the events); developer
openai-codex/gpt-5.6-luna (OMP); tester openai-codex/gpt-5.6-luna (OMP). BLOCKED/amend cycles: 0. Consultant reviews
before lock: one.

| Found at | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | the draft expected mutant M3 (drop `waiting.is_some()`) might survive; `tests/broker/reset_in_flight.rs:78` pins it | claim withdrawn, M3 given that killer | engineering |
| Draft review | consultant | the draft also changed `src/daemon/session_request.rs:40`; spec 3ia inlined that helper on purpose | change dropped, row recorded as candidate 17 | engineering |
| Draft review | consultant | missing doc comment on the new method; one source line anchor off by one | comment and anchor fixed before lock | engineering |
| Implementation | developer | `cargo fmt --check` failed on a stray blank line after the new `impl` block | blank line removed, checks rerun | process |
| Implementation | developer | first event said the full `cargo test` was not run; a later event corrected it (it was run once) | correction logged; the architect reran the full suite | process |
| Tester pass | tester | a bookkeeping `tail` check of its baseline output failed because the wrapper echo sat outside `tee`; not a test failure | disclosed in an amendment, plan amended, evidence unchanged | process |

Change tag: the extraction is `engineering` (a named predicate on the type that owns the three fields, matching the
`native busy` diagnostic; the consultant confirmed the similar check in `native.rs` tests something different).

Mutants: the tester killed M1, M2, M3, M4, M8 and its own O1 (native busy branch moved before the draft branch) with the
full suite; no survivor, no ledger row. Each ran under memguard with `ulimit -u` and `-v` bounds and an exact `a2amx`
process ceiling of baseline plus 40 (it never tripped). The tester noted an unregistered `bwrap` pid it did not own; it
was already gone when the architect looked.

Fresh checks by the architect on the staged tree: `cargo fmt --check`, `git diff --check`, `cargo clippy --all-targets --
-D warnings`, full `cargo test` (2,055 passed, 0 failed, exit 0). CodeScene checkpoint (`scan --index` against the
baseline, `cs` 1.0.58, rules none): base tree 32594d00cc0f23c38a87489e7b09dae244eef87e (commit 012a394) 804 findings
(src 45, tests 739, other 20); candidate tree 03940262365624744691b4bcb13064614e068b8b 803 (src 44, tests 739, other 20).
The only change is `src/session/reset.rs` Complex Conditional 1 -> 0; no added key.
