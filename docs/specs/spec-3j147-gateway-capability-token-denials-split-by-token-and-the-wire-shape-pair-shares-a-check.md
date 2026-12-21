# Spec 3j147: the gateway-capability token-denial test splits by token and the two wire-shape tests share one check

## 0. Status

LOCKED. Context `a2amx-gateway-capability-3j147-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `3370fd2`. Scan baseline: `target/scratch/cand-3j146` (303 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/human_inbound/gateway_capability.rs` only. Does not touch: any other file.

Public test seams, unchanged: the daemon over `Client` with the admin and a session token (`HumanInbound`, `RedeemLeaseCode`, `IssueLeaseCode`, `GatewayAgents`, `HumanOutboundNext`, `HumanOutboundDone`, `BotInbound`), and the serde shape of `Request`. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j146/findings.tsv`, `tests/human_inbound/gateway_capability.rs`: `:118` Large Method (107 lines, `admin_and_session_tokens_cannot_speak_as_the_human`), `:298` and `:316` Code Duplication (`human_inbound_wire_shape_is_stable`, `bot_inbound_wire_shape_is_stable`).

The `:118` test pins two behaviors on one daemon: what the admin token may not send, and what a session token may not send. Together they make 13 sends (admin 6, session 7) through 7 `assert_eq!(error_message(client.request(request).await.unwrap()), "<text>")` sites (admin 2 singles and one in a loop of four requests; session 3 singles and one in a loop of four), the two loops differing only in the `to` fields. The two wire-shape tests are the same five steps (serialize, compare with a literal, deserialize, compare) over two requests.

Target shape (two private helpers, both local to the file, the first with 7 call sites over 13 sends in two tests plus the same inline chain in the gateway test's loop at `:81-85`, the second with 2):
- `async fn assert_denied(client: &mut Client, request: Request, message: &str)`: `assert_eq!(error_message(client.request(request).await.unwrap()), message)`. The identical inline chain in the loop of `gateway_can_only_send_human_inbound_and_keeps_connection_usable` (`:81-85`) uses it too (an eighth call site, same behavior); no other line of that test changes.
- `fn assert_wire_roundtrip(request: Request, json: serde_json::Value)`: `assert_eq!(serde_json::to_value(&request).unwrap(), json); assert_eq!(serde_json::from_value::<Request>(json).unwrap(), request);`. It deserializes the literal, where the old tests deserialized their own serialized output: equal once the first assert passes, and it pins the reader against the literal.
- The old test's implicit pin that a connection survives a denial (`src/daemon/serve.rs:203-215` replies with `Error` and continues) is kept inside each new test, which sends six or seven requests in a row on one connection.
- The `:118` test becomes `admin_token_cannot_speak_as_the_human` (a `common::start_daemon`, the admin client, the six admin requests with `"not permitted for this token"`) and `session_token_cannot_speak_as_the_human` (a `common::start_daemon`, the admin client, `common::new_agent` named `agent-session`, a session client, the seven session requests with `"not permitted for a session token"`), each shutting its daemon down. The requests, their fields and the messages are unchanged; the two four-request loops stay loops over the same literals.
- The two wire-shape tests stay as two named tests, each now building its request and literal and calling `assert_wire_roundtrip`.

Tag: `engineering` (one behavior per test; one named check instead of eleven and two repeated blocks). If the duplication rows survive, record why (the two tests differ in the request and the literal only).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `:118` 107 lines, `:298`, `:316` | `findings.tsv` | probed |
| The `:118` test has 7 assert sites over 13 sends: admin 2 singles (`:121`, `:133`) plus a loop of four (`:157`), session 3 singles (`:171`, `:183`, `:194`) plus a loop of four (`:218`) | `gateway_capability.rs:118-224` | probed by the consultant |
| `error_message` is the file's assertion on `Response::Error` | `tests/common/mod.rs:189` | read |
| Nothing else names the old test except historical specs (`docs/specs/spec-3di-human-bound-messages.md:39,87`), which need no edit | `rg` | probed |

## 3. Out of scope

Other tests in the file, other files, any text or request change.

## 4. Acceptance

- `cargo test --test human_inbound -- --list | tail -1`: 54 after (53 plus one); the old name gone, the two new names present; `cargo test --test human_inbound` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions.
- Whole-tree scan: `:118` Large Method gone; no row added. The two duplication rows (`:298`, `:316`) are expected to survive: the tests share the helper and differ only in the request variant and its literal, which is the data under test; a parameterized test would merge two wire contracts under one name. The architect records them as false-positive candidate rows.
- Mutation pass (tester, scratch snapshot, classify every survivor): each expected text changed by one character (killed); each request in the two loops replaced by another request (observe); product side, isolated (none touches a re-exec path), "killed by the test of that token; other tests may also kill": `src/daemon/trust.rs` `request_permitted` with `Role::Admin` added to the Gateway arm (admin test), with `Role::Session(_)` added to the Gateway arm (session test), with `Role::Session(_)` added to the AdminOnly arm (session test, through `IssueLeaseCode`); `IssueLeaseCode` moved to AdminOrSession (session test only); the `continue` at `src/daemon/serve.rs:213` changed to `return Ok(())` (both tests); in `src/wire.rs`, a serde rename of a `HumanInbound` or `BotInbound` field (the `to_value` assert of the helper) and `#[serde(skip_deserializing)]` on `HumanInbound.body` (only the `from_value` assert). Dropping `Role::Session(_)` from the AdminOrSession arm is expected to survive in this file (no test here sends an AdminOrSession request).
- Developer evidence: formatted non-blank line counts of the two new tests before and after, and the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Claims wrong: the draft said "eleven" assert sites and "four admin single/loop sends"; the file has 7 sites over 13 sends (admin 2 singles and a loop, session 3 singles and a loop) | Counts corrected from a probe |
| Draft review | consultant | Mutation plan mispredicted: a mutant on the test helper is a test change, so no product mutant "kills" it; the trust-table kills were attributed to the wrong tests; the draft lost the old test's implicit pin that a denial leaves the connection open | Plan names a product mutant per helper assert (serde rename for `to_value`, `skip_deserializing` for `from_value`), the exact trust-table sites, and the `serve.rs:213` mutant; the spec states where the connection pin now lives |
| Draft review | consultant | The identical inline chain in the gateway test's loop would sit beside a helper that does the same | The loop at `:81-85` adopts `assert_denied` (an eighth call site) |
| Tester pass | tester (gpt-5.6-luna) | Several scripted attempts had no real delta or targeted the wrong path (all excluded and rerun); the checksum files were deleted with the scratch directory after the in-run comparison passed (recomputed after cleanup: unchanged) | Disclosed by the tester |

