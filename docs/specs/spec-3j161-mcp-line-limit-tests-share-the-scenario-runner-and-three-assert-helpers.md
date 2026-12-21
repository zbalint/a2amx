# Spec 3j161: the MCP line-limit tests share the scenario runner and three assert helpers

## 0. Status

LOCKED. Context `a2amx-mcp-limits-3j161-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `2d3038f` (local; `origin/develop` is `78adbfd`). Scan baseline: `target/scratch/cand-3j160` (277 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/mcp/line_limits.rs`; `tests/mcp/main.rs` (receives `mcp_scenario`); `tests/mcp/tools_and_messages.rs` (loses `mcp_scenario`, nothing else). Does not touch: any other test file, `src`, `docs` other than this spec's own record.

Public test seam, unchanged: the `a2amx mcp` process over stdin and stdout against a real daemon. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`tests/mcp/line_limits.rs` (199 lines) holds six tests that each spell out the same 12-line daemon-and-agent setup (rows `:4`, `:38`, `:74`, `:103`, `:132` Code Duplication) and end with the same two lines ("stdout is empty to EOF and the process exits 0"; row `:1` Duplicated Assertion Blocks). Four of them assert the same three-line "request too large" error. Spec 3j159 added `mcp_scenario(agents, scenario)` in `tools_and_messages.rs` for exactly this setup; it moves to `tests/mcp/main.rs` (the module root all MCP test files use) so `line_limits.rs` can use it.

Three helpers local to `line_limits.rs`, each a convention of this file: `assert_request_too_large(&Value)` (the `-32600` code, the `null` id, the `request too large` message; four uses), `assert_exits_cleanly(&mut McpProcess)` (`read_to_eof` empty, `child.wait` code `Some(0)`; six uses) and `assert_pong(&Value)` (id `1`, result `{}`; three uses: the two `send` replies and the unterminated ping read by `mcp.read()`). All three carry `#[track_caller]` (the repo does so in `tests/picker/parser.rs` and `tests/daemon_cli/screen.rs`), so a failure points at the test step.

Alternatives rejected: one test parameterized over the line shape (the six tests differ in how the bytes are sent and what follows, and each name says what it pins); a helper for the `ping` request itself (`rpc(1, "ping", json!({}))` already reads as one line).

## 2. Target shape

- Move `async fn mcp_scenario(agents: &[&str], scenario: impl FnOnce(McpProcess) + Send + 'static)` verbatim from `tools_and_messages.rs:5-28` to `tests/mcp/main.rs`, below `failed_tool_result` and before the `mod` list. `tools_and_messages.rs` keeps calling it through `use super::*`.
- In `line_limits.rs`: `#[track_caller] fn assert_request_too_large(response: &Value)`, `#[track_caller] fn assert_exits_cleanly(mcp: &mut McpProcess)` (`&mut` because the old tests call `mcp.read_to_eof()` and `mcp.child.wait()`; it does not close stdin, every test closes it before) and `#[track_caller] fn assert_pong(response: &Value)`.
- Each of the six tests becomes `mcp_scenario(&["agent-plan"], |mut mcp| { .. }).await` with its old steps in order, ids, byte payloads and test names unchanged. The agent name is never read by five tests; the sixth (`mcp_rejects_oversized_send_message_before_daemon_write`) asserts `agent-plan@host-a` in its `list_agents` result, so the name is `agent-plan` for all six (the old five created an unnamed agent, which no assert observed).
- The old `expect(..)` texts of the six `spawn_blocking` awaits are replaced by the runner's single `"MCP scenario"`.

