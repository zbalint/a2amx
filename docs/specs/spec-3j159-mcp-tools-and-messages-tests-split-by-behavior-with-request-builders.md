# Spec 3j159: the MCP tools-and-messages tests split by behavior, with request builders

## 0. Status

LOCKED. Context `a2amx-mcp-tools-3j159-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `bccd5d4` (local; `origin/develop` is `78adbfd`). Scan baseline: `target/scratch/cand-3j158` (283 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/mcp/tools_and_messages.rs` and `tests/mcp/main.rs` (two request-builder functions added). Does not touch: `line_limits.rs`, `channel.rs`, `envelope.rs`, `process_environment.rs`, `transport_retry.rs` (its Large Method and Bumpy Road rows are a later spec), `tests/common`, any `src` file, and the scripted-server tests in `tools_and_messages.rs` (`mcp_reset_session_returns_text_and_rejects_extra_keys`, `accepted_tool_result` and the five tests after it): they keep their bodies.

Public test seam, unchanged: the `a2amx mcp` process over its stdin and stdout (JSON-RPC lines) against a real daemon. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

CodeScene flags two Large Methods in `tools_and_messages.rs`: `mcp_initialize_tools_and_message_calls` (`:4`, 202 lines) and `mcp_protocol_errors_notifications_and_argument_validation` (`:429`, 72 lines). The first runs five behaviors on one process (protocol-version negotiation, notification silence, the tool list, `list_agents` / `send_message` / `message_status` against a daemon, an unknown recipient); the second runs two (malformed JSON-RPC lines, tool-call argument validation). Each also spells the same `{"jsonrpc":"2.0","id":..,"method":..}` object out in full about 25 times. The tests become named tests, one per behavior, and two builders carry the repeated envelope.

Alternatives rejected: a table-driven runner over (request, expected code) rows (hides which rule failed; the error rows differ in what they assert); moving the 62-line expected tool list into a file (it is the contract the test pins and belongs next to the assertion; it becomes one named function in this file); builders in `tests/common` (only `tests/mcp` uses them; `line_limits.rs` may adopt them in a later spec).

## 2. Target shape

In `tests/mcp/main.rs`, beside `tool_result`:

- `fn rpc(id: impl Into<Value>, method: &str, params: Value) -> Value`: `{"jsonrpc":"2.0","id":id,"method":method,"params":params}`.
- `fn call_tool(id: impl Into<Value>, name: &str, arguments: Value) -> Value`: `rpc(id, "tools/call", json!({"name": name, "arguments": arguments}))`.

In `tests/mcp/tools_and_messages.rs`:

- `async fn mcp_scenario(agents: &[&str], scenario: impl FnOnce(McpProcess) + Send + 'static)`: starts a daemon, creates one Generic held agent per name (`common::new_agent`, `Deliver::Hold`, in order), and runs `scenario` on an `McpProcess` attached to the first agent inside `spawn_blocking`, awaiting it with one `expect("MCP scenario")` message (the old tests said "MCP pipe scenario" and "MCP protocol scenario"); the daemon guard is held until the scenario returns. All six tests use it: five pass `&["agent-plan"]` (the protocol-only and validation tests never read the name; the old second test created an unnamed agent, which no assertion observed), the status test passes `&["agent-plan", "agent-review"]`.
- `fn expected_tools() -> Value`: the four-tool schema list, verbatim (the old `json!([..])` of `:90-148`, 59 non-blank lines; about 61 as a function).
- `const HOLD_EXPLANATION: &str`: the 124-column `hold_explanation` text of the old status assert, so that rustfmt formats the scenario closure (it leaves a whole closure unformatted when any line in it passes 100 columns; the old bodies were unindented for that reason). The test asserts `status["hold_explanation"] == HOLD_EXPLANATION`.

Tests (all plain `#[tokio::test]` as the originals; none uses the multi-thread flavor):

