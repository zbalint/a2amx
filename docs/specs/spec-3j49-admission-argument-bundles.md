# Spec 3j49: message admission takes its message and its speaker as values

## 0. Status

LOCKED. Context id `a2amx-admission-args-3j49-2026-12-10`. Location: main checkout, branch `develop`, from the commit that
holds this spec (base `85c58fd`, tree `66b888c1c2e2449f7bf74e7db7f4e6d49a431230`).

Scope (edit): `src/daemon/admission.rs`. Does not touch: any other `src/` file (`serve.rs` keeps calling `human_inbound`,
`bot_inbound` and `send_message` with the same arguments), any test, `docs/`, `AGENTS.md`, `Cargo.toml`, `.codescene/`.
Public seam: the daemon's control requests `SendMessage`, `HumanInbound` and `BotInbound`, exercised by the existing
`tests/human_inbound/*` suites and `tests/gateway_bots.rs`; no new test seam. This is a behaviour-preserving refactor of a message-delivery path.

## 1. Why

The CodeScene series closes whole-tree findings one design at a time. `src/daemon/admission.rs` has two
`Excess Number of Function Arguments` findings (baseline report at `85c58fd`, rows `src/daemon/admission.rs` line 61 and line 271, both
`Arguments = 5` counting `self`):

- `send_to_human(&self, sender, bot, subject, body)`: `subject` and `body` already travel together in the module's own
  `Outgoing { to, subject, body }`, which `send_message` takes apart one step before calling it. `bot` is derived from
  `Outgoing.to` by the caller (`parse_bot_address`), so the caller hands the callee a value the callee can read itself.
- `remote_inbound(&self, to, sender, body, windows)`: `sender` and `windows` both follow from who is speaking. The
  caller (`human_inbound`: the owner; `bot_inbound`: bot `name`) picks the sender address and the rate windows that
  bound that speaker, then hands both over as two loose arguments next to the message (`to`, `body`).

Both functions are on the message-delivery path, so the change is a pure move of data into named values: no check, no
rate-limit window, no stored field and no response changes, and no order of validation, authorization or side effects
changes (section 4). A senior would pass the message to `send_to_human` as the value it already is, and name the speaker (address and
limits) that `remote_inbound` is handed, instead of a longer parameter list. The `Speaker` is partly finding-driven
(tag `cs-driven`, neutral to slightly clearer); if its lifetimes fight the implementation the developer reports it and
the finding is recorded as accepted debt instead.

