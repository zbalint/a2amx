# Spec 3j30: pin the Codex app-server frame bounds

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendment A1, section 9; review record, section 10). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j30-2026-12-08`. Developer plan file: `target/scratch/3j30/plan.md`. Developer: senior (a test fixture extension plus two tests on a trust boundary). Owner decision (2026-12-08, direct): add a pin for the gap recorded in `docs/verification-debt.md` for `receive` in `src/codex/rpc.rs`.

**Scope (may be edited):** `tests/common/fake_codex.rs`, `tests/codex/delivery.rs`, `docs/verification-debt.md` (the closed row, architect at acceptance).
**Does not touch:** `src/`, any other test, `Cargo.toml`.

## 1. Why

`receive` in `src/codex/rpc.rs` bounds what an app-server (a process the confined harness can influence) may make the daemon buffer: a single frame longer than `MAX_FRAME` (16 MiB) bails `oversized WebSocket frame`, and a fragmented message whose parts sum above `MAX_FRAME` bails `oversized WebSocket message`. Both are trust-boundary size bounds (Coding Standards rule 26) and no test fails when either is removed; a single oversized text frame trips both bounds, so a pin must isolate the frame bound with a non-data frame (tester mutant M2 of spec 3j28, ledger row). The fix is a pin, not a code change.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `receive` reads the frame header, bails if `length > MAX_FRAME` before `fill(offset + length)`, and in the text/continuation arm bails if the accumulated `message.len() > MAX_FRAME`; a reply that is valid JSON padded with trailing spaces parses. | `src/codex/rpc.rs:241-285` | read |
| Without the bounds a padded reply would be read to the end and accepted, so the bound is observable as a difference in outcome: with it the call fails and the message is held with reason `app_server_down`; without it the call succeeds and the message is delivered. | `src/codex.rs` poller (`app_server_down` is set when a call fails), `tests/codex/delivery.rs:134-160` | read |
| The link starts with reason `app_server_down` and a failed poll reconnects, counted by `FakeCodex::connections`. | `src/codex.rs:80, 316-319`, `tests/codex/delivery.rs:187-199` | read |
| `FakeCodex::serve` answers each request with a `thread/status/changed` notification then the response via `write_message` (one unfragmented frame). | `tests/common/fake_codex.rs:128-158, 250-264` | read |

The architect re-checks every row at lock time.

## 3. Target shape

Why the oracle is not "hold reason `app_server_down`": the link starts with that reason before any poll (`src/codex.rs:80`), so waiting for it proves nothing. Each failed poll drops the connection and reconnects (`src/codex.rs:316-319`), and the fake counts connections (`FakeCodex::connections`); a healthy link keeps its count (`idle_polls_keep_one_app_server_connection` compares against a recorded value). The discriminator is growth, not a level: record `before = connections()` right after `case.send()`, then `common::eventually(|| connections() >= before + 4)` (a healthy link makes at most one more connection during startup, so only repeated failed polls reach +4; about 2 s at the 500 ms poll), then the hold reason is `app_server_down` and `turn_starts()` is empty. Under a mutant the count stays flat after startup, `eventually` panics and the test fails. A single oversized text frame is also caught by the message-sum bound (`rpc.rs:270-274`), so the frame bound is isolated with a binary frame (opcode 0x2, ignored by `_ => {}` at `rpc.rs:282`); a ping is not used (the daemon would echo a 16 MiB pong and the fake could not parse it).

`tests/common/fake_codex.rs`:
- `write_message(&Value)` becomes a call to one raw writer `write_frame(stream, first_byte: u8, payload: &[u8])` (the length-form branches move into it unchanged); no second near-copy.
- `pub enum Oversize { Frame, Fragments, JustUnder }` and `FakeCodex::oversize_replies(&self, shape: Oversize)`, stored in `State` and applied in `serve` to the answer of `thread/loaded/list` only (other methods and the preceding notification unchanged):
  - `Frame`: first a binary frame (`0x82`) whose payload is `MAX_FRAME + 1` (16 MiB + 1) bytes, written whole, then the normal response.
  - `Fragments`: the response JSON followed by trailing spaces to a total of 16 MiB + 1 byte, sent as a text frame (`0x01`, fin clear) of 16 MiB - 1 bytes then a continuation (`0x80`) of the rest, so each frame is within the bound and only the sum exceeds it. The padding is appended to the serialized bytes, not inside the JSON value.
  - `JustUnder`: the response JSON padded with trailing spaces to exactly 16 MiB, one text frame (`0x81`).

`tests/codex/delivery.rs`: three named tests beside the dead-app-server tests, each with an idle `thread-1` and `auto_enter(true)`:
- `an_oversized_frame_makes_the_message_wait` (`Frame`) and `a_fragmented_reply_over_the_bound_makes_the_message_wait` (`Fragments`): send one message, `eventually(connections() >= before + 4)`, assert hold reason `app_server_down` and `turn_starts().len() == 0`.
- `a_reply_exactly_at_the_bound_is_accepted` (`JustUnder`): the message reaches state `submitted`, then `before = connections()` is unchanged after 2 s, as `idle_polls_keep_one_app_server_connection` does (the positive control: it pins `>` against `>=` at `rpc.rs:263`/`272` and a bound lowered below 16 MiB).

No `src/` change, no new dependency, no `pub` outside the test fixture. Cost: the daemon reads the full padded reply on every poll for the two failing shapes (about 16 MiB for a few seconds); no flakiness source beyond debug-build read time, far inside the 10 s `CALL_TIMEOUT`.

Order of side effects: the fake serves the padded reply to every `thread/loaded/list`, so the daemon never receives a valid thread list in the failing shapes and the message stays pending; nothing persists beyond the test's temp daemon.

## 4. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j30-tester/`, bounded runs per AGENTS.md; `src/codex/rpc.rs` is mutated in the snapshot only (isolated). Mutants: (a) delete the `length > MAX_FRAME` bail (`Frame` must fail; the daemon reads 16 MiB, ignores it and delivers); (b) delete the `message.len() > MAX_FRAME` bail (`Fragments` must fail); (c) `MAX_FRAME` to 32 MiB (both fail); (d) `MAX_FRAME` to 1 MiB (`JustUnder` must fail); (e) `>` to `>=` at `rpc.rs:263` and at `:272` (`JustUnder` must fail for the second; for the first a 16 MiB single frame is not sent by any shape, so report it as a survivor and classify it: a gap unless the architect adds a shape). Each new test passes on the unmutated tree and three repeated runs each. Name each survivor and classify it (equivalent, unobservable, no seam, gap).