Times: not measured for this spec.

Mutants (tester, 28 authoritative, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, checksum unchanged): 17 killed. Product kills: `Role::Admin` added to the Gateway arm (admin test), `Role::Session(_)` added to the Gateway arm and to the AdminOnly arm (session test), `IssueLeaseCode` moved to AdminOrSession (session test), the `serve.rs` denial `continue` changed to `return` (both tests), a serde rename of `HumanInbound.body` (the `to_value` assert) and `skip_deserializing` on it (the `from_value` assert). Survivors: eight loop-request substitutions (unobservable: replacing a denied request by another denied request changes the test input, not the product; the per-request product pins are the trust-table kills above), the two single-half helper mutants (unobservable: test-only; each half has its own product kill above), and `Role::Session(_)` dropped from the AdminOrSession arm (gap in this file: no test here sends an AdminOrSession request with a session token; the consultant read other files as killing it, not verified: ledger row).

CodeScene: 303 to 302; the `:118` Large Method row cleared, none added. The two Code Duplication rows (now the two wire-shape tests) remain, as the spec expected, and are recorded as false-positive candidate row 27. `engineering`: one behavior per test (the admin and the session token), 107 lines replaced by 37 and 59, and 7 repeated assert sites plus the gateway test's loop use one named check; the wire pair shares one two-assert helper. Design read: both helpers are local, with 8 and 2 call sites, and the helper deserializes the literal rather than its own output.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
