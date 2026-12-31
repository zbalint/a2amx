# Spec 3j250: the daemon config show tests get their own file

## 0. Status

LOCKED. Main checkout, branch `develop`; context `a2amx-cs-e191-3j250`; test seam:
`cargo test --test config`. **Scope:** `tests/config/daemon_file.rs`, `tests/config/daemon_show.rs`
(new), `tests/config/main.rs`. Does not touch `src/`, other test files, or `docs/` (the architect
updates the CodeScene document and the 3j248 record).

## 1. Why

Spec 3j248 added a test to `tests/config/daemon_file.rs`, and CodeScene then reports Low Cohesion on that
file (none at `0bc5ab2`). A change may introduce no finding. The file holds two subjects: the `daemon.toml`
file itself (load, validation, durations, writing the template) and what `show_daemon` and the template
texts print. Splitting along that line is a
pure move; a probe at `2698bd5` scored both halves 10.0. Rejected: removing or merging the new test (loses
coverage); waiting for an exception (not acceptance).

## 2. `tests/config/daemon_show.rs` (new)

`use super::*;`, a blank line, then these four tests of `tests/config/daemon_file.rs` at `2698bd5`, moved
byte for byte with their attributes, in this order:

1. `show_daemon_reports_values_and_sources`
2. `key_table_drives_show_and_template`
3. `docs_template_is_consistent`
4. `show_daemon_marks_only_the_key_set_in_the_file`

`include_str!("../../docs/configuration.md")` stays valid: the new file is in the same directory.

## 3. `tests/config/daemon_file.rs` and `tests/config/main.rs`

Remove those four tests and nothing else; `daemon_bot_limits_validate_and_load_from_file` stays. Add
`mod daemon_show;` to `main.rs` after `mod daemon_file;`.

## 4. Out of scope

Renaming tests, changing bodies, moving helpers out of `main.rs`, any other split.

## 5. Acceptance

1. `cargo test --test config -- --list` captured before the edit and after: after removing only the
   leading `daemon_file::` and `daemon_show::` prefixes and sorting (keeping duplicates), equal, with 48
   tests; `daemon_file::` goes from 18 tests to 14 and `daemon_show::` has the four of §2.
2. `cargo test --test config`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
3. Each moved body and each remaining test equals its old text, compared as ordered ranges against
   `git show 2698bd5:tests/config/daemon_file.rs`; only the `use` line and blank lines at joins differ.
4. (Tester) In a scratch copy, each mutant alone; a named moved test must fail, not merely the target.
   All are isolated (no re-execution of the binary).
   - `show_daemon` looks up `listen` and `host_name` sources under each other's key, and one limit's
     source (for example `limits.bot_inbound_per_minute`) under another's, printed key and value
     unchanged: `show_daemon_marks_only_the_key_set_in_the_file` fails on both.
   - One key's line removed from the show text: the same test fails.
   - The env override shown as `file`: `show_daemon_reports_values_and_sources` fails.
   - One assignment omitted from the daemon template: `key_table_drives_show_and_template` fails.
   - Only the gateway template's prose changed in the scratch `docs/configuration.md`:
     `docs_template_is_consistent` fails.
5. (Architect) CodeScene: comparing `0bc5ab2` with the final commit shows no added finding.

## Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| the four tests are at 402-462 and 489-546; `daemon_bot_limits_validate_and_load_from_file` is at 464-487 | `tests/config/daemon_file.rs` | read (architect, consultant) |
| 48 tests, 18 of them in `daemon_file` | `cargo test --test config -- --list`; `#[test]` count | probed |
| `layout` and `empty_overrides` come from the parent module | `tests/config/main.rs:13-39` | read |
| both halves score 10.0 | `cs review` on the two split texts | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | §5.1 would report a false difference: stripping prefixes changes the list order | compare sorted |
| Draft review | consultant | §5.4 did not exercise the env source, the daemon template or the gateway template | mutants added |
| Draft review | consultant | no claims table | added |

Implementation, tester pass and architect review: no problems found. Every §5.4 mutant was killed by the
named test; no survivors. CodeScene from `0bc5ab2`: no added finding.
