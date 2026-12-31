# Spec 3j252: the OMP smoke tests' fake model server gets its own module

## 0. Status

LOCKED. Scope: `tests/omp_smoke.rs` (edit), new `tests/omp_smoke/fake_model.rs` and
`tests/omp_smoke/replies.rs`. Does not touch `src/`, `extension/`, `tests/common/`, `Cargo.toml` or docs.
Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`; context `a2amx-i33-3j252`.

## 1. Why

`tests/omp_smoke.rs` is 1,009 lines, over the 1,000-line goal, and mixes a fake OpenAI-compatible model
server with the scenarios that drive a real OMP against it. It also has four CodeScene findings: Bumpy Road
(`run_server`), Complex Method and Complex Conditional (`write_completion`), Large Method
(`native_message_case`). A finding moved into a new file counts as introduced, so the move also fixes the
design behind each.

## 2. Pins first: `tests/omp_smoke/replies.rs`

Before any other edit, add `mod replies;` (with `#[path = "omp_smoke/replies.rs"]`; `tests/omp_smoke.rs`
stays the crate root, and no `main.rs` is added). These are not ignored and need no `omp`. They start
`FakeServer`, speak HTTP to it over TCP on loopback, and read the reply to its end. They must pass on the
unrefactored server, each named for what it pins:

1. a last user message containing `CALL {"name":"n","args":{"k":1}}` is answered with a tool call `n` with
   those arguments, id `fake-call`;
2. a last user message containing `SPAWN do it` is answered with a `task` tool call whose task is `do it`,
   id `fake-task`;
3. any other message is answered with the content `ok` and finish reason `stop`;
4. a last user message containing `SLOW`, and a conversation whose first user message contains `SPAWN` and
   whose last message has role `tool`, are each answered with `chunk-0` to `chunk-7` (run the two
   concurrently; about 7 s);
5. a body that is not JSON gets `400`, and `shutdown()` then fails with a message containing
   `connection: invalid completion JSON`;
6. a request that is not `POST .../chat/completions` gets `404`.

Pins for the order and role rules, which the six above leave open:

7. a last user message `SPAWN do it CALL {"name":"n"}` gets the `task` call whose task is the whole text
   after `SPAWN `;
8. the first slow case of item 4 uses `SLOW SPAWN do it` (slow wins over spawn), and the second uses the
   messages user `SPAWN x`, user `neutral`, tool (the first user message counts, not the latest);
9. messages user `CALL {"name":"n"}`, tool are answered `ok` (only a final user message asks for a call).

Item 6 tries a wrong method and a wrong path separately and `shutdown()` succeeds. Item 5 uses its own
server, a matching path and a correct `Content-Length`, and reads to end of stream before `shutdown()`.
Parse the SSE `data:` frames: tool calls are in `delta.tool_calls[0]` (`function.arguments` is JSON text,
the task is `tasks[0].task`), and the finish reason (`tool_calls` or `stop`) is its own frame before
`[DONE]`. Literals in the expected values, not helpers of the server.

## 3. `tests/omp_smoke/fake_model.rs`

Moved from `tests/omp_smoke.rs`: `MODEL_ENTRY`, `write_models`, `RequestRecord`, `FakeServer` and its
methods, the server loop, HTTP reading, `record_request`, `content_text`, the reply selection and the SSE
senders. Visibility is `pub(crate)` only for what the root or `replies.rs` uses.

Two redesigns, behavior unchanged:

- **One place words a failed connection.** `fn connection_failure(result: Result<Result<()>, JoinError>)
  -> Option<String>`: `connection: {error}` for an error, `connection task: {error}` for a join error that
  is not a cancellation, otherwise `None`. Both the accept loop and the drain after `abort_all` use it.
  (Nothing is cancelled before `abort_all`.)
- **Choosing a reply is separate from writing it.** `enum Reply` with the slow stream, a tool call (name,
  arguments, call id) and the plain `ok`; `fn reply_for(&RequestRecord) -> Reply` decides, in today's order:
  slow, spawn, call, ok. The two slow cases are named predicates. The current
  `!record.tool_messages.is_empty()` clause is dropped: a last message of role `tool` is already in
  `tool_messages`. `write_completion` writes the header and then the chosen reply.

## 4. `tests/omp_smoke.rs`

Keeps the scenarios, their assertions, the receipt helpers and the three ignored tests. Split
`native_message_case` into its two phases: sending to the busy OMP and checking it is queued (returns the
message id; it takes `&mut` the sender client and the home), and checking the native receipt, the exact
envelope and no interjection. `native_message_case` keeps the admin and sender clients alive across both,
and keeps the initial wait for the SLOW request. Every assertion and message stays; `content_text` is
`pub(crate)` for the root.

## 5. Out of scope

Other tests' fake servers, `tests/common`, `extension/omp.ts`, renaming tests, changing timeouts or reply
bytes.

## 6. Acceptance

1. §2 tests pass on the old server (developer shows the run before the refactor) and after it.
2. `cargo test --test omp_smoke`, `cargo test --test omp_smoke -- --ignored`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
3. No file over 1,000 lines. `cs check` on the three files reports no finding.
4. Architect: `scripts/codescene-count.sh` compare from `origin/develop` shows no added finding.
5. Tester, scratch copy: mutants of `reply_for` (each case removed, spawn and call order swapped), of each
   slow predicate, and of `connection_failure` (return `None` for `Ok(Err(_))`; the join-error arm is
   unobservable from the pins). All mutants are isolated: they run with the non-ignored pins. Each surviving
   one is named.

## 7. Claims

| claim | file:line or test | verified how |
| --- | --- | --- |
| reply order is slow, spawn, call, ok | `tests/omp_smoke.rs:342-409` | read |
| `tool_messages` holds every message of role `tool` | `tests/omp_smoke.rs:250-296` | read |
| the four findings and their lines | `cs check tests/omp_smoke.rs` | probed |
| a subdirectory without `main.rs` adds no test crate | Cargo auto-discovery; `tests/status_layout.rs:1` uses the `#[path]` form | read |
| nothing outside docs names the file | `rg omp_smoke` outside `docs/specs` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, openai-codex/gpt-6.1-terra.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the six pins would not catch a swapped spawn/call order, the latest-user variant of the follow-up rule, or a call taken from an earlier user message | pins 7-9 added |
| Draft review | consultant | the receipt split could drop the clients before the receipt | clients stay in the caller |
| Implementation | developer, architect | the split raised duplication findings in the root and the pins, and left a Bumpy Road in the server loop (engineering fixes: one fixture owner, one place records a client result) | fixed before the tester pass |
| Implementation | developer, architect | a String Heavy finding on the pins' helpers; it now returns the decoded call (cs-driven, and clearer: each pin compares one literal) | architect edit, checked by the tester |

Tester pass and architect review: no other problem. All mutants killed, including three on the tool-call
fields; the cancelled join-error arm is unobservable from the pins. CodeScene from `origin/develop`: no
added finding (97 to 92).