- `mcp_initialize_negotiates_the_protocol_version_and_ignores_notifications`: the `initialize` request and its result fields (`id`, `protocolVersion`, capabilities, `serverInfo` name and version), the unsupported version answered with the latest, the three older versions echoed, the notification producing no line (the ping after it is the first reply).
- `mcp_tools_list_advertises_the_four_tools_with_their_schemas`: the name order assert and the full `assert_eq!` against `expected_tools()`.
- `mcp_tool_calls_list_send_and_report_status_through_a_daemon`: two agents (`agent-plan`, the sender, and `agent-review`); `list_agents` result, `send_message` accepted (`m_1`, `recipient_hold`), `message_status` fields and the timestamp checks. 
- `mcp_send_message_to_an_unknown_recipient_is_a_failed_tool_result`: `nobody@host-a` gives `failed_tool_result` code `unknown_recipient`.
- `mcp_rejects_malformed_json_rpc_lines_and_requests`: parse error, two blank lines, the `0xff` line, the array, the missing and non-string method, the `1.0` version, the unknown method, and the unknown notification followed by the ping.
- `mcp_tool_calls_validate_their_arguments`: missing, extra and non-string arguments, omitted `arguments` accepted, unknown tool.

Every step keeps its old request id and text: `initialize` 1 and 2, the version loop `10 + offset`, ping `"ping"`, `tools/list` 3, the daemon calls 4 to 7; the malformed run 1, 2, 3, 30, 4 and 5; the validation run 6, 7, 8, then omitted arguments at 10 before the unknown tool at 9. These requests stay literal `json!` or raw lines because the builders cannot express them: the missing-method, non-string-method and `"jsonrpc":"1.0"` objects, the omitted-arguments call (`rpc(10, "tools/call", json!({"name":"list_agents"}))` is allowed, `call_tool` always writes `arguments`), and both notification-then-ping pairs (`send` would wait for a reply a notification never produces). `rpc` always writes `params`: callers that had none (`ping`, `tools/list`, the unknown method) pass `json!({})`, which is the same request to the server (`parse_request` takes absent params as `Null` and neither handler reads them; `src/mcp.rs:544`); the tester reports whether any mutant tells them apart. The steps the old comments move with their steps ("Unknown protocol versions use the latest supported version" belongs before the `1999-01-01` request, where it was misplaced after the loop). Test count in `--test mcp`: the developer reports the count before and after (the six tests replace two: +4).

## 3. Claims about the existing code

| Claim | Where | How verified |
| --- | --- | --- |
| The two Large Methods are `:4` (202 lines) and `:429` (72 lines); `transport_retry.rs:76` has its own two rows | `target/scratch/cand-3j158/findings.tsv:178-181` | read |
| `tests/mcp/main.rs` has `tool_result`, `failed_tool_result` and `McpProcess::{spawn, send, send_raw, send_bytes, read}`; no `rpc` or `call_tool` exists anywhere in `tests` | `rg 'fn rpc\|fn call_tool' tests` | probed |
| `a2amx mcp` answers `initialize`, `ping`, `tools/list` and notifications without contacting the daemon; a tool call connects (`Client::connect_addr` at call time) | `src/mcp.rs:318-341`, `:456` | read |
| Parse errors: not JSON `-32700`; a non-object, wrong `jsonrpc`, or no string method `-32600`; unknown method `-32601`; bad arguments or unknown tool `-32602` | `src/mcp.rs:326-353`, `:534-542` | read |
| The first message a fresh daemon assigns is `m_1`, in the status test (the only one that sends successfully) | the old assert at `:176` | read |
| rustfmt leaves a `spawn_blocking` closure unformatted when a line in it passes 100 columns (the old `hold_explanation` literal), and a sketch with it shortened formats to 65 lines | consultant's rustfmt probe | probed |
| `McpProcess` is `Send` (a `Child` and two buffered handles), so the scenario closure can own it | `tests/mcp/main.rs:13-17` | read |
| The messages in the old test (`m_1`, `hold_explanation` text, `accepted_at` bounds) are asserted once each | the old body | read |

