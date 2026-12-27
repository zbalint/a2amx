# Spec 3j215: exact-value assertions and one boundary test of its own

## 0. Status

LOCKED.

**Scope:** `tests/confine/plan_basics.rs`, `tests/refs_and_list.rs`,
`tests/daemon_cli/daemon_lifecycle.rs`. Does not touch production code, `tests/common`, other
tests, `AGENTS.md`, or any document. Main checkout, branch `develop`, base `bec0f86`. Seams:
the test targets `confine`, `refs_and_list`, `daemon_cli`. Context
`a2amx-codescene-triage-2026-12-22`.

## 1. Why

CodeScene reports "Large Assertion Blocks" for four untried ledger rows (E77, E79, E84, E90).
In each the assertions say less, or say it in more pieces, than one reader needs: substring
checks where the exact list is known, one row split over two slices, two contracts in one test,
and assertions implied by a stronger one beside them. A trial also rejected shapes that only
moved the finding: a three-way split of the discord rejection test (adds five Code Duplication
findings), binding a value only to break a run (`tests/picker/view.rs`), and a
`generated_name` helper (adds a String Heavy finding and is not needed).

## 2. `tests/refs_and_list.rs`

2.1 `list_reports_explicit_omp_and_generated_generic_harnesses`: replace the four assertions
(`[..2]` and `[2..3]` of `cells[0]` and `cells[1]`) with
`assert_eq!(&cells[0][..3], ["s1", omp_name, "omp"]);` and the same for `cells[1]` with
`"s2"`, `generic_name`, `"generic"`. Nothing else in the test changes; no helper.

2.2 `list_as_accepts_session_id_like_its_name`: keep `assert_eq!(by_id_out, by_name_out)`, the
earlier status checks and `assert!(!by_id_out.contains("b-developer"))` (it covers every
field, not only the name). Replace the three positive `contains` assertions with the NAME
column of every row after the header
(`.map(|line| line.split_whitespace().nth(1).expect("NAME column"))`, collected into
`Vec<&str>`) compared with `["a-architect", "a-developer", "b-architect"]`. This also pins
order and that no other row is listed.

## 3. `tests/confine/plan_basics.rs`

3.1 New `fn unhide_and_missing_request(fixture: &Fixture) -> ConfineRequest` holding the
request literal now built inside
`plan_skips_missing_and_unhides_existing_home_secrets_read_only`, unchanged.

3.2 New test `plan_keeps_state_and_runtime_out_of_the_writable_set`: a fresh fixture, a plan
from that request, and the three assertions that today open the old test, moved unchanged:
the working directory is writable; no writable path starts with the state or the runtime
directory; no protected path starts with the state directory. (Protected paths are not
checked against the runtime directory today and this spec does not add it.)

3.3 The old test keeps its name, builds the same plan and keeps every other assertion.

## 4. `tests/daemon_cli/daemon_lifecycle.rs`

`config_show_is_read_only_on_fresh_root`: keep `assert_eq!(stdout(&output), expected)` (the
`text` binding goes) and `assert!(!home.exists())`. Delete the line-count assertion (implied
by equality with a literal of fixed length; the three paths formatted into it come from a
`tempfile` directory and hold no newline) and the four `!home.join("config...").exists()`
assertions (implied by the root not existing).

## 5. Claims about existing code

| claim | where | how |
| --- | --- | --- |
| `cells` rows are the split whitespace columns after the header: id, name, harness | `tests/refs_and_list.rs`, the test in 2.1 | read; trial run passed |
| the NAME column is the second whitespace field and the three names come in that order | trial run of 2.2 | probed (developer trial, `refs_and_list` 15 passed) |
| the state/runtime assertions hold for the unhide request, not only a default one | old test body | read; trial `confine` 288 passed |
| `!home.exists()` implies the four descendant paths do not exist | `Path::exists` semantics | read |
| the three changed files score 10.00 with these shapes | `cs check` on copies with `tests/` in their path | probed (architect for 2, developer for 3 and 4) |

## 6. Out of scope

- E72, E73 (`tests/picker/view.rs`), E96, E182 (`tests/discord/rest.rs`) and E37 stay open.
  E37 needs a production seam for the hardcoded `/run/dbus`.
- The other assertion blocks in the three files stop being reported because the rule counts
  per file. They are not counted as fixed and are not edited.
- The sibling `list_as_applies_mutual_agent_allow` keeps its `contains` checks.

## 7. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass; the
  suite is 2390 passed, 3 ignored (one new test over 2389). `--list` of `confine` gains
  exactly the test of 3.2; the other two targets are unchanged. Known flaky tests are in
  `docs/verification-debt.md`; rerun once and report.
- `cs check` on the three files reports 10.00.
- `scripts/codescene-count.sh` against the base: nothing added.
- Mutants, in a scratch copy, bounded per `AGENTS.md`, each failing the named test:
  `list` prints the harness column wrong for a generic session (2.1); `list --as` omits one
  permitted session or includes `b-developer`, in the rendering both calls share so the
  equality check cannot be what kills it (2.2); the planner makes the state directory
  writable (3.2); `config show` creates the root directory (4).

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex GPT-6 (as it stated); developer Gemini
Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED
cycles: 0. CodeScene 115 to 102, no new finding; four rows fixed, the other nine blocks in the
three files stop being reported through the per-file threshold and are not counted as fixed.
The changes are engineering (exact values, one test per contract, redundant checks removed).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| design trial | developer, architect | a `generated_name` helper added a String Heavy finding and was not needed; the discord split added five duplication findings | helper dropped; E96 left open |
| draft review | consultant | the new test's name and prose claimed runtime was checked against protected paths | exact three checks stated and the test renamed |
| draft review | consultant | replacing `!contains("b-developer")` would drop the whole-output exclusion | assertion kept |
| draft review | consultant | the line count follows from equality only if the temp paths hold no newline | assumption stated |
| tester pass | tester | a known flaky test was missing from `docs/verification-debt.md` | row added |
| architect review | architect | the architect's own duplicate-row mutant was equivalent (rows are zipped with the sessions) | replaced by one that reaches the output; killed |
