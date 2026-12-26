# Spec 3j205: name the launch options in the explain tests

## 0. Status

LOCKED.

Scope: `tests/explain.rs`. Tests only. Main checkout, branch `develop`, base `f44e637`. Context:
`a2amx-codescene-triage-2026-12-22`. Reference: `target/scratch/3j205-trial-explain/trial.diff`.

## 1. Why

`start_command` and `start_session` take `name`, `harness` and `deliver` positionally; the last two
are both `Option<&str>`, so a call reads `None, None` or `Some("claude"), Some("auto")` and a swap
compiles. The three are the flags of one `a2amx new`. Ledger E150, E151. Rejected: defaults or a
builder (two callers each; more code than they save).

## 2. Change

```rust
struct LaunchOptions<'a> {
    name: &'a str,
    harness: Option<&'a str>,
    deliver: Option<&'a str>,
}
fn start_command(home: &Path, options: LaunchOptions<'_>, command: &[&str])
fn start_session(home: &Path, options: LaunchOptions<'_>, command: &str)
```

No methods, no `Default`. The argument vector `start_command` builds is unchanged.
`start_generic` keeps its signature. Three callers construct `LaunchOptions` with all fields:
`start_generic` (`Some("generic")`, `deliver`), `start_inferred_claude` (`None`, `None`) and
`claude_explain_reports_needs_input_reason` (`"input"`, `Some("claude")`, `Some("auto")`).
`start_session` forwards it unchanged.

## 3. Out of scope

`start_generic`'s callers, the file's Low Cohesion finding (E186), every other test, ledger,
changelog.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cargo test --test explain -- --list` is unchanged (17).
- Every launched argument vector equals the one at HEAD.
- CodeScene compare on the formatted file: both Excess Number of Function Arguments findings are
  gone, nothing added.
- Mutants, each isolated in a scratch copy, on `start_command`, each dropping the flag and its
  value: `--harness` (expected: `claude_explain_reports_needs_input_reason` fails, allow over 30 s);
  `--deliver` (expected: `ready_generic_explain_reports_state_and_open_reset_gate` fails on
  `hold: none`). Classify a survivor.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| two callers of `start_command`, two of `start_session` | `tests/explain.rs:87,91,103,267` | read by architect (`grep`) |
| the trial passes explain (17), fmt, clippy | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED cycles: 0. The change is tagged `engineering` by the
consultant. Final run by the architect: 2388 passed, 0 failed, 3 ignored; fmt and clippy clean;
CodeScene 148 to 146, no new finding. All mutants caught (tester: both of section 4 and a swap of
the two flag values; architect: `start_inferred_claude` given an explicit `generic` harness).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | section 2 counted four call sites spelling all fields; three construct the struct and one forwards it | corrected before lock |