## 4. Mutation plan (tester; scratch snapshot, no checkout mutation)

Product mutants in `src/mcp.rs` (re-read each line against the tree): the latest protocol constant changed; one older supported version removed from the list; `initialize` answered with the client's version when unsupported; the `notifications/initialized` arm made to answer; a `tools/list` order change or a changed description or schema field (the tool-list test); the unknown-notification path made to answer (the `_` arm with `id` absent: only the malformed-lines test's ping read catches it); `-32700` to `-32600` for a parse error, and the `"2.0"` check removed; the `-32601` arm changed; the argument validation made to ignore extra keys or accept a non-string; omitted `arguments` rejected; an unknown tool accepted; the `message_status` or `list_agents` result field renamed. The tester names the killing test for each mutant. The tester also states whether any mutant in this list was killed by the old combined test and is now killed by nothing (a split must not lose a pin). A mutant on a path that re-executes the binary is not allowed.

## 5. Acceptance

- `cargo test --test mcp -- --list` shows the old count plus 4 (the developer states both counts); `cargo test --test mcp` passes twice in a row; `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression. Every old assert lands exactly once (the developer maps old to new). The developer reports the formatted non-blank line count of each new test and helper; none reaches 70 (`expected_tools` about 61).
- Architect: whole-tree scan against `cand-3j158`: both Large Methods of this file gone, no row added; a Code Duplication row among the new tests is accepted debt with that reason if it appears.

## 6. Out of scope

`transport_retry.rs`; `line_limits.rs` duplication (it may adopt `rpc` and `call_tool` in a later spec); the scripted-server tests of this file; any behavior change.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | The runner took one agent, so the two-agent test would have hand-rolled the same setup (a duplication the design created, about 20 lines) | The runner takes a list of agent names and all six tests use it |
| Draft review | consultant | rustfmt leaves a whole `spawn_blocking` closure unformatted when one line passes 100 columns (the 124-column `hold_explanation`); a formatted count was about 68 | The text became a const, so the closure formats |
| Draft review | consultant | The spec did not say which requests keep literal form (missing and non-string method, `"1.0"`, omitted arguments, notification pairs), kept ids only for two tests, and `rpc` always writes `params` | Section 2 lists the literal requests, keeps every id, and states the `params` change |
| Draft review | consultant | `agent: Option<&str>` contradicted its own bullet; the claims table had wrong line anchors (`:80-142`, `:149-151`) | Parameter replaced by the list; anchors corrected |
| Tester pass | tester (gpt-5.6-luna) | First report called a `has_exact_keys` mutant a survivor because its validation-only run missed `mcp_reset_session_returns_text_and_rejects_extra_keys` | Architect asked a follow-up; the global mutant is killed, and the arm-level survivors for `send_message` and `message_status` were confirmed |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, soft `ulimit -S -u`, daemon count at the start): killed by both the new tests and the old combined tests (no pin lost in the split): the latest protocol constant, a removed older version, an unsupported version echoed, `notifications/initialized` answered, a changed tool description, an unknown notification answered, parse error -32700 to -32600, the `"2.0"` check removed, the `-32601` code changed, a non-string argument accepted, omitted arguments rejected, an unknown tool accepted, a renamed `list_agents` or `message_status` field, `list_agents` accepting arguments, and `has_exact_keys` with its length check dropped (killed by the reset test). Equivalent: `params: {}` against absent params. Gap (ledgered): presence-only argument checks on the `send_message` and `message_status` arms survive; no extra-key request reaches them, before or after the split.

CodeScene: 283 to 279. Both Large Methods of `tools_and_messages.rs` cleared and two Code Duplication rows of `tests/mcp/main.rs` (the repeated envelope) cleared; none added. `engineering`: one behavior per test, one runner for the setup, two builders for an envelope written about 25 times.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
