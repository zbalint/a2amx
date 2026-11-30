# Spec 3ie: the heartbeat per-peer pin does not depend on where the screen wraps

## 0. Status

LOCKED after consultant review m_10078 (all findings applied; no second review). Context `a2amx-3ie-heartbeat-pin-wrap`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. A tests-only fix of a test that fails in CI on every run since spec 3hx (`0c5c638`, five consecutive red `ci` runs, the latest on `c0935d9`) and passes locally.

Scope (may edit): `tests/daemon_cli/notice_pins.rs`, the test `heartbeat_body_includes_per_peer_fields_in_watch_order` and, only if it needs one, a small helper next to it.
Does not touch: any `src/` file, any other test, `.github/`.

## 1. Why

CI log of run 46295048526 (read): `notice_pins::heartbeat_body_includes_per_peer_fields_in_watch_order` panics at `tests/daemon_cli/notice_pins.rs:287` with the section `- dev (dev@runnervm3lb7s): busy for 2s, held: human_draft, last message 3s ago,1 queuedRun a2amx screen <peer> ...`. The assertion at `:287` is `dev_section.contains(", 1 queued")`. The test reads the daemon's heartbeat through `a2amx screen arch`, which prints terminal rows; it removes `\r` and `\n` to join the wrapped lines. A space that falls on a row boundary is not part of the screen text (the serialized row ends without trailing spaces), so the join gives `,1 queued` instead of `, 1 queued`. The rows are trimmed with `trim_end_matches(' ')` (`src/emulator.rs:111-126`) and `screen` joins them with `\n` and no wrap marker (`src/commands/sessions.rs:239`). At 80 columns the space after `ago,` is the last cell of the first row for `runnervm3lb7s` (index 79) and the first cell of the second row for `DESKTOP-AAVO022` (index 81), for any single-digit durations. Where a row ends depends on the length of the host name in `dev@<host>`, so the test passes on a machine whose host name wraps elsewhere (`DESKTOP-AAVO022` here) and fails on the CI runner (`runnervm3lb7s`). The test pins the content of the heartbeat body, not its wrapping, so it must not depend on the wrapping.

Rejected: lengthening the screen (the test cannot choose the width: detached `new` takes its size from the caller's terminal, and the test runs it with stdin null, which falls back to 80x24 (`src/commands/launch.rs:187`, `src/terminal.rs:10`); the pin should work at any width); changing the heartbeat text; a retry.

## 2. Change

One local helper `fn squash(text: &str) -> String { text.split_whitespace().collect() }` (in `notice_pins.rs`, next to the test), and the per-peer assertions compare `squash(&dev_section)` with `squash(needle)` where each needle stays a readable literal: `squash(&dev_section).contains(&squash(", 1 queued"))`, the same for `busy for`, `, held: `, `, last message `, and the negative for `last message none`. Joining with a single space does not work (the lost space does not come back); this is the one form. The `\r`/`\n` removal line is replaced by the squash. Keep the order assertions (`peer2` before `dev`). Optional, inside this scope: end the section at the first `queued` after `dev_pos`, so a later heartbeat on screen cannot satisfy a positive or trip the negative. Expected values stay literals.

## 3. Pins and acceptance

- Reproduce first: run the test locally with a daemon host name that wraps like the CI runner's. `a2amx daemon start` takes `--host-name` (`src/cli.rs:241-242`, forwarded at `src/commands/daemon.rs:104-105`). `setup_heartbeat_peers` (`notice_pins.rs:175-176`, one caller) runs `daemon start` with no flags: a scratch edit of that helper to `&["daemon", "start", "--host-name", "runnervm3lb7s"]` should reproduce the CI failure at `:287` on the current code. The developer shows that red (run it two or three times: a two-digit duration moves the space off the boundary and passes by chance; check the captured section), reverts the scratch edit, then shows the fixed test passes both with that host name (scratch again) and without. The permanent form is the whitespace-insensitive comparison; the host name edit is never committed. If the host name cannot be set from the test, the developer reproduces the failure by another route (a temporary scratch edit of the test's expected host) and says so; if it cannot be reproduced locally at all, report that before changing anything.
- Mutation: the fixed test still FAILS on each of: `held` removed from the heartbeat peer line, `last message` removed, the queued count removed, and the order of watched peers swapped (scratch edits of the heartbeat body code, restored by checksum; tester repeats).
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; whole-tree cs not above the current count; the test file's score not below its current one.
- After the push the architect checks that the `ci` run is green (this check was missing for five pushes).

## 4. Out of scope

Other tests that join screen rows with `\r\n` removal (the consultant found none: `tests/presence/away_notice.rs:25` removes only `\r` from an envelope; the developer greps once more and lists any in the report); the CI workflow.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (read-only); developer a2amx-senior-developer (agy, Gemini 4 Hydrogen Medium, no advisor); tester a2amx-tester (omp, opencode-go/deepseek-v4.1-flash, advisor attached). BLOCKED/amend cycles: 0. Design read: none (a one-test fix, not a refactor; the consultant reviewed the spec).

| Found | By | Problem | Resolution |
| --- | --- | --- | --- |
| After the push of 3ib | owner | Five consecutive `ci` runs were red since spec 3hx (`0c5c638`); the architect had checked only prepush-fast and Sonar | This spec; the architect now checks `gh run list` after every push (memory and process rule) |
| Draft review (m_10078) | consultant | The spec said `new` fixes the geometry at 40 columns (it is 80x24 here); the "or equivalently" choice in section 2 invited a QUESTION; a wrong citation (`daemon.rs:19`) | Applied before locking |
| Draft | architect | Miss: the draft cited the wrong width and left the comparison form open | Fixed in the locked text |
| Tester pass (m_10094) | tester | Gap: `dev_section` runs to the end of the screen, so a second heartbeat could trip the negative (not observed in 13 runs) | Accepted, the optional tightening of section 2 was not applied: the heartbeat interval is 2 s and the screen poll 20 ms; the pin stays as is |
| Tester pass | tester | A whitespace-only corruption of the heartbeat body ("busyfor") now passes | Accepted by the chosen form (the pin is about content, not spacing) |

The failing run reproduced locally with `--host-name runnervm3lb7s` on the original test (3/3 red), the fixed test passes with and without it (3/3 each), and five mutants (held, last message, queued count, peer order, label) are killed. Tags: `engineering`. Whole-tree cs unchanged at 821.
