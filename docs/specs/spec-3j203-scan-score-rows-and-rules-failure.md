# Spec 3j203: exact score rows and a test of its own for a bad rules file

## 0. Status

LOCKED.

Scope: `tests/codescene_count/scan.rs`. Tests only; `scripts/codescene-count.sh` is not changed. Main
checkout, branch `develop`, base `889d4c9`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

`scan_accepts_a_not_applicable_score_and_keeps_it_in_scores` checks three substrings of `scores.tsv`,
so extra, repeated or reordered rows pass. The rules-file test ends with a second, independent run
for an invalid rules file, on a fixture the first run already used. Ledger E29, E34. Rejected: E30's
split into three tests (all three would read one `args.log` from the same run); it stays open.

## 2. E29

The three `contains` checks become one `assert_eq!` of the whole `scores.tsv`:
`"src/a.rs\tN/A\ntests/b.rs\t9.50\ntools/c.mjs\t9.50\n"`. The summary check stays.

## 3. E34

The invalid-rules run leaves
`scan_with_a_rules_file_reports_raw_findings_and_what_the_rules_change` and becomes
`scan_fails_when_the_rules_file_is_invalid`: its own `populated()` fixture with the committed
`.codescene/code-health-rules.json` (`{}\n`), `scan --out target/report <commit>` with
`FAKE_CS_RULES=bad`, and `assert_failure_cleanup(&fixture, &output, 1, "rules")`, which checks
everything the old two lines checked and also that the report directory does not exist. The first
test keeps everything else and gains `assert_no_scratch(&fixture)` after its last assertion, so a
scratch leak after a successful rules scan is still caught. The out directory is `target/report`; any
other name makes the absence check vacuous.

E34's row stays open: the remaining successful-report test is still flagged. The split is made
because it is a better test, not for the finding.

## 4. Out of scope

E30 to E33, every other test, the script, the fixtures, ledger, changelog.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test codescene_count -- --list` differs from HEAD only by the one added name (42).
- CodeScene compare on the formatted file: the line-43 finding (E29) is gone, the findings for the
  tests at old lines 82, 98, 130, 184 and 383 remain, none is added.
- The tester mutates `scripts/codescene-count.sh` in a scratch copy, each isolated, one at a time:
  - line 188, the `printf` to `scores.tsv` duplicated (counts untouched): the score test fails on
    equality.
  - line 252, `|| fail ...` replaced by `|| true`: the new test sees exit 0.
  - line 252, `mkdir -p "$output"` added in the failure branch before `fail`: the new test fails
    because the report directory exists.

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| the score test checks three substrings | `scan.rs:50-53` | read (trial diff) |
| `scores.tsv` rows are tab-separated, newline-terminated and sorted by path | `scripts/codescene-count.sh:188,198-203` | read by consultant |
| the trial passes `codescene_count` (42), fmt, clippy; the line-43 finding clears, no other finding vanishes | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. Both changes are tagged `engineering` by the
consultant. Final run by the architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean;
CodeScene 153 to 152, no new finding. All mutants caught (tester: the three of section 5 and one of
its own; architect: score order reversed, report directory left after a rules failure).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the split dropped the leftover-scratch check after the successful rules scan | kept with `assert_no_scratch` in section 3 before lock |
| draft review | consultant | the remaining findings and mutant isolation were not stated | sections 5 and 6 corrected before lock |
