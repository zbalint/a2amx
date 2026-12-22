# Spec 3j167: test support logic and two helper shapes

## 0. Status

LOCKED, 2026-12-22 (consultant pre-lock review applied). Location: main checkout, branch `develop`. Developer scope: `tests/common/`,
`tests/omp_extension/harness.mjs`, `tests/privilege.rs`, `tests/quota/omp_usage_daemon.rs`, and the
call sites of the two changed helper groups under `tests/`. No file under `src/`, `extension/` or
`docs/` changes. `AGENTS.md` carries the owner's uncommitted edit and stays untouched.

## 1. Why

CodeScene reports test support code whose functions mix two jobs, and helpers with long positional
argument lists. This spec fixes the ones where the split or the named fields are clearer to read.
The `tests/omp_smoke.rs` findings are not in scope (backlog I33): a change there cannot be verified.

## 2. Target shape

Behavior is unchanged: same bytes on the wire, same failure strings, same assertions, same test
names and count.

1. `tests/common/fake_codex.rs`, `serve`:
   `async fn upgrade_websocket(stream: &mut UnixStream) -> bool` reads the request head up to the
   blank line and answers `101`; `false` when the read or write fails. `serve` returns on `false` and
   keeps the request loop as it is.
2. `tests/common/fake_discord/guild.rs`, `pump`:
   `async fn handle_gateway_frame(sink: &mut GatewaySink, message: Message) -> bool` answers opcode 1
   with opcode 11 and a ping with a pong; `false` on a close frame or a failed send. The `select!` arm
   passes `Some(Ok(message))` to it and breaks on end of stream, a read error, or `false`.
3. `tests/common/status_layout.rs`, `visible`: `fn skip_csi(bytes: &mut impl Iterator<Item = u8>)`
   consumes through the first byte in `0x40..=0x7e`. `visible` still consumes the byte after ESC
   whether or not it is `[`.
4. `tests/omp_extension/harness.mjs`, `startServer`: `function deliverLine(connection, line)` parses
   one non-empty line, appends the frame and resolves and removes the matching waiters. The `data`
   listener keeps the buffering.
5. `tests/privilege.rs`, `root_commands_are_refused`:
   `fn check_root_refusal(name: &str, args: &[&str], assert_empty: bool) -> Vec<String>` runs one
   case in a fresh temporary home, stops an unexpectedly started daemon and returns its failures in
   today's order. The test collects all cases and asserts the list is empty.
6. `tests/common/mod.rs`, the two confined-session helpers, which duplicate one `NewSession` literal:

   ```rust
   pub struct ConfinedAgent<'a> {
       pub name: &'a str,
       pub remote: Option<RemoteMode>,
       pub team: Option<TeamScope>,
       pub deliver: Option<Deliver>,
   }
   impl<'a> ConfinedAgent<'a> {
       /// A held agent with no remote mode and no team.
       pub fn named(name: &'a str) -> Self;
   }
   pub async fn create_confined_with_team(admin: &mut Client, fixture: &Path, agent: ConfinedAgent<'_>) -> String;
   pub async fn create_confined_with_token(admin: &mut Client, fixture: &Path, agent: ConfinedAgent<'_>) -> (String, String);
   ```

   There is no `harness` field: every caller uses `Harness::Generic`. One private function takes
   `argv` and the agent, builds the request from `new_session(Some(agent.name), argv)` (same file)
   with `cwd`, `remote`, `team` and `deliver` overridden, sends it wrapped in `Confine`, and returns
   the request result unhandled, so each helper keeps its own two failure strings. The resulting
   `NewSession` must equal today's field for field. `create_confined_with_team` call sites leave
   `deliver` at `named`'s `Some(Deliver::Hold)`; token callers that pass `None` or `Auto` today write
   it. Call sites write only the fields that differ from `named`. `create_confined` keeps its
   signature.
7. `tests/quota/omp_usage_daemon.rs`, `bridged_omp_session` (seven positional arguments, three of
   them paths in a row):

   ```rust
   struct OmpSessionSpec<'a> {
       name: &'a str,
       executable: &'a Path,
       cwd: &'a Path,
       output: &'a Path,
       provider: &'a str,
   }
   async fn bridged_omp_session(admin: &mut Client, daemon_address: std::net::SocketAddr, spec: OmpSessionSpec<'_>) -> (String, BridgeLink);
   ```

