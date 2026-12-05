# Spec 3j3: a message to `human:owner` is accepted while the owner is present, with a warning in the reply

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop` (HEAD `b239ab8` or later). Context: `a2amx-slack-bots`.
Developer: junior (a removed refusal, one new reply field, tests converted).

**Scope (may be edited):**
- `src/daemon/admission.rs` (`send_to_human`, `owner_present_message`), `src/wire.rs` (`Response::Accepted` gains `owner_present`), `src/mcp.rs` (the `send_message` result, the tool description), `src/messaging.rs` (`code::OWNER_PRESENT` removed);
- tests: `tests/presence/owner_presence.rs` (the three refusal tests become warning tests), `tests/presence/remote_status.rs` (the test at line 230 is renamed, see section 3.8), `tests/mcp/tools_and_messages.rs` (the description pin and a result pin), `tests/wire/visibility.rs` (the wire pin for the new field), and every test file whose exhaustive `Response::Accepted { .. }` literal or `HumanOutboundMessage` literal stops compiling when the field is added: known today `tests/attach_cli/list_and_messages.rs` (lines 279, 305, 320, 383), `tests/mcp/transport_retry.rs:106`, `tests/broker/main.rs:126`, `tests/wire/visibility.rs:5`, `tests/wire/messaging.rs:65`, `tests/human_inbound/inbound_admission.rs:423`, `tests/human_inbound/outbound.rs:77`; the developer greps `Accepted {` without `..` in `tests/` and lists any other file it edits for this reason;
- docs: `docs/remote-messaging.md` (lines 12-21), `docs/using-with-agents.md` (lines 29-32), `docs/architecture.md` (the error-code list at line 527), `docs/backlog.md` (a row, added by the architect).

**Does not touch:** `src/daemon.rs` (`owner_cause` and the away notice stay as they are), `src/daemon/views.rs` (the `owner` field of `list_agents` stays), `src/gateway.rs`, `src/relay.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (the architect adds lines), `.semgrep/`, `scripts/`.
Public test seams: `a2amx::client::Client` against a real daemon (`tests/presence`), the MCP server through its stdio tool calls (`tests/mcp`).

## 1. Why

Owner decision (2026-12-05, chat, after the Slack bot live test): an agent must be able to send `human:owner` a message while the owner is attached to its session. The refusal (`owner_present`, specs 3dp and 3ef) existed so that a message does not reach the phone while the owner sits at the computer. The owner now prefers the message to go through, with the sending agent told: the warning reaches the agent in the tool response, so the agent knows the owner may already be reading its terminal.

**Breaking change to the public interface** (the error code `owner_present` and the `send_message` refusal are removed; the reply gains a field). While the major version is 0 this raises the minor version at the next release.

Alternatives rejected: keeping the refusal behind a config switch (the owner asked to remove the guard; a switch is a second policy to document and test); a warning in the owner's terminal (the owner asked for the tool response; the daemon already shows presence in `a2amx list`); a new success status string instead of a field (every caller reads `status: "accepted"` today).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `send_to_human` runs, in order: `remote_ineligible(.., ToHuman)`, then `owner_cause(sender_id, now)` and a `failed(code::OWNER_PRESENT, ..)` return, then builds the `NewMessage`, then `insert_message_rate_limited` with the sender window and the `human:out` window, then returns `Response::Accepted`. | `src/daemon/admission.rs:53-100` | read |
| `owner_present_message(cause, away_secs)` returns one sentence per `PresenceCause::{Attached, Grace}`, each telling the sender to write in the terminal. | `src/daemon/admission.rs:33-43` | read |
| `Response::Accepted { id, recipient_hold, recipient_quota }`; the two optional fields are `#[serde(default, skip_serializing_if = "Option::is_none")]`. Three constructors: `send_to_human`, `agent_accepted`, `remote_inbound`. | `src/wire.rs:350-356`, `src/daemon/admission.rs:91,122,282` | read |
| The MCP `send_message` handler turns `Accepted` into `{"id", "status": "accepted"}` and copies `recipient_hold` and `recipient_quota` when present. | `src/mcp.rs:398-411` | read |
| The tool description ends with "Sending to human:owner is refused with owner_present while the owner is attached to your session." | `src/mcp.rs:661` | read |
| `code::OWNER_PRESENT` is used only in `send_to_human` (src) and in `tests/presence/owner_presence.rs` lines 53, 179 and 257. | `rg -n 'OWNER_PRESENT' src tests` | probed |
| `owner_cause` is also read by `daemon/views.rs:114` for the `owner` field; presence is per sending session. | `src/daemon.rs:160-173`, `src/daemon/views.rs:114` | read |
| The queued-message delivery path (`next_eligible_human`) checks remote eligibility, not presence. | `src/daemon/admission.rs:318-340` | read |

Not yet verified: the exact test bodies in `tests/presence/owner_presence.rs` and the description pin in `tests/mcp/tools_and_messages.rs` (read at implementation; the developer reports the names it changed).

## 3. Behaviour

1. `send_to_human` no longer returns a failure for presence. Order stays: validation (in `send_message`), remote eligibility, build the message, rate-limit and store. A rejected request leaves nothing stored, as today.
2. After the message is stored, if `owner_cause(sender_id, now)` is `Some((cause, away_secs))`, the `Accepted` reply carries `owner_present: Some(text)`. The presence check moves after the insert, so the warning describes the state at acceptance and a refused request never costs a presence lookup.
3. `Response::Accepted` gains `owner_present: Option<String>`, serialized like its two siblings (omitted when `None`). `agent_accepted` and `remote_inbound` set it to `None`.
4. The text (`owner_present_message`, reworded from a refusal into a warning):
   - Attached: `the owner is attached to this session in the terminal and may read this there; it was also queued for chat`
   - Grace: `the owner left this session less than {away_secs} seconds ago and may still be at the terminal; it was also queued for chat`
5. The MCP result for an accepted message to `human:owner` while the owner is present is `{"id": ..., "status": "accepted", "owner_present": "<text>"}`. A message with no presence has no `owner_present` key.
6. `code::OWNER_PRESENT` is removed; no other code path produces `owner_present`.
7. The tool description's last sentence becomes: `Sending to human:owner while the owner is attached to your session still succeeds, and the result carries an owner_present warning.`

8. Existing tests that change shape (read, consultant review): `interactive_presence_refuses_human_send_then_allows_it_after_grace` (`tests/presence/owner_presence.rs:4`) sends twice; the first send is now accepted and is the oldest pending message, so `HumanOutboundNext` returns it first (line 83 expects the second text). The test drains both messages in order, or asserts the first. `remote_ineligible_refusal_precedes_owner_presence` (`tests/presence/remote_status.rs:230`) still passes with `NOT_PERMITTED` but its name describes an order that no longer exists; rename it for what it pins (an ineligible sender is refused during presence). The `HumanOutboundMessage` literal at `tests/presence/owner_presence.rs:87` is edited only if 3j4's field lands first; 3j3 does not add that field.
9. Wire pin: `tests/wire/visibility.rs` gets a row for `Accepted` with `owner_present: Some(..)` (serialized) and the `None` case (key omitted).

## 4. Out of scope

Holding the message until the owner leaves; changing the away notice; changing `list_agents`; a presence warning for inbound messages; the Discord or Slack side (the gateway forwards the message as before).

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass with no warnings.
- Pins (written first, shown failing, then passing), each named for the behaviour: interactive presence still stores the message and the reply carries the Attached text; grace presence carries the Grace text with the `away_secs`; no presence has `owner_present` absent; a viewer-only session has it absent; the MCP result key and the description sentence; a rate-limited send during presence carries no warning (it is a failure).
- `rg -n 'OWNER_PRESENT|owner_present' src` shows only the wire field, its `None` initializers in `agent_accepted` and `remote_inbound`, the text function, the MCP key and the tool description; `rg -n 'refuses an agent' docs` shows nothing.
- `git status --short` lists only the files in scope.

## 6. Post-implementation checks

Mutants for the tester: drop the `Some` assignment; swap Attached and Grace texts; set the field on the failure path; set it on `agent_accepted`; compute presence before the rate limit and assert the order is unobservable. What the spec does not say: the warning is a string, not a code, and an agent should treat it as advisory.

## Amendment 1 (developer BLOCKED on scope, 2026-12-05)

The scope entry `src/daemon/admission.rs (send_to_human, owner_present_message)` names the whole file as editable; the parenthesis lists the main functions, not a limit. Section 3.3 also edits `agent_accepted` (the `Accepted` constructor at line 122) and `remote_inbound` (line 282) to set `owner_present: None`, and any other exhaustive `Response::Accepted { .. }` constructor or pattern in `src/` that stops compiling. Edits to other functions in that file are not allowed. No acceptance criterion changes.

## Amendment 2 (developer question on the docs grep, 2026-12-05)

The section 5 grep `rg -n 'refuses an agent' docs` matches locked specs (this spec's own command literal and `spec-3dq-viewer-mode.md`), which stay unedited. The criterion is `rg -n 'refuses an agent' docs --glob '!docs/specs/**'` and it must print nothing. The same exclusion applies to any other grep over `docs` in section 5.

## Review record

Models: architect Claude Sonnet 5.5; consultant, harness claude (its model is not stated in its reports; consulted for specs 3j3 to 3j5 together); junior developer, planning and working openai-codex/gpt-5.6-luna with the OMP Advisor (model not exposed); tester, planning, working and advisor opencode-go/deepseek-v4.1-flash (OMP advisor automatic). BLOCKED/amend cycles: 2 (Amendments 1 and 2).

| Found at | By (model) | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | scope omitted seven test files with exhaustive `Response::Accepted` literals (compile break) and the `HumanOutboundMessage` literals | scope list extended, grep rule added (engineering) |
| draft review | consultant | no wire pin for the new field; the interactive presence test changes shape (queue order); the first acceptance grep could not hold; one test name described a removed order | pins and wording added, test renamed |
| implementation | junior developer | BLOCKED: scope named two functions in `admission.rs` but section 3.3 edits two others | Amendment 1 (architect miss: the scope line read as a limit) |
| implementation | junior developer | acceptance grep `rg 'refuses an agent' docs` matches locked specs, which stay unedited | Amendment 2, grep excludes `docs/specs/**` (architect miss: the grep was not run against the tree before locking) |
| tester pass | tester | survivor M15: hardcoding the Grace text to 30 seconds passes every test (the only Grace case uses 30) | gap closed: `grace_presence_warning_uses_configured_away_window` with a 5 second window, shown red on the mutant |
| tester pass | tester | survivor M5 (presence lookup before the rate limit) has no observable difference without a hook between insert and lookup | no seam, recorded in `docs/verification-debt.md` |
| tester pass | tester | survivor M11 (no `serde(default)` on an `Option`) | equivalent: serde already reads a missing `Option` as `None` |
| architect review | architect | spot-check mutants (always the Grace text, a mistyped MCP key) | both killed by the converted tests; no finding |

Engineering versus cs-driven: all changes are `engineering`; none was made to satisfy CodeScene. The red phase the developer reports is a compile failure on the missing field, not a behavioural failure; the tester did not reproduce it and the mutation kills stand in for it.
