# Spec 3j179: the bridge wire contracts in their own module

## 0. Status

LOCKED.

Scope: `tests/bridge/main.rs` and the new `tests/bridge/wire_contracts.rs`. No production code, no other file.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `098181b`. No public seam changes. Context
`a2amx-bridge-wire-module-3j179-2026-12-24`.

## 1. Why

`tests/bridge/main.rs` mixes two things: tests of the live bridge (daemon, link, child process) and three pure tests of
the JSON form of the bridge frames, which start nothing. The second group gets a module that says what it is. Rejected:
moving `hello()` and `state()` with it (the live tests use both), and moving the tests to `tests/wire/` (they would
need copies of the two helpers).

## 2. `tests/bridge/wire_contracts.rs` (new)

It holds, moved unchanged and in today's order: `bridge_attach_request_round_trips_as_documented`,
`bridge_up_frames_serialize_to_the_documented_json`, `bridge_down_frames_serialize_to_the_documented_json`, each with
its `#[test]`. It imports what they use: `use super::{hello, state};` and `use a2amx::wire::{BridgeDown, BridgeUp};`.
The full path `a2amx::wire::Request` in the first test stays as written. It starts with one `//!` line: the JSON form
of the frames between the daemon and the OMP bridge.

## 3. `tests/bridge/main.rs`

Remove the three tests and declare `mod wire_contracts;` next to `mod relay_errors;` at the end of the file. Nothing
else changes; remove an import only if the compiler reports it unused.

## 4. Out of scope

Other tests, any literal or assertion, `relay_errors.rs`, older specs that name the tests, CodeScene results.

## 5. Acceptance

1. `cargo test --test bridge`: 34 passed, as before. The test name list differs only in that the three names gain the
   prefix `wire_contracts::`.
2. The tester confirms the three functions are byte-for-byte the old ones and nothing else changed.
3. In a scratch copy under `target/scratch/3j179/` with its own `CARGO_TARGET_DIR`, one isolated production mutant
   (a `#[serde(rename = "changed")]` on `BridgeDown::Ready` in `src/wire.rs`, the variant name unchanged) is caught by
   `wire_contracts::bridge_down_frames_serialize_to_the_documented_json`.
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the three tests are the last items before `mod relay_errors;` and use only `hello()`, `state()` and the two frame types | `tests/bridge/main.rs:870-955` | read |
| live tests also use `hello()` and `state()` | `tests/bridge/main.rs:102,154` | read |
| no script or CI file names the three tests | `rg` outside `docs/` and `target/` | probed |
| baseline: 34 tests pass | 3j177 and 3j178 full runs; rerun by the developer | probed at `8902446`; the file is unchanged since |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, advisor model not stated). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the mutant wording allowed renaming the Rust variant, which only fails to compile | reworded to a serde rename before lock |

Checks: developer 1 mutant and full suite; tester compared names and bytes with a `098181b` copy and ran 2 mutants; architect 1 mutant, caught. Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2373 passed, 0 failed, 3 ignored. CodeScene 208 to 207, none added. Change tag: `engineering`.