## 5. Order of work and acceptance

1. Write the two tests and the fixture extension; show each failing against mutants (a) and (b) in the scratch snapshot is the tester's job; the developer shows them passing on the real tree.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cs check` on the two test files (no new finding; `tests/common/fake_codex.rs` stays under 1,000 lines).
3. `git status --short` shows only the scoped files; scratch deleted.

## 6. Out of scope

A bound on the number of fragments or on time between fragments, `CALL_TIMEOUT`, any `src/` change, other frame opcodes (ping, close; the binary opcode is only the probe of section 3), the Discord and Slack websocket bounds.

## 8. Pre-lock review record

Consultant (Claude, pre-lock): 6 findings, all absorbed: (1) the oracle `app_server_down` is the initial link state, so the tests would pass under every mutant: connection count discriminator; (2) a single oversized text frame trips both bounds: binary frame probe; (3) `Fragments` shape and cost: first frame 16 MiB - 1; (4) `write_message(&Value)` cannot pad outside the JSON: one raw `write_frame`; (5) mutant (d) is a gap, not equivalent: `JustUnder` positive control and the `>=` mutants; (6) the ledger row text. The architect re-checks the claims table rows against the code at lock time.

## 9. Amendments

A1 (architect, after the developer's BLOCKED): the claims in section 3 that a healthy link holds `connections() == 1` and that the level `>= 3` discriminates are false: `launch.rs:195` (`wait_until_ready`) connects during startup, so a healthy session already shows 3 connections (probed by the developer: `left: 3, right: 1`; `idle_polls_keep_one_app_server_connection` correspondingly compares against a recorded `before`). Section 3 now uses growth over a recorded baseline (`before + 4` for the failing shapes, an unchanged count after 2 s for the positive control). The consultant's report had inferred the level from that test and had not read `launch.rs`.

## 10. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (senior) Gemini 4 Hydrogen (Medium) as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 (A1).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The oracle (hold reason `app_server_down`) is the link's initial state, so the pins would pass under every mutant | connection-count discriminator | engineering |
| Draft review | consultant | One oversized text frame trips both bounds; the `Frame` shape could not kill the frame-bound mutant | binary-frame probe | engineering |
| Draft review | consultant | Raw writer needed for padding; mutant (d) misclassified as equivalent; missing positive control | `write_frame`, `JustUnder` shape, `>=` mutants | engineering |
| Implementation | developer | BLOCKED: the level oracle `connections() >= 3` / `== 1` is false (startup already makes 3 connections; `launch.rs:195`); the architect's spec and the consultant's inference from an existing test had not read `launch.rs` | amendment A1: growth over a recorded baseline | engineering |
| Tester pass | tester | Section 4 (e) claimed the first `>=` mutant would survive, but `JustUnder` is a single 16 MiB frame and kills both | corrected by message; both killed | engineering |
| Tester pass | tester | The fixture's `MAX_FRAME` is an independent 16 MiB literal: changing both it and `src/` together would pass every test (the absolute value is not pinned) | accepted: the fixture states the contract value; no ledger row | engineering |
| Tester pass | tester | A shared `CARGO_TARGET_DIR` can leave a mutant's binary uplifted in `target/debug/a2amx` | the tester rebuilt it from the checkout; noted for later mutation assignments | engineering |

Tester pass: six mutants (a to e2), all killed, none surviving; the ledger row for the `receive` frame bounds is closed. Architect: suite 1985 passed, 3 ignored; `fake_codex.rs` cs 9.53 to 9.68 (the remaining `serve` finding predates the change), `delivery.rs` 10.00.
