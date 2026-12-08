# Spec 3j30: pin the Codex app-server frame bounds

## 0. Status

DRAFT. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j30-2026-12-08`. Developer plan file: `target/scratch/3j30/plan.md`. Developer: senior (a test fixture extension plus two tests on a trust boundary). Owner decision (2026-12-08, direct): add a pin for the gap recorded in `docs/verification-debt.md` for `receive` in `src/codex/rpc.rs`.

**Scope (may be edited):** `tests/common/fake_codex.rs`, `tests/codex/delivery.rs`, `docs/verification-debt.md` (remove the closed row, architect at acceptance).
**Does not touch:** `src/`, any other test, `Cargo.toml`.

## 1. Why

`receive` in `src/codex/rpc.rs` bounds what an app-server (a process the confined harness can influence) may make the daemon buffer: a single frame longer than `MAX_FRAME` (16 MiB) bails `oversized WebSocket frame`, and a fragmented message whose parts sum above `MAX_FRAME` bails `oversized WebSocket message`. Both are trust-boundary size bounds (Coding Standards rule 26) and no test fails when either is removed (tester mutant M2 of spec 3j28, ledger row). The fix is a pin, not a code change.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `receive` reads the frame header, bails if `length > MAX_FRAME` before `fill(offset + length)`, and in the text/continuation arm bails if the accumulated `message.len() > MAX_FRAME`; a reply that is valid JSON padded with trailing spaces parses. | `src/codex/rpc.rs:241-285` | read |
| Without the bounds a padded reply would be read to the end and accepted, so the bound is observable as a difference in outcome: with it the call fails and the message is held with reason `app_server_down`; without it the call succeeds and the message is delivered. | `src/codex.rs` poller (`app_server_down` is set when a call fails), `tests/codex/delivery.rs:134-160` | read |
| `FakeCodex::serve` answers each request with a `thread/status/changed` notification then the response via `write_message` (one unfragmented frame). | `tests/common/fake_codex.rs:128-158, 250-264` | read |

The architect re-checks every row at lock time.

## 3. Target shape

`tests/common/fake_codex.rs`: one new public method `FakeCodex::oversize_replies(&self, shape: Oversize)` and a `pub enum Oversize { Frame, Fragments }`, stored in `State` and applied in `serve` to the response of `thread/loaded/list` only (every other method answers normally; the notification before the response is unchanged):

- `Frame`: the response JSON padded with trailing spaces so its single text frame is `16 MiB + 1` byte long (64-bit length form).
- `Fragments`: the same response padded to `18 MiB` and sent as a first text frame (fin clear) of `9 MiB` followed by a continuation frame (opcode 0, fin set) of the rest, so each frame is within `MAX_FRAME` and only the sum exceeds it.

The write helper gains the frame-header form it needs (a first-byte argument) rather than a second near-copy; `write_message` keeps its signature for the existing callers.

`tests/codex/delivery.rs`: two named tests, beside the dead-app-server tests, each with an idle `thread-1` and `auto_enter(true)` so an unbounded reader would deliver:

- `an_oversized_frame_makes_the_message_wait` (`Frame`),
- `a_fragmented_reply_over_the_bound_makes_the_message_wait` (`Fragments`).

Each sends one message, waits for hold reason `app_server_down` (`case.wait_reason`), and asserts `case.fake.turn_starts().len() == 0`. No `src/` change, no new dependency, no new `pub` outside the test fixture.

Order of side effects: the fake serves the padded reply to every `thread/loaded/list`, so the daemon never receives a valid thread list and the message stays pending; nothing persists beyond the test's temp daemon.

## 4. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j30-tester/`, bounded runs per AGENTS.md; `src/codex/rpc.rs` is mutated in the snapshot only (it does not re-exec the binary: isolated). Mutants: (a) delete the `length > MAX_FRAME` bail (the `Frame` test must fail); (b) delete the `message.len() > MAX_FRAME` bail (the `Fragments` test must fail); (c) raise `MAX_FRAME` to `32 MiB` (both fail); (d) lower it to `1 MiB` (ordinary replies still fit; expected to survive: equivalent for these pins, report it and whether an existing test would catch a too-small bound). Each test must pass on the unmutated tree. Also run each new test three times for flakiness. Name each survivor and classify it.

## 5. Order of work and acceptance

1. Write the two tests and the fixture extension; show each failing against mutants (a) and (b) in the scratch snapshot is the tester's job; the developer shows them passing on the real tree.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cs check` on the two test files (no new finding; `tests/common/fake_codex.rs` stays under 1,000 lines).
3. `git status --short` shows only the scoped files; scratch deleted.

## 6. Out of scope

A bound on the number of fragments or on time between fragments, `CALL_TIMEOUT`, any `src/` change, other frame opcodes (ping, close), the Discord and Slack websocket bounds.
