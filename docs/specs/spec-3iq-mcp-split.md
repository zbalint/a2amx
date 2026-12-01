# Spec 3iq: split `src/mcp.rs` `run`, `handle_line`, `call_tool` and `read_request` into named steps

## 0. Status

LOCKED after consultant review m_10479 (all findings applied: the acceptance `rg` excludes the `read_request` test helper; the first pin bounds its wait for the scripted daemon; `dispatch` is async; `request_once` changes its return type; the request carries `id: Option<Value>`; a third pin for `"id": null`; no rule changed, so no second review). Context `a2amx-3iq-mcp-split`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: code-health campaign (owner goal: eliminate every CodeScene finding, then make `cs` a mandatory gate); backlog batch G, first half. A behaviour-preserving refactor; any gap the mutation pass finds on the request or retry path is closed by an amendment pin, not left open.

Scope (may edit): `src/mcp.rs` (the functions named in section 2 and the new items below), `tests/mcp/` (the three new pins of section 3, in the module that fits their theme), `docs/verification-debt.md` only if a row is needed.
Does not touch: `src/bridge.rs` (its `run` and `spawn_mcp_task` are spec 3ir; `bridge.rs` calls `McpServer::new` and `handle_line`, whose signatures do not change), `src/channel.rs`, `src/client.rs`, `src/omp.rs`, `src/hook.rs`, `src/statusline.rs`, `tool_schemas`, `initialize_result`, `parse_tool_call`, `read_capped_line`, `discard_through_newline`, `spawn_stdin_reader`, `write_response`, `configuration`, `ToolFailure`'s fields and constructors (it gains one `From` impl, section 2), the wire protocol, CHANGELOG, any other file.

## 1. Why

`cs check src/mcp.rs` reports ten findings in four functions: `run` (line 31: Complex Method cc 21, Large Method 70 lines, Bumpy Road 3 bumps, Deep Nesting 4, and a Complex Conditional at line 61), `handle_line` (line 261: cc 14, Bumpy Road 2), `call_tool` (line 323: cc 10, Large Method 81 lines) and `read_request` (line 422: nesting depth 4). Each reads as several jobs in one body:

- `run` sets up the server, then in one `select!` loop handles a stdio event (a line, an oversized line, end of input, a read error), forwards a channel delivery, and starts the channel task once the client reports `initialized`.
- `handle_line` validates the JSON-RPC envelope (five early returns) and then dispatches on the method, with a separate arm for each of the with-id and without-id forms of `ping`, `tools/list` and unknown methods.
- `call_tool` makes the daemon request for each of four tools and maps each response into that tool's payload.
- `read_request` retries a read once after a transport error, with the retry's two outcomes nested inside the first attempt's error arm.

Rejected: a trait or table of tools (four tools, each with its own payload; a table would hide the mapping); a state-machine type for the JSON-RPC session (one boolean and one optional string); moving the stdio helpers (`read_capped_line` and neighbours) to another file (cohesive, not flagged, out of scope).

## 2. Target shape

Public and crate-visible signatures do not change: `mcp::run(channel: bool, optional: bool)`, `McpServer::{new, new_inert, set_channel, initialized, client_version, handle_line}`, `configuration`, `spawn_stdin_reader`, `StdioEvent`, `tool_schemas`.

**`run`**: setup as today, then the loop. New free functions in `src/mcp.rs`:
- `async fn stdio_event(server: &mut McpServer, event: Option<StdioEvent>) -> ControlFlow<Result<()>>`: `Line` runs `server.handle_line`, writes the response if any and breaks with the write error; `Oversized` writes the `-32600 request too large` response; `Eof` or `None` breaks `Ok(())`; `Error` breaks with `reading MCP stdin: ...`. Continue otherwise.
- `async fn forward_delivery(delivery: Delivery) -> Result<()>`: writes `delivery.notification`, sends `result.is_ok()` on `delivery.written`, returns the write result (the ack is sent before the error propagates, as today).
- the delivery arm keeps its guard `if channel` and still ignores `None` from `received.recv()` (unobservable: `run` holds the sender and inert mode never spawns the task); only `Some(delivery)` calls `forward_delivery`.
- `fn spawn_channel(address, token, version, deliveries) -> JoinHandle<()>`: the existing spawned block (runs `channel::run`, prints `a2amx: channel unavailable: {error}` to stderr on error). **Superseded by amendment 1 (section 7): `spawn_channel`, `wants_channel` and the setup block are replaced there.**
- `run` computes `let wants_channel = channel && !inert;` once, and after a `Continue` from `stdio_event` starts the channel task when `wants_channel && server.initialized() && task.is_none()`. **Superseded by amendment 1.** The check now runs after every stdio event, not only after a `Line`. This is equivalent: `initialized` changes only inside `handle_line`, which runs only for a `Line`, and the check runs after that same event.