## 3. Claims

| Claim | How |
| --- | --- |
| `create_confined_with_team` and `create_confined_with_token` send the same request except `argv`, `harness`, `deliver` and the expected response handling | read `tests/common/mod.rs` at `124ce0b` |
| `bridged_omp_session` has four call sites, all in its own file | probed with `grep` |
| All 18 token-helper call sites pass `Harness::Generic` | consultant, read; developer confirms while migrating |
| `tests/privilege.rs` runs here (`unshare -Ur true` exits 0) and passes | probed |

## 4. Verification (tester)

Scratch copy only, bounded as AGENTS.md says. All mutants are isolated: they touch test code only
and no path that re-executes the binary. Each must make a named test fail, or is classified.

- `upgrade_websocket` returns `true` without writing the reply.
- `handle_gateway_frame` returns `true` for a close frame received from the client (not the
  `close_rx` arm, which is a different path).
- `handle_gateway_frame` no longer answers opcode 1 (the debt ledger already records that heartbeat
  acknowledgement survives; say whether that still holds).
- `skip_csi` consumes one byte only.
- `deliverLine` does not remove a resolved waiter (a second resolve is invisible; check
  `connection.waiters`, which the harness exposes).
- Add the case `--version` to the privilege table, which is not refused: the test must fail and name
  it.
- `ConfinedAgent::named` uses `Deliver::Auto`.
- One `bridged_omp_session` call swaps two of its paths.

Also compare, for every changed call site, the old positional values with the new fields. This is the
main risk of the diff.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`
  pass, with `A2AMX_REQUIRE_NODE=1` and `A2AMX_REQUIRE_USERNS=1`.
- The number of tests that run is unchanged.
- `scripts/codescene-count.sh scan --out <fresh dir> --index` and `compare` against the base show no
  new finding. Expected to clear: `serve`, `pump` (two), `visible` (two), `startServer`,
  `root_commands_are_refused` (two), `create_confined_with_team`, `create_confined_with_token`,
  `bridged_omp_session`. A finding that remains is reported, not worked around.

## Amendment 1: two findings the first candidate left

The scan of the first candidate still reports `pump` as Bumpy Road, and reports `target` and
`sender` in `tests/common/remote_fixture.rs` as duplicated.

- `pump`: the `select!` yields a `bool`, "keep pumping", from every arm (send succeeded; close
  requested gives `false`; `Some(Ok(message))` gives the handler's answer, anything else `false`),
  and the loop has one `if` that breaks.
- `RemoteFixture`: `fn scoped_agent<'a>(&self, name: &'a str, mode: RemoteMode) -> ConfinedAgent<'a>`
  is the agent with that remote mode in the fixture's scope; `target` and `sender` use it.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash (advisor model not exposed). BLOCKED cycles: 0; amendments: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft gave `ConfinedAgent` a `harness` field every caller sets the same way, extracted a request loop that left `serve` as glue, coupled the frame handler to transport errors, and lacked mutant isolation labels and a path-swap mutant | Draft corrected before locking |
| Architect review | architect (scan) | The first candidate left `pump` as Bumpy Road and added two duplication findings in `remote_fixture.rs`, against section 5 | Amendment 1 |
| Implementation | developer | CodeScene scan not run: no token in the developer's environment | Run by the architect |
| Tester pass | tester | Waiter removal in `deliverLine` is not pinned | Debt ledger |
| Tester pass | tester | A client close frame and the heartbeat acknowledgement in the fake guild are not pinned | Already in the debt ledger (fake guild row) |
| Architect review | architect | The architect's first mutant of `scoped_agent` ran the wrong test targets and looked like a survivor | Rerun on `presence`: killed |

Result: CodeScene 244 to 233, none added. All changes are `engineering`, except that the two
struct parameters (`ConfinedAgent`, `OmpSessionSpec`) were prompted by the argument-count rule; both
name values that were positional `Option`s or paths at the call sites.
