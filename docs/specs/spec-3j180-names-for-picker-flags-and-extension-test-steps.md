# Spec 3j180: names for the picker flags and the extension test's two steps

## 0. Status

LOCKED.

Scope: `tests/picker/view.rs` and `tests/omp_extension.rs` only. No production code, no other file.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0abfa4c`. No public seam changes. Context
`a2amx-picker-and-omp-test-names-3j180-2026-12-24`.

## 1. Why

`picker_entry` takes `private` and `held` as positional booleans, so a call reads `…, false, EntryState::Idle, true)`.
`omp_extension_behavior_tests_pass` holds a Node version probe and an LCOV path rewrite inline between the steps of the
test. Both are in the next-fix queue of `docs/cs-false-positive-candidates.md`; clearing a row is not a goal.
Rejected: a params type or builder (`PickerEntry` already has named fields).

## 2. `tests/picker/view.rs`

Replace `picker_entry` with a helper of the same name that takes `id`, `name`, `team` and `state` and returns a public,
not held entry (`private: false`, `held: false`), with a one-line doc comment saying so. A call that needs `true` writes
it by field: `PickerEntry { private: true, ..picker_entry(..) }`, likewise `held: true`. Every entry keeps today's six
values and its place in its list.

## 3. `tests/omp_extension.rs`

Add two functions below the test and call them from it:

- `fn installed_node_major() -> Option<u32>`: the `node --version` probe as it is today, `None` when Node is missing,
  fails or its output does not parse.
  The parse stays as lenient as today (the first `.`-separated component only, so `v22.xyz` reads as 22).
- `fn map_lcov_to_the_extension_source(lcov: &Path)`: reads the report, rewrites each `SF:` line to
  `SF:extension/omp.ts`, writes it back; the same statements, including the two `unwrap()`s (`lcov`
  is passed on as it is, not borrowed again).

The test keeps, unchanged: `MIN_TESTS`, the `>= 22` requirement, the `A2AMX_REQUIRE_NODE` failure and the skip message,
the node arguments, the coverage comment, every assertion and the final `println!`. The part of the coverage comment
that describes the mapping may move to the new function's doc comment if it then reads in one place; no information is
dropped.

## 4. Out of scope

Other tests in `tests/picker/`, expected values, `tests/omp_extension/`, the CI file, CodeScene results.

## 5. Acceptance

1. `cargo test --test picker` passes with the same count and names as at `0abfa4c`; `cargo test --test omp_extension`
   passes (1 test) with Node present.
2. With `A2AMX_JS_LCOV` set to a file under `target/`, the report written before and after the change has the same
   `SF:` lines (`SF:extension/omp.ts` only).
3. The tester confirms that every finished entry, overrides included, is field-for-field the old one. Four of the 17
   entries need an override: `s2` and the second `solo` are private, `s3` is private and held, `t3-e1` is held.
4. In a scratch copy under `target/scratch/3j180/` with its own `CARGO_TARGET_DIR`, isolated mutants (test code): the
   helper defaulting `held: true` is caught by a `picker` test; `installed_node_major` returning `None` with
   `A2AMX_REQUIRE_NODE=1` makes `omp_extension` fail.
5. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| `PickerEntry` has six public fields: id, name, team, private, state, held | `src/picker.rs:189-196` | read |
| `picker_entry` is used only in `tests/picker/view.rs` | `rg "picker_entry\(" tests/picker` | probed |
| the probe and the mapping use no other local of the test than the lcov path | `tests/omp_extension.rs` | read |

## Amendment 1

§3 asked for a plain helper with the two `unwrap()`s, which fails §5.5: `unwrap_used` is denied (`Cargo.toml:34`)
and `clippy.toml` allows it only in tests, not in plain helper functions of a test file.

The signature is `fn map_lcov_to_the_extension_source(lcov: &Path) -> std::io::Result<()>`; the two file calls use
`?`, and the test calls `map_lcov_to_the_extension_source(&lcov).unwrap();` where the block stood. No lint
suppression. Everything else stands.

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, advisor model not stated). BLOCKED/amend cycles: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | "prints something else" could invite a stricter version parse; the entry parity check did not say that overrides count | reworded before lock |
| implementation | developer (Gemini) | the architect's helper signature kept two `unwrap()`s in a plain function, which clippy denies | Amendment 1: the helper returns `std::io::Result<()>` |
| tester pass | tester (deepseek) | a no-op `SF:` mapping survives: no test reads the report | gap, older than this spec; recorded in `docs/verification-debt.md` |

Checks: developer 2 mutants and full suite; tester compared all 17 entries and both `SF:` outputs, probed the Node and LCOV branches and ran 2 mutants (1 caught, 1 the survivor above); architect 2 mutants, both caught. Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2373 passed, 0 failed, 3 ignored. CodeScene 207 to 205, none added. Change tag: `engineering`.