**`handle_line`**: `parse_request(line) -> Result<RpcRequest, Value>` returns the owned parts (`method: String`, `id: Option<Value>`, `params: Value`, taken out of the parsed object by matching `Value::Object(map)` and calling `remove`; `id` is `Some` whenever the key is present, so `"id": null` is `Some(Value::Null)`; `params` defaults to `Value::Null`) or the ready error response (`-32700 parse error` for bad JSON; `-32600 invalid request` for a non-object, a `jsonrpc` other than the string `"2.0"`, or a missing or non-string `method`). `async fn McpServer::dispatch(&mut self, RpcRequest) -> Option<Value>` is one `match` on the method with one arm each:
- `initialize`: store the client version, reply `id.map(|id| ...)`;
- `notifications/initialized`: set `initialized`, no reply;
- `ping`: `id.map(|id| success_response(id, json!({})))`;
- `tools/list`: `id.map(...)` with `{"tools": []}` when inert, else `{"tools": tool_schemas()}`;
- `tools/call`: `self.tools_call(id, params).await`;
- anything else: `id.map(|id| error_response(id, -32601, "method not found"))`.
`async fn tools_call(&mut self, id: Option<Value>, params: Value) -> Option<Value>`: inert gives `id.map(|id| error -32602 "a2amx is not attached to this session")` without running anything; otherwise `parse_tool_call` (failure: `-32602 invalid tool arguments`), `call_tool`, then `tool_success` or `tool_failure` built with the id (`Value::Null` when absent), and the result is returned only when `id` is `Some`. A `tools/call` notification therefore still runs the tool and sends nothing, as today.

**`call_tool`** is a four-arm match, each arm calling one method that owns one tool's daemon request and its payload: `list_agents(&mut self)`, `send_message(&mut self, to, subject, message)`, `reset_session(&mut self, to)`, `message_status(&mut self, id)`. Request kinds, the read or send path (`read_request` for `ListAgents` and `MessageStatus`, `send_request` for `SendMessage` and `Reset`), payload keys and the `response_payload` fallback are unchanged.

**`read_request`**: a private `enum AttemptError { Io, Other }` with `impl From<AttemptError> for ToolFailure` (`Io` to `daemon_unreachable`, `Other` to `internal`). `request_once` already exists (`src/mcp.rs:415`, returning `anyhow::Result<Response>`); it changes its return type to `Result<Response, AttemptError>`, sends the request, and on any failure sets `self.client = None` and returns `Io` when `is_io_error` holds, else `Other`; with no client it returns `Other`. `read_request`: establish if there is no client; clone the request; one attempt; on `Io` establish again (a failure there returns `daemon_unreachable` through `?`, as today) and attempt the clone once; map the final error with `ToolFailure::from`. The client is cleared after every failed attempt, as today. `send_request`, `establish` and `is_io_error` are unchanged.

## 3. Pins

Existing tests that pin the behaviour (read, listed in section 5): `tests/mcp/tools_and_messages.rs` (initialize, tool calls, payloads, protocol errors, argument validation), `tests/mcp/transport_retry.rs` (one retry after a transport error, no retry of a parse error, no retry of a send, dead daemon), `tests/mcp/line_limits.rs`, `tests/mcp/process_environment.rs` (inert mode, environment errors, stdin read error), `tests/claude_channel.rs` (channel start and delivery), `tests/bridge.rs` (`handle_line` through the OMP bridge).

