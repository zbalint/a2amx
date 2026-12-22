# Spec 3j169: two long tests

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Developer scope: `tests/agy_plugin.rs` and
`tests/explain.rs`. `AGENTS.md` carries the owner's uncommitted edit and stays untouched.

## 1. Why

One test pins four unrelated behaviors, so its name says nothing and the first failure hides the
rest of the test. Another spends most of its body setting up an OMP target before it gets to what it checks.

## 2. Target shape

1. `tests/agy_plugin.rs`: `install_characterizes_edge_errors_precedence_and_list_limits` is replaced
   by four tests, each with its own `Stub`. Every expected message and assertion is kept.
   - `install_refuses_a_missing_or_unusable_installed_binary`: the binary replaced by a directory,
     the empty program name with the binary missing, and the binary that does not support
     `mcp --optional`.
   - `install_reports_errors_in_precedence_order`: the missing `agy`, the invalid list JSON and then the
     failed validate, in today's order, since the invalid-JSON state stays in place when validate
     fails. No `plugin install` call is logged after the two error cases that use the stub. It then
     removes the invalid marker, resets the state to `[]` and asserts that install succeeds.
   - `install_keeps_a_stray_install_directory_and_reinstalls_over_a_padded_version`: from the stray
     directory through the padded version and its install count of 2,
     then one more install on that state with the count still 2.
   - `install_accepts_64_kib_of_list_output_and_rejects_one_byte_more`: starts from state `[]` and one
     install, then pads that state to 65536 and 65537 bytes. Its install count after the 65536 case
     is 1, not today's 2, because this test has no padded-version reinstall before it.
2. `tests/explain.rs`: `async fn omp_explain_target(admin: &mut Client, home: &Path) -> (String, BridgeLink)`
   creates the OMP target `target` controlled by `controller`, waits for its credentials, connects the
   bridge, sends `Hello`, asserts `Ready` and sends the idle `State`. It returns the session id and the
   link, which the test must keep alive. `stale_omp_draft_preview_does_not_clear_the_hold` calls it
   after creating the controller, binding the link to a named `_bridge` (not `_`) so it lives to the
   end of the test. `home` is the daemon directory, where the credentials file is written
   as today.

## 3. Claims

| Claim | How |
| --- | --- |
| The long agy test's blocks share only the `Stub`, and the files it writes are listed above | read; developer confirms before splitting |
| `Stub::layout` can be called again to rewrite the installed binary | read in the test; developer confirms |

| Within today's test `argv.log`, the relist marker and staged files accumulate across blocks (`Stub`, `src/agy.rs` staging), so a count in a new test starts from that test's own installs | read; developer confirms |

A false claim is a BLOCKED.

## 4. Verification (tester)

Scratch copy, bounded as `AGENTS.md` says. Compare every assertion of the old agy test with the new
tests: none lost, none weakened. Mutants in `src/` (isolated; no path that re-executes the binary),
each of which must still be caught by the new test that owns it:

- the 64 KiB list-output limit one lower and one higher (`src/agy.rs`);
- the raw version inequality removed, so the padded version is not reinstalled (`src/agy.rs`);
- the bridge's recorded `idle` forced false where the daemon stores it (`src/daemon/bridge.rs`),
  leaving the other use of `idle` as it is, for the `explain` test.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`
  pass with `A2AMX_REQUIRE_NODE=1`; the test count rises by exactly 3.
- `scripts/codescene-count.sh` scan and compare against the base show no new finding. The two Large
  Method findings are expected to clear; one that remains is reported, not worked around.
## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED cycles: 0; amendments: 0 after lock.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The split would no longer check that a failed validate installs nothing, recovery after it, or that a padded reinstall is not repeated | Added to section 2 |
| Draft review | consultant | The claims table omitted state the old test accumulated across blocks | Claim added |
| Draft review | consultant | The mutant for the `explain` helper edited the test, not `src/` | Mutant changed to the bridge's stored `idle` |

Tester: no findings, 4 mutants killed. Architect: 3 mutants killed, full suite 2359 passed. CodeScene 228 to 226, none added. Both changes are `engineering`.
