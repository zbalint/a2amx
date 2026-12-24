# Spec 3j182: pin the coverage report mapping of the OMP extension test

## 0. Status

LOCKED.

Scope: `tests/omp_extension.rs` (one added test) and the matching row of `docs/verification-debt.md` (removed by the
architect at acceptance). No production code, no change to existing code in the test file.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `269aad9`. Context
`a2amx-lcov-mapping-test-3j182-2026-12-24`.

## 1. Why

`map_lcov_to_the_extension_source` rewrites each `SF:` line of Node's coverage report so Sonar counts the coverage for
`extension/omp.ts`. No test reads the result: a mapping that leaves the lines unchanged passes (spec 3j180's tester).

## 2. `tests/omp_extension.rs`

Add `#[test] fn the_coverage_report_names_the_extension_source()`. In a `tempfile::tempdir()` write a report with these
lines, each ending in a newline:

    TN:
    SF:/tmp/rendered/extension.mjs
    FN:1,start
    DA:1,1
    end_of_record
    SF:../other/second.mjs
    DA:2,0
    end_of_record

Call `map_lcov_to_the_extension_source` and compare the whole file with a literal: the same lines with both `SF:` lines
replaced by `SF:extension/omp.ts`, every other byte unchanged. The test needs no Node.

The agreed test seam is this file-to-file mapper: a private function of the integration test file itself, called from
its sibling test. Nothing is moved into production code or made public.

## 3. Out of scope

The existing test, the function, the rendered extension, CI and scripts.

## 4. Acceptance

1. `cargo test --test omp_extension` passes 2 tests.
2. The new test passes on the current function (a contract test; no red phase exists).
3. Isolated mutant under `target/scratch/3j182/` with its own `CARGO_TARGET_DIR`: the `SF:` branch returning `line`
   unchanged fails the new test.
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the function takes `&Path`, returns `io::Result<()>`, joins lines with `\n` including the last | `tests/omp_extension.rs:78-93` | read |
| `tempfile` is already used by this test file | `tests/omp_extension.rs` (`tempfile::tempdir()`) | read |
| a no-op `SF:` mapping passes today | spec 3j180 review record | probed by its tester |

## Amendment 1

The tester's pass found that two mutants of the mapper survive the §2 literals: mapping only `SF:` lines that end in
`.mjs`, and dropping empty lines. The test input and expected literal change in two places:

- the second source line of the input is `SF:../other/second.js` (the expected line stays `SF:extension/omp.ts`);
- one empty line follows the second `end_of_record`, in the input and in the expected literal.

Acceptance additionally: each of those two mutants fails the new test.