New pins, written first and shown passing on the unchanged code (they pin behaviour no existing test reaches; the tester's pass may add more by amendment):
- `a_tools_call_notification_runs_the_tool_and_sends_no_reply`: a `tools/call` for `message_status` without an `id` against a scripted daemon; the scripted daemon (`spawn_scripted_server`, `expect_hello`, `read_request`, `write_response`) sees the `MessageStatus` request, forwards it to the test over an `mpsc` channel and answers with a `Response::Status` (otherwise the MCP blocks on the daemon read and the next `ping` is never answered); the test waits for the forwarded request with `recv_timeout` (a few seconds), so the mutant 'tool not run for a notification' fails the test instead of hanging `cargo test` (`spawn_scripted_server`'s thread blocks in `accept()` and joining it would hang); no reply line is written for the notification; a following `ping` with an id is answered.
- `ping_initialize_and_tools_list_without_an_id_send_no_reply`: each of the three sent without an `id`, then a `ping` with an id answered; shows no reply was written for them.
- `a_null_id_is_an_id_and_gets_a_reply`: `{"jsonrpc":"2.0","id":null,"method":"ping"}` is answered with `"id": null` (the key is present, so it is a request, not a notification).

## 4. Acceptance

All run on the final tree by the architect, with no warning:
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `CS_DISABLE_VERSION_CHECK=1 cs check src/mcp.rs`: no finding at `run`, `handle_line`, `dispatch`, `tools_call`, `call_tool`, `read_request`, or any new item; the file's score rises from the baseline 7.67 (judge: architect).
- Whole-tree `cs check` over `git ls-files '*.rs'`: at most 802 `warn:` lines minus the findings this spec removes; the number may not rise (judge: architect).
- `rg -n "mcp::run\(" src` shows one caller (`src/commands.rs`); `rg -n "handle_line" src` shows the definition and the two callers named in section 5 (one in `mcp.rs`, now inside `stdio_event`, one in `bridge.rs`).
- `git diff --name-only` shows only files in the scope above.
- Mutation pass by the tester in a scratch copy (section 5 plan), each surviving mutant named and classified; gaps on the request, retry, notification or channel-start path are closed by an amendment pin.
- The three new pins pass on the unchanged code and fail on their named mutants.
- No `#[test]` function is named after the old private functions: `rg -n 'fn \w*(call_tool|read_request)\w*\(' tests -g '!tests/mcp/main.rs'` matches nothing (`tests/mcp/main.rs` has a helper `fn read_request` that shares the name and is not a test).

## 5. Claims (to verify before locking)

| Claim | File:line or test | Verified how |
| --- | --- | --- |
| `tools/call` without an id still runs `call_tool` and replies nothing | `src/mcp.rs:305-317` | read |
| `handle_line` has two callers: `mcp.rs:57` and `bridge.rs:148` | `rg handle_line src` | read (rg) |
| `initialized()` and `client_version()` are used only in `run` | `rg` | read (rg) |
| `McpServer::new_inert` and `set_channel` are used only in `run` | `rg` | read (rg) |
| `read_request` clears the client on every failed attempt | `src/mcp.rs:430-451` | read |
| `request_once` can only fail with "not established" if `establish` left no client, which it cannot | `src/mcp.rs:405-420` | read |
| a failed second `establish` returns `daemon_unreachable` through `?` | `src/mcp.rs:405-413, 434` | read |
| `is_io_error` matches two daemon-client messages | `src/client.rs:151, 281` | read (rg) |
| `channel::run` has four arguments and `spawn_channel` mirrors them | `src/channel.rs:17` | read |
| only `ping`, `tools/list` and unknown methods have separate with-id and without-id arms today | `src/mcp.rs:292-319` | read |
| no existing test sends `tools/call`, `ping`, `initialize` or `tools/list` without an id, nor `"id": null` (the new pins are gaps) | every `tools/call`, `ping`, `initialize` and `tools/list` site in `tests/mcp/`, `tests/bridge.rs` (735, 754, 783, 800) and `tests/claude_channel.rs` (307); `rg '"id": ?null' tests` | read (the compact-JSON `rg` alone is not evidence: spaced and multi-line sites escape it); the tester's id-presence mutants confirm |
| the channel start check after every event is equivalent to after a `Line` | `src/mcp.rs:46-70, 261-321` | read; the consultant is asked to attack it |
| `cs check src/mcp.rs` findings: lines 31, 61, 261, 323, 422 (ten lines) | cs output 2026-12-02 | probed |
| baseline score of `src/mcp.rs` is 7.67; `cargo test --test mcp` passes 22 tests on the unchanged tree | `cs check`; cargo | probed 2026-12-02 |

Mutation plan (tester, scratch copy; each name a mutant, each expected class in brackets):
- `run`: channel start drops `task.is_none()` [should be killed or no seam]; start also when `inert` [killed by the inert tests]; `forward_delivery` sends the ack before the write [probe]; ack value inverted [`claude_channel`]; `Oversized` breaks instead of continuing [`line_limits`]; `Eof` breaks `Err` [`process_environment`].
- `parse_request`: `jsonrpc` check dropped or a non-string `jsonrpc` accepted [protocol test]; a blank line stops giving `-32700` [protocol test]; a missing `id` becomes `0` instead of `None` [probe]; non-string `method` accepted [protocol test]; `id` present only when not `Null` instead of by key presence [killed by `a_null_id_is_an_id_and_gets_a_reply`].
- `dispatch`: `ping` always replies; `tools/list` ignores `inert`; unknown method with an id gives no error; `initialize` stores no version [expect a gap: `claude_channel.rs:223` sends `clientInfo.version` but no test asserts it reaches `channel::run`; probe, and the tester proposes a pin by amendment if it survives]; `notifications/initialized` ignored [channel tests].
- `tools_call`: inert runs the tool; the `id` filter dropped (replies to a notification); the tool not run for a notification [new pin].
- `call_tool` methods: `ListAgents` uses `send_request` (no retry) [`transport_retry`]; `MessageStatus` uses `send_request`; `SendMessage` uses `read_request` (retry of a send) [`mcp_send_never_retries_after_transport_loss`]; payload key dropped or renamed per tool [payload tests].
- `read_request`: two retries; no retry; the client not cleared after a non-io error [probe: a following call must reconnect]; `Io` and `Other` swapped in `From`; a failed second establish treated as `internal`.

## 6. Out of scope

`bridge.rs` (spec 3ir); `Rpc`-style transport changes; splitting `mcp.rs` into files (the file is 691 lines, cohesive); changing the JSON-RPC protocol, tool schemas or error codes; the stdio reader thread; `ToolFailure` and `response_payload` (they are small and unflagged); any test duplication in `tests/mcp/` (separate test spec, the findings there count toward the tests half of the campaign).

## 7. Amendments

1. (Developer BLOCKED m_10484: section 2 as written leaves `run` at cc 17, 2 bumps and a Complex Conditional, against section 4's 'no finding at `run`'. The developer's tree otherwise meets section 4: `cs` 9.24, 25 `mcp` tests pass, fmt and clippy clean, the three pins pass on the unchanged code. My miss: the spec did not measure what `run` would score after only the loop was extracted.) The setup block and the channel-start state become two named items; `stdio_event`, `forward_delivery`, `parse_request`, `dispatch`, `tools_call`, the four tool methods, `AttemptError` and `read_request` stay as section 2 says and as the developer built them.
   - `fn attachment(optional: bool) -> Result<Option<(SocketAddr, String)>>`: `None` when `optional` is set and both `A2AMX_ADDR` and `A2AMX_TOKEN` are absent (the inert case); otherwise `Some(configuration()?)`, so an invalid or partial environment still fails with `ENV_ERROR` before any stdio worker starts. The doc comment's 'Environment validation happens before any stdio worker is started' stays on `run`; `run` calls `attachment` before `spawn_stdin_reader`, as the old code called `configuration` first.
   - `struct ChannelRelay { target: Option<(SocketAddr, String)>, deliveries: mpsc::UnboundedSender<Delivery>, task: Option<JoinHandle<()>> }`, the channel state of one server process, with: `fn new(target: Option<(SocketAddr, String)>) -> (ChannelRelay, mpsc::UnboundedReceiver<Delivery>)` (builds the unbounded channel); `fn start_when_ready(&mut self, server: &McpServer)` (when `target` is `Some`, `server.initialized()` holds and no task runs yet, spawn the task that runs `channel::run(address, token, version, deliveries)` with `version = server.client_version().map(str::to_owned)` and prints `a2amx: channel unavailable: {error}` to stderr on error); `fn stop(self)` (abort the task if there is one). `spawn_channel` is removed (folded into `start_when_ready`).
   - `run`: `let attached = attachment(optional)?; let mut lines = spawn_stdin_reader();` then the server is `McpServer::new(address, token)` for `Some` and `McpServer::new_inert()` for `None`; `let target = attached.filter(|_| channel)` (a clone of the pair is taken first for the server constructor, or the server takes its own copy; the developer chooses the cheaper readable form) is `Some` exactly when the old `channel && !inert` held, so `server.set_channel()` is called when `target.is_some()`, and `ChannelRelay::new(target)` is built after that. The loop keeps the `select!`: the stdio arm calls `stdio_event` and, on `Continue`, `relay.start_when_ready(&server)`; the delivery arm keeps its guard `if channel` and its `if let Some(delivery) ... forward_delivery` form; after the loop, `relay.stop()` then return the result. The equivalence argument of section 2 (the check runs after every event; `initialized` changes only in `handle_line`) is unchanged.
   - If `cs check src/mcp.rs` still reports a finding at `run` after this, the developer reports it with the numbers (BLOCKED) instead of restructuring further; the architect decides (loop guard: two rounds at most).
   Test impact: none; behaviour is unchanged, so the existing tests and the three pins stand. Mutants for the tester to add: `start_when_ready` drops the `task.is_none()` guard; `target` is `Some` for an inert server; `stop` does not abort; `attachment` returns `None` when only one variable is absent (the strict-environment tests).
2. (Consultant review m_10489 of amendment 1, applied before the developer resumes; it refines amendment 1 and replaces the parts it names. The developer's finished items stay as built.)
   - The relay keeps its sender for the life of `run`: `ChannelRelay::new(target: Option<(SocketAddr, String)>, deliveries: mpsc::UnboundedSender<Delivery>) -> ChannelRelay`, and `run` builds the channel itself (`let (deliveries, mut received) = mpsc::unbounded_channel::<Delivery>();`) so the receiver's origin stays next to the `select!` that consumes it. This replaces the tuple-returning `new` of amendment 1. `start_when_ready(&mut self, server: &McpServer)` borrows `self.target` (`let Some((address, token)) = &self.target`), clones the token and the sender into the spawned task, and never takes them from `self`; the `self.task.is_none()` check is the single 'started once' rule. If the relay gave up its sender, the task ending would drop the last sender and `received.recv()` would return `None` forever (the section 2 claim 'run holds the sender' depends on this).
   - `stop(self)` is the only place the task is aborted; there is no `Drop` impl (dropping `run`'s future detaches the task in the old code as well).
   - Server construction: `let mut server = attached.clone().map_or_else(McpServer::new_inert, |(address, token)| McpServer::new(address, token)); let target = attached.filter(|_| channel);`, then `if target.is_some() { server.set_channel(); }` and `let (deliveries, mut received) = ...; let mut relay = ChannelRelay::new(target, deliveries);` in that order.
   - The loop flattens to one branch: both `select!` arms yield a `ControlFlow<Result<()>>` and one `match` follows. `forward_delivery(delivery: Delivery) -> ControlFlow<Result<()>>` (it writes the notification, sends the ack on `delivery.written` first, then returns `Break(Err(error))` on a write error and `Continue(())` otherwise), so both arms are one step of the loop like `stdio_event`:
     `let step = tokio::select! { event = lines.recv() => stdio_event(&mut server, event).await, Some(delivery) = received.recv(), if channel => forward_delivery(delivery).await };` then `match step { ControlFlow::Break(outcome) => break outcome, ControlFlow::Continue(()) => relay.start_when_ready(&server) }`.
     Equivalence: the `Some(delivery)` pattern disables the arm for one `select!` call when `recv` returns `None` instead of ignoring it and looping; both are unobservable because the relay holds a sender, and the lines arm is always enabled, so `select!` never finds every arm disabled. `start_when_ready` now also runs after a delivery: equivalent by the section 2 argument (`initialized` changes only inside `handle_line`, so the check can only newly pass after a stdio event). This replaces the delivery-arm paragraph of amendment 1.
   - Doc comments: 'Optional mode uses an inert server only when both session variables are absent' moves to `attachment`; 'Environment validation happens before any stdio worker is started' stays on `run`.
   - Mutants for the tester, replacing amendment 1's list: `start_when_ready` drops the `task.is_none()` guard (spawns a second task: killed only if two `claude/channel` connections are observable, else no seam); `target` is `Some` for an inert server; `stop` does not abort; `attachment` returns `None` when only one variable is absent (strict-environment tests); the relay's delivery arm ignores the `if channel` guard; `forward_delivery` returns `Continue` after a write error; the ack is sent after the write error returns.
   - If `cs check src/mcp.rs` still reports a finding at `run` after this, the developer reports BLOCKED with the numbers (the loop guard then leaves no further round: the architect decides, and a lone Bumpy Road at `run` may be recorded as accepted debt with its reason rather than contorted).