Alternatives rejected: a `RemoteInbound { to, sender, body }` carrier (the message was never the clump, it only carries
values past the counter; the consultant's design attack); a `RemoteSender` enum that derives address and windows inside
`remote_inbound` (the right domain split, and it needs no signature change: `remote_inbound` could own the key strings
and borrow them as `bot_inbound` does today; rejected because the window count differs by speaker, so it needs a `Vec`
or two match arms, and `human_inbound` would shrink to a one-line pass-through while `serve.rs` stays out of scope); a `RateWindow` struct for the `(&str, u32, Duration, &'static str)` tuples (touches five more sites
and the loop in `insert_message_rate_limited`, a separate decision, listed as a follow-up); a `HumanBound` reuse (that
struct is the outbound-queue row, a different concept); keeping `bot: Option<&str>` as an argument next to `Outgoing`
(four arguments, under the threshold, but the borrow of `outgoing.to` by `bot` conflicts with moving `outgoing`, so the
bot name would have to be cloned or the struct taken apart again).

## 2. `send_to_human` takes the `Outgoing`

Change `send_to_human` (`admission.rs:61`) to
`async fn send_to_human(&self, sender: &Session, outgoing: Outgoing) -> Response`. Its first statement is
`let Outgoing { to, subject, body } = outgoing;` followed by `let bot = messaging::parse_bot_address(&to);` (`bot`
borrows `to`, which lives to the end of the function; `subject` and `body` are moved into `NewMessage` as today, `to`
is not otherwise used). Every later use of `bot` is unchanged (`bot.is_some()`, `bot.map_or_else(...)`, the accepted
response).

In `send_message` (`admission.rs:163-181`) keep `let Outgoing { to, subject, body } = outgoing;` as the source of the
validation and of the agent path, and replace the two human arms (`:175-180`) by one
`if to == messaging::HUMAN_SESSION || messaging::parse_bot_address(&to).is_some() { return self.send_to_human(&sender, Outgoing { to, subject, body }).await; }`.
The agent path below keeps using `to`, `subject` and `body`; it is reached only when the condition is false, so nothing
was moved. The dispatch rule (human address or valid bot address) is stated in that condition; `send_to_human` is private and has
exactly this one caller, so it needs no re-check of `to` (add one line in a comment saying the caller has checked it).

## 3. `remote_inbound` takes the speaker

Add a private struct in `admission.rs`:

```rust
struct Speaker<'a> {
    address: &'a str,
    windows: &'a [(&'a str, u32, Duration, &'static str)],
}
```

`address` is the stored sender (`sender_session` and `sender_address`, today the `sender` argument); `windows` is today's
`windows` argument. A `Speaker` is who is talking to an agent and the limits that bound them.
`remote_inbound(&self, to: String, body: String, speaker: &Speaker<'_>)` (four arguments with `self`). The body starts
with the unchanged validation and uses `speaker.address` where it used `sender` and `speaker.windows` where it used
`windows`; nothing else changes. `human_inbound` builds
`Speaker { address: messaging::HUMAN_SESSION, windows: &windows }`; `bot_inbound` builds
`Speaker { address: &sender, windows: &windows }` (its existing locals). Keep the order of statements in both callers (bot
name validation first, then the key strings, then the windows).

## 4. Order of effects (unchanged, stated so it is checked)

`send_message`: session id from role, `validate_message(subject, body)`, sender lookup, human or bot dispatch (same
condition as today, evaluated once), agent routing, `NewMessage`, rate windows and insert. `send_to_human`: remote
eligibility (`remote_ineligible`, `Direction::ToHuman`), bot needs `RemoteMode::Both`, then build the message and insert
with the sender window and `human:out` window; only after a successful insert, and only for a send that is not to a bot,
the owner-presence read (`owner_cause`, `admission.rs:114-119`) fills `owner_present` in the response. `remote_inbound`: `validate_message(HUMAN_SUBJECT, body)`, body byte limit,
recipient lookup, `remote_ineligible(Direction::ToAgent)`, then insert. A rejected request leaves nothing stored and
touches no rate counter beyond what the code does today (`insert_message_rate_limited` is not changed).

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| `send_to_human` and `remote_inbound` have 5 arguments counting `self`; no other finding in the file | baseline report `findings.tsv`: `src/daemon/admission.rs` lines 61 and 271 only | probed (`codescene-count.sh scan`, grep of the report) |
| `send_to_human` has two callers (`admission.rs:176`, `:179`), `remote_inbound` two (`:243`, `:268`); no other caller in `src/` or `tests/` | `rg -n 'send_to_human\|remote_inbound' src tests` (test hits are test names only) | probed |
| `Outgoing` is private to the daemon (`pub(super)`), built only in `serve.rs:155`, destructured only in `send_message` | `rg -n Outgoing src tests` | probed |
| `parse_bot_address("human:owner")` is `None` (prefix `bot:` required), so the human arm cannot also match the bot arm | `messaging.rs:369` and `HUMAN_SESSION = "human:owner"` (`messaging.rs:13`) | read |
| The two human arms differ only in `bot` (`None` vs `Some(name)`) and `bot` is only used inside `send_to_human` | `admission.rs:61-123, 175-180` | read |
| `send_to_human` is private and has one dispatcher, so a `to` that is neither `human:owner` nor a bot address cannot reach it | `admission.rs:175-180` (the new condition is the only caller) | read |
| `serve.rs:168-169` calls `human_inbound(to, body)` and `bot_inbound(to, bot, body)` with unchanged signatures | `serve.rs` | read |
| Tests that pin the paths: `tests/human_inbound/{outbound,bot_inbound,bot_reply,inbound_admission,rate_limits,remote_mode,gateway_capability}.rs` (46 `#[tokio::test]` fns: `rg -c '#\\[tokio::test\\]' tests/human_inbound/*.rs`; the bot sender address is pinned in `tests/gateway_bots.rs:165`, outside that directory) | probed; the developer runs `cargo test --test human_inbound` first |

## 6. Out of scope

`RateWindow` struct and the `windows` tuple type; `serve.rs`; `insert_message_rate_limited`; any rate limit, response text or
error code; renaming `Outgoing`; the other findings in `src/daemon.rs`; tests (no test is added or edited: the change is
behaviour-preserving and the existing suite is the pin; a mutant that survives is a gap on a delivery path and goes to the
owner, not into the ledger, except the two known rows named in 7.4).

## 7. Acceptance

1. `cargo test --test human_inbound` and the full `cargo test` pass (judge: architect, fresh run under the memory guard).
2. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass; `git diff --check` clean; the diff touches
   only `src/daemon/admission.rs` (judge: `git diff --name-only`).
3. CodeScene checkpoint (judge: architect): `scripts/codescene-count.sh scan --out target/scratch/cand-3j49 --index`
   compared with the base report taken at `85c58fd` (`target/scratch/base-3j49`, 806 findings: src 47, tests 739,
   other 20) shows the two `src/daemon/admission.rs` `Excess Number of Function Arguments` rows gone and no added key in
   `src/`; `cs check src/daemon/admission.rs` prints no warning.
4. Mutation pass (tester, scratch snapshot, isolated mutants, none re-executes the `a2amx` binary; the mutated build runs
   the FULL `cargo test`, because the bot sender address is pinned in `tests/gateway_bots.rs`, outside
   `tests/human_inbound`): M1 `send_to_human` always `bot = None`; M2 `bot_inbound` builds its `Speaker` address as
   `HUMAN_SESSION`; M3 `human_inbound` builds a bot-prefixed address; M4 dispatch condition drops the bot arm (bot sends
   fall to the agent path); M5 dispatch condition drops the human arm; M6 `remote_inbound` looks up the recipient with
   `speaker.address` instead of `to`. Expected killers: M1 `bot_reply_from_both_session_queues_with_bot_to_and_no_owner_present`;
   M2 `tests/gateway_bots.rs:165`; M3 `gateway_inbound_is_stored_as_a_human_message_for_a_confined_session`; M4 the same
   bot reply test; M5 `enabled_agent_can_send_to_human_and_gateway_reports_outcome`; M6 any accepted inbound test. Each must
   be killed by a named test or reported SURVIVED with a class. Not in scope as new gaps: the two known no-seam ledger
   rows for this file (`bot_inbound` window durations, spec 3j2 M28 and M29; `send_to_human` presence read after the
   insert, spec 3j3 M5); a survivor outside them on this delivery path needs the owner's approval to stay open.
5. Order of effects (section 4) read against the diff (judge: consultant design read and architect).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer openai-codex/gpt-5.6-luna (OMP); tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0. Consultant reviews before lock: two (the second only on the
changed section 3).

| Found at | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | M2 (bot sender address) is pinned only in `tests/gateway_bots.rs`, outside the `tests/human_inbound` target the draft named; a mutation pass on that target alone would report a false gap on a delivery path | acceptance names the full `cargo test` and the killer | process |
| Draft review | consultant | `RemoteInbound { to, sender, body }` carried values past the counter; the message was never the clump | replaced by `Speaker { address, windows }` | cs-driven, neutral to slightly clearer |
| Draft review | consultant | spec cited neither ledger row for this file (`bot_inbound` window durations, `send_to_human` presence read) and left the presence read out of section 4 | both rows cited as out of scope; read stated in section 4 | process |
| Draft review | consultant | probe `rg -c 'fn '` gave 52, the claim said 46; M6 as worded did not compile after the change; section 1 cited findings.tsv lines for source lines | probe, M6 and wording fixed | engineering |
| Draft review 2 | consultant | the reason for rejecting a `RemoteSender` enum was false (it needs no `insert_message_rate_limited` signature change) | replaced by the real costs (window count differs by speaker, one-line pass-through) | engineering |
| Draft review 2 | consultant | stale wording: title and Why still said "message value", section 6 unqualified about ledger rows | fixed before lock | engineering |
| Architect review | architect | `Speaker` had no blank line before it and no comment saying why it exists | blank line and one doc line added | engineering |
| Architect review | architect | first `scan --index` after `git add -N` showed no change (an intent-to-add entry is not the file content) | file staged, rescanned | process |

Mutants: the tester killed M1 to M6 and its two own mutants (S1 `Speaker.windows` swapped between callers, S2 `Outgoing`
subject and body swapped); no survivor, no ledger row. Run bound: one `timeout 300` cannot cover the 834 s suite, so each
mutant ran as one guarded build and four guarded suite batches, each under the literal 300 s bound (tester FYI m_12551);
memguard killed one S2 build on swap growth, the rerun completed.

Fresh checks by the architect on the final tree: `cargo fmt --check`, `git diff --check`, `cargo clippy --all-targets --
-D warnings`, full `cargo test` exit 0. CodeScene checkpoint (`scan --index` against the baseline at 85c58fd, `cs` 1.0.58,
rules none): base tree 66b888c1c2e2449f7bf74e7db7f4e6d49a431230 806 findings (src 47, tests 739, other 20); candidate tree
023c6d1482547ef9b66a6aae191ddcc2116eb394 804 (src 45, tests 739, other 20). The only change is
`src/daemon/admission.rs` Excess Number of Function Arguments 2 -> 0; no added key.
