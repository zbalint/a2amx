# Spec 3j177: one test per wire contract

## 0. Status

LOCKED.

Scope: `tests/wire/requests.rs` and `tests/bridge/main.rs` only. No production code, no other test file, no docs.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `bb42cc4`. Public seam unchanged (the serde
forms of `a2amx::wire`). Context `a2amx-wire-contracts-3j177-2026-12-23`.

## 1. Why

`explain_wire_round_trips_and_omits_absent_options` and `bridge_frames_serialize_to_the_documented_json` each check
three contracts that share no setup, so a failure stops at the first and the name does not say which broke. From the
next-fix queue of `docs/cs-false-positive-candidates.md`; clearing a CodeScene row is not a goal. Rejected: a shared
helper or table across the parts (each literal is the contract and stays where it is checked).

## 2. `tests/wire/requests.rs`

Replace `explain_wire_round_trips_and_omits_absent_options` with three tests, in this order, each body moved unchanged:

- `explain_request_uses_the_exact_json_and_round_trips`: the `Request::Explain` part.
- `explain_response_with_every_field_round_trips`: the `populated` part.
- `explain_response_omits_absent_options_and_round_trips`: the `absent` part.

## 3. `tests/bridge/main.rs`

Replace `bridge_frames_serialize_to_the_documented_json` with three tests, in this order, each body moved unchanged:

- `bridge_attach_request_round_trips_as_documented`: the `bridge_attach` request part.
- `bridge_up_frames_serialize_to_the_documented_json`: the `up` table and loop, and the check after it that a state
  without the optional fields still parses.
- `bridge_down_frames_serialize_to_the_documented_json`: the `down` table and loop.

The helpers `hello()` and `state()` are unchanged. The new tests are plain `#[test]` functions, like today.

## 4. Out of scope

Other tests, assertion or literal changes, older specs that name the two tests (history), CodeScene results.

## 5. Acceptance

1. `cargo test --test wire`: 57 passed (55 before). `cargo test --test bridge`: 34 passed (32 before). The test name
   lists differ only by the two names removed and the six added.
2. The tester confirms that every statement of the two old bodies is in exactly one new test, unchanged.
3. In a scratch copy under `target/scratch/3j177/` with its own `CARGO_TARGET_DIR`, isolated production mutants in
   `src/wire.rs` or its modules: one that stops omitting an absent `ExplainInfo` option is caught by
   `explain_response_omits_absent_options_and_round_trips`; one that renames a `BridgeDown` tag is caught by
   `bridge_down_frames_serialize_to_the_documented_json`.
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the three parts of each old test share no variable | `tests/wire/requests.rs:76-155`, `tests/bridge/main.rs:871-945` | read |
| no script or CI file names either test; only older specs do | `rg` for both names outside `target/` | probed |
| baselines: 55 and 32 tests pass | `cargo test --test wire`, `--test bridge` at `bb42cc4` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, advisor model not stated). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | one line anchor ended two lines early | fixed before lock |
| tester pass | tester (deepseek-v4.1-flash) | its own probe faults: a wrong restore path after one mutant, and a bare test name that ran 0 tests | restored by hand and compared; rerun with the module prefix; not in the diff |
| architect review | architect (Sonnet 5.6) | the spec did not foresee that the split adds a file-level Low Cohesion finding on `tests/bridge/main.rs` | kept; recorded in the queue for a body read, not contorted away |

Checks: developer 2 mutants and full suite; tester compared counts and names with a `bb42cc4` copy and ran 4 other mutants; architect 2 mutants, both caught (a field skipped on read by the every-field test, an up-frame tag renamed by the up-frames test). Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2372 passed, 0 failed, 3 ignored. CodeScene 211 to 210: two Large Method rows cleared, one Low Cohesion added. Change tag: `engineering`.