The `ping` request in two tests becomes `mcp.send(rpc(1, "ping", json!({})))` (the same request to the server; `params` absent and `{}` are equivalent, `src/mcp.rs:544`); the `tools/call` request of the last test becomes `call_tool(1, ...)` and `call_tool(2, "list_agents", json!({}))` with the `2 * 1024 * 1024`-byte `to` unchanged.

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| The findings are `line_limits.rs` `:1` Duplicated Assertion Blocks and Code Duplication at `:4`, `:38`, `:74`, `:103`, `:132` | `target/scratch/cand-3j160/findings.tsv:170-175` | read |
| Five of the six tests create an unnamed agent; only the last names `agent-plan` and asserts the name | `tests/mcp/line_limits.rs` | read |
| `mcp_scenario` has one definition and only `tools_and_messages.rs` calls it | `rg mcp_scenario tests` | probed |
| A line of `MAX_FRAME_LEN + 1` bytes with and without a newline, `2 * MAX_FRAME_LEN` in 300 000-byte chunks, and an unterminated ping each take the paths named by the test titles | the six test bodies | read |
| The oversized `to` (2 MiB) is refused by the MCP process before any daemon write: the response id is `null` and error `-32600` | the sixth test | read |
| `McpProcess::read_to_eof`, `close_stdin`, `send_bytes` exist, and the `child` field (private, visible to the child modules through `use super::*`) | `tests/mcp/main.rs:19`, `:142-177` | read |
| The ping reply assert pair `id == 1`, `result == {}` occurs three times (`line_limits.rs:26-27`, `:62-63`, `:148-149`) | `rg 'ping\[' tests/mcp/line_limits.rs` | probed |

## 4. Mutation plan (tester; scratch snapshot)

Product mutants in `src/mcp.rs` (re-read each line first; none on a path that re-executes the binary): the line limit off by one in each direction (`MAX_FRAME_LEN` accepted becomes rejected, and `+ 1` accepted), the oversized-line error code or message changed, the rest of an oversized line not discarded, an oversized line at EOF not reported, the unterminated final line at EOF not served, the oversized `send_message` reaching the daemon, the exit code not `0` after EOF, a request without `params` not answered (after the refactor only `mcp_accepts_an_unterminated_ping_at_eof` sends one, through raw bytes). The tester names the killing test per mutant and states whether the old file killed it too; no pin may be lost.

## 5. Acceptance

- `cargo test --test mcp -- --list` count before and after equal (40); `cargo test --test mcp` passes twice in a row; clippy `-D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression. The developer reports the old-to-new assert map and the formatted non-blank line count of each test and helper.
- Architect: whole-tree scan against `cand-3j160`: the six `line_limits.rs` rows gone, none added; if a Code Duplication row remains between two of the tests (the oversized-line pair, or the EOF pair of tests 4 and 5), it is accepted debt with that reason and a candidate row, not merged; the test bodies are 9 to 20 lines and are not merged to clear a row.

## 6. Out of scope

`channel.rs`, `envelope.rs`, `process_environment.rs`; any production change; merging the line-limit tests.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The draft rejected a ping helper as "two uses only"; the ping reply assert pair occurs three times (`line_limits.rs:26-27`, `:62-63`, `:148-149`), which would have left the Duplicated Assertion Blocks row open | A third helper, `assert_pong`, added; all helpers `#[track_caller]` |
| Draft review | consultant | The debt clause covered only the oversized-line pair; the EOF pair could also remain; the spec called `child` a public field though it is private to the module tree | Clause widened; wording corrected; a mutant for a request without `params` named |
| Tester pass | tester (gpt-5.6-luna) | Three scratch setup slips, disclosed after the report: a `cp` of a baseline file that existed only in the other scratch, an old-snapshot baseline copied in by hand, and a restoration `cmp` on a mistyped path (exit 2, rechecked on the right path, exit 0); the checkout's `src` and test diff checksum never changed | Every mutant ran from a verified scratch baseline; the architect verified `git diff -- src` empty and the checksum |
| Architect review | architect | After the refactor the oversized-line pair (tests 1 and 2) still shares a four-line tail: two Code Duplication rows remain | Kept as accepted debt per the locked clause, recorded as owner candidate row 29 in `docs/cs-false-positive-candidates.md`; not merged |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, `timeout`, daemon count at the start): ten product mutants in `src/mcp.rs`, each killed by the named test in both the new set and the old file (the limit off by one both ways, the error code, the error message, the rest of an oversized line not discarded, an oversized line at EOF not reported, an unterminated final line at EOF not served, a 2 MiB `send_message` frame admitted, a nonzero exit at EOF, a ping without `params` unanswered). No survivors, no pin lost.

CodeScene: 277 to 273. Five Code Duplication rows to two and the Duplicated Assertion Blocks row cleared; none added. `engineering`: the daemon-and-agent setup repeated in six tests becomes one runner; the three assert helpers name conventions of the file (request too large, clean exit, pong). The two remaining rows are a shared tail over two different ways of sending the same oversized line, accepted as debt.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
