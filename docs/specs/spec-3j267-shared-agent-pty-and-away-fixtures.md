# Spec 3j267: one agent fixture, PTY options built apart, one away-tags setup

## 0. Status

`LOCKED`. Developer, branch `develop`, main checkout, context `a2amx-3j267-t1a`.
**Scope:** files under `tests/` only. **Does not touch:** `src/`, `extension/`, `docs/` (the architect
writes the review record), `AGENTS.md` (uncommitted owner edit).
Test seams: the existing tests; no new test is added.

## 1. Why

CodeScene closeout, group T1, first half: F31 (`tests/common/mod.rs`, `new_agent`, five
arguments), F32 (`tests/common/pty.rs`, `spawn_inner`, five arguments), F54 to F56
(`tests/gateway_away_tags.rs`, three duplicated setups). `new_agent` also returns a
`(String, String, SocketAddr)` triple whose two strings can be swapped without a compile error.

Rejected: removing only `new_agent` and keeping the tuple (leaves the swappable triple); a fixture
function taking agent, bots and away list (four or five parameters, a new finding).

## 2. `tests/common/mod.rs`: `TeamAgent` is the one way to create a credentialed agent

- New `pub struct Agent { pub session: String, pub token: String, pub addr: SocketAddr }`.
- New `TeamAgent::unnamed()`: a held generic agent with no name, team, watches or controllers.
  `named(name)` is `unnamed()` with the name set.
- New `pub async fn spawn(self, admin: &mut Client, dir: &Path) -> Agent` on `TeamAgent`, with the
  body of `new_team_agent` (same `NewSession` values).
- `new_agent` and `new_team_agent` are removed. A test's own wrapper function keeps its signature
  and changes only its body (`tests/broker/main.rs` takes an `Option` name:
  `TeamAgent { name, harness, ..TeamAgent::unnamed() }`; `tests/broker/reset_basics.rs` passes
  `None`). `TeamAgent::in_team` stays. Imports that become unused go, including ones a child module
  reads through `super::*`.
- Every caller uses `spawn`. The common case is
  `common::TeamAgent::named("sender").spawn(&mut admin, dir.path())`; another harness or delivery
  mode is a struct update (`TeamAgent { harness, deliver, ..TeamAgent::named(..) }`). Callers read
  `session`, `token` and `addr` by field name; a caller that ignores the result ignores it.
- Each call keeps its name, harness, delivery mode, team, watches and controllers.

## 3. `tests/common/pty.rs`: options first, then start

- `fn tty_options(program: &str, args: &[String], home: &Path, environment: &[(&str, &str)])
  -> tty::Options`: shell, `A2AMX_HOME`, then `environment`, in that order, so `environment` can
  still override `A2AMX_HOME`.
- `fn start(options: tty::Options) -> anyhow::Result<Self>`: the rest of today's `spawn_inner`.
- `spawn_program` is `start(tty_options(..))`. `spawn_with_env_in` sets `working_directory` on the
  options and calls `start`. `spawn_inner` is removed. The public signatures do not change.

## 4. `tests/gateway_away_tags.rs`: the fixture binds, the test configures

- `async fn away_fixture(stack: &mut Stack, mode: RemoteMode, channel: &'static str,
  gateway: Gateway) -> AwayFixture`: creates the agent `gw-away-agent` in team `gw-away-team` with
  `mode`, pairs the team, binds `channel` to `gw-away-agent@host-a` on the passed gateway and keeps
  `channel`. The test builds the gateway in a local before borrowing `stack` mutably.
- `async fn AwayFixture::expect_relayed(&mut self, to: &str, message: &str, tags: &[&str])`: sends
  `message` to `to`, asserts the next outbound equals `Next::Send` of exactly the accepted id, the
  fixture's channel, that single piece and those tags in order, then reports it done. It replaces
  `send_to_human` plus `expect_sent` in the single-piece tests. A live attachment stays alive until
  it returns.
- Each test passes its remote mode, channel literal (the feature-off test keeps `CCHAN2`, the
  others `CCHAN1`), message, recipient and expected tags. Tests with identical bot settings may
  share a named function that returns that gateway; no other configuration moves.
- The long-message test uses the fixture and keeps its own assertions (it reports nothing done).
- Per-test agent and team names are replaced by the fixture's: each test has its own `Stack`.

## 5. Out of scope

Other test helpers (F38, F53, F57, F58 are the next spec), the gateway stack, renames beyond the
above, any assertion or expected value.

## 6. Acceptance

1. `rg -nw 'new_agent|new_team_agent|spawn_inner' tests` matches nothing.
2. `CS_DISABLE_VERSION_CHECK=1 cs check <file>` reports no warning for `tests/common/mod.rs`,
   `tests/common/pty.rs` and `tests/gateway_away_tags.rs`, and no new warning in any other touched
   file.
3. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (unset
   `CARGO_TARGET_DIR`) pass; 77 suites, 2472 passed, 0 failed, 3 ignored, as on `d41e859`.
4. No assertion is removed or loosened, and no call input changes beyond §4's names; the tester
   compares the call inputs and the assert lines, old against new.
5. Tester mutants in `src/gateway.rs` (the outbound tag block, about lines 354-369), in a scratch
   copy, with `bwrap` present (the `Stack` tests return early without it): reverse the away-bot
   order; ignore the `away_tag` switch; drop the sender-receives guard; also tag the away bots on a
   message to a bot recipient; send to `CCHAN1` whatever channel is bound. A test in
   `gateway_away_tags` fails on each.

## 7. Claims

| claim | where | how verified |
| --- | --- | --- |
| (the consultant could not run `cs` in its sandbox; the architect did) the only findings in these three files are F31, F32, F54-F56 | `cs check` at `d41e859` | probed |
| `new_agent` is `new_team_agent` with no team, watches, controllers | `tests/common/mod.rs:453-473` | read |
| `Gateway::new` takes a path and two ids, so the gateway can be built before pairing | `tests/common/gateway_stack.rs:68-75` | read |
| `Stack::agent` may be called once per stack | `tests/common/gateway_stack.rs:48-49` | read |
| `spawn_inner` has two callers, both in `pty.rs` | `rg 'spawn_inner' tests` | probed |

## Amendment 1: two duplication warnings stay

With the §4 shape, `cs check` still reports `Code Duplication` for the while-away and the send-only
test in `tests/gateway_away_tags.rs` (three such findings before, two after). They are two named
cases with the same four steps and different data. A probe that moved the `Stack` into the fixture
cleared them but added `String Heavy Function Arguments`; a table-driven test would hide the case
names. §6 item 2 allows these two warnings. They are a recorded trade-off, not waived: they go to
the owner with the other trade-offs at the closeout.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer antigravity
(Gemini Helium Medium); tester OMP opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| found at | by | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the mutant list named a bot-sender branch that does not exist; it missed the sender-receives guard | fixed before lock |
| draft review | consultant | one fixed channel in the fixture would have stopped the feature-off test from catching a hardcoded channel | the channel is a fixture input |
| draft review | consultant | wrappers, unnamed agents and `super::*` imports had no rule | §2 |
| implementation | developer | §6 item 2 could not pass: two duplication findings stay | Amendment 1 |
| architect review | architect | `let _ =` on discarded agents; `spawn` had no doc comment | fixed by the architect |

Tester pass: no findings; 74 call sites compared; six mutants, none survived. Architect spot check:
four more mutants of the tag rules, each caught. Design tags: `TeamAgent::spawn` returning `Agent`
and the PTY options split are engineering; the away-tags fixture is engineering with one cs-driven
aim (F54 to F56) that is only partly met.
