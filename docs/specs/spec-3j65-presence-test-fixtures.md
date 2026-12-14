# Spec 3j65: owner-presence tests share a started-daemon fixture and attach, send and exit helpers

## 0. Status

LOCKED (revised after the consultant's pre-lock review). Context id `a2amx-presence-fixture-3j65-2026-12-14`. Branch `develop`, main
checkout, no new branch. Base: `develop` at 75e31e9. Scope (edit): `tests/presence/owner_presence.rs` and `tests/presence/main.rs` (the fixture
and helpers). Test-only: no change under `src/`, no new dependency, no change to `tests/common/`, to `away_notice.rs`, `viewers.rs`,
`remote_status.rs` or `presence_clock.rs` (their migration is a later spec), `AGENTS.md`, `Cargo.toml`, or `docs/` (the architect adds the
review record and any ledger rows). Not a public-interface change. Public test seam: `cargo test --test presence`.

## 1. Why

`tests/presence/owner_presence.rs` is 1,014 lines (over the 1,000-line goal) and carries 13 CodeScene findings at HEAD (scan
`target/scratch/base-3j65`): six Large Method (the tests at lines 4, 216, 369, 573, 649, 743: 139, 84, 94, 74, 92 and 187 lines), two Complex
Method (cc 9, lines 573 and 649), two Code Duplication (the exit session creation and wait loop and the `ServerFrame::Exit` loop, repeated
verbatim at 573 and 649), Low Cohesion, Overall Code Complexity and Overall Function Size. The size is repeated setup and plumbing in eleven tests, not
the behavior under test: confined-daemon start 11 times, `Client::connect(dir.path())` 25, `create_confined_with_token` 14, `issue_and_redeem` 11,
a send to the owner 15, plain attach 12 (8 at 80x24 and 4 at 40x10), `HumanOutboundNext` 7, `HumanOutboundDone` 6.
Specs 3j61, 3j63 and 3j64 fixed the same shape in the daemon CLI tests. A CodeScene finding is a prompt, not the goal: a helper is added only
where it removes real repetition and names a step; a finding the change adds is a reason to change the design, not to accept it.
Rejected: free functions with long parameter lists (a CodeScene finding of their own; the fixture struct carries the state that travels together);
moving helpers to `tests/common` (only the presence tests use them); a helper for the two `HumanOutbound` assertion blocks (their `Done` assertions
differ: line 4 asserts `Response::Ok`, lines 743 and 941 only unwrap).

## 2. Target shape (all in `tests/presence/main.rs`, private to the presence test crate)

```rust
struct PresenceFixture {
    sender_dirs: Vec<TempDir>, // declared first: dropped first
    admin: Client,
    daemon: Daemon,
    dir: TempDir,              // declared last: the state root outlives the daemon on a panic, as today
    scope: String,
}
```

- `async fn start(limits: Limits, scope: &str) -> Option<Self>`: `start_confined_daemon_with_limits(limits)` (the test at line 465 that uses
  `start_confined_daemon()` passes `Limits::default()`, which is what that function calls), then `Client::connect(dir.path())` for `admin`;
  `None` where the confined daemon is unavailable, as the tests return today.
- `async fn sender(&mut self, name: &str, mode: RemoteMode) -> (String, Client)`: its own `tempfile::tempdir()` pushed to `sender_dirs`,
  `create_confined_with_token(admin, dir, name, Some(mode), Some(team_scope(&self.scope)), Harness::Generic, Some(Deliver::Hold))`, then
  `Client::connect_addr(self.daemon.addrs()[0], &token)`. Returns the session id and the connected client; the token is not exposed.
- `async fn pair(&mut self) -> Client`: `gateway(self.dir.path(), self.daemon.addrs()[0])` then `issue_and_redeem(admin, gateway, &self.scope)`;
  returns the gateway client. It runs after every `sender` call (the lease snapshots its members when it is redeemed).
- `async fn attach(&self, session: &str, size: Size) -> Attachment`: a new `Client::connect(dir.path())`, `attach(session, false, size,
  AttachMode::Plain)`. The two attaches that differ stay inline: `AttachMode::Viewer` at line 489 and the forced one at line 553.
- `async fn exited_session(&mut self) -> String`: `new_session_request(None, &["sh", "-c", "exit 7"])` with the `session creation failed` panic
  text, then the 100-iteration poll of `Request::List` with 20 ms sleeps for `exit_code == Some(7)` and the `session exits with code 7` assertion.
- `async fn shutdown(self)`: `daemon.shutdown().await.unwrap()`; no `Drop` that shuts down an async daemon.
- Free helpers: `async fn send_to_owner(client: &mut Client, subject: &str, message: &str) -> Response` (the `SendMessage` to
  `messaging::HUMAN_SESSION`); `async fn recv_exit(attachment: &mut Attachment)` (the 2 s `ServerFrame::Exit(7)` loop with its two assertions).
- `owner_state` and `receive_data` stay where they are.

## 3. Stays inline (named so the developer does not parameterize it)

Line 4: the second attach after detach and `HumanOutboundDone` asserted `== Response::Ok`. Line 145: the second send matched as `Failed` with
`RATE_LIMITED`. Lines 302 and 369: `ClientFrame::Mode { viewer: true }`, `Redraw` and `receive_data` after attaching. Line 465: the viewer
attach. Line 516: two 40x10 attaches, the second forced, no messages. Line 573: the sender is never attached, `owner_state` is read before the
exit session and again between the attach and `recv_exit`, so attach and `recv_exit` stay separate calls and the test ends with its attachment alive.
Line 649: drop of the exited attachment, then two sleeps. Line 743: two senders (`Both` and `Send`), `Kill now: true`, `MessageStatus`
undeliverable and its inline comments. Every send-response match (`id` plus warning, `Some(_)`, `None`, warning only, `let-else` on the id) stays inline;
`send_to_owner` returns the `Response` and nothing richer.

## 3a. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| The file has 11 tests, 1,014 lines, 13 findings; 8 plain 80x24 attaches, 4 plain 40x10, 1 viewer (489), 1 forced (553) | `owner_presence.rs`, `target/scratch/base-3j65/findings.tsv` | read (architect and consultant) |
| Setup order in all 11 tests: daemon, admin, tempdir(s), create session(s), `gateway()`, `issue_and_redeem`, sender `connect_addr` | `owner_presence.rs` | read by the consultant, all 11 |
| Sessions must exist before the lease is redeemed (the lease snapshots members, requires `exit_code` none) | `src/daemon/remote.rs:141-160,192-209` | read by the consultant |
| A sender `connect_addr` has no side effect; only the gateway role touches gateway state; owner state reads only the viewer and the owner cause | `src/daemon/serve.rs:31-40,229-247`, `src/daemon/views.rs:110-122` | read by the consultant |
| `start_confined_daemon()` equals `start_confined_daemon_with_limits(Limits::default())` | `tests/common/mod.rs:72` | read by the consultant |
| Two senders in 3 tests (216, 369, 743), two fixture dirs in 216 and 369, one dir for two senders in 743, `RemoteMode::Send` once (743) | `owner_presence.rs` | read by the consultant |
| `create_confined_with_token` reads `<cwd>/token`, so two sessions in one directory can read each other's token | `tests/common/mod.rs:126-160` | read by the consultant; the 743 race is unverified (the test asserts the second sender's name and passes) |
| The exit loops at 573 and 649 are identical apart from variable names; both wait for code 7 with the same texts | `owner_presence.rs:599-641,686-732` | read by the consultant |
| `Client::request` is the single control path (Hello and Attach included); `Attachment::send` frames bypass it | `src/client.rs:114,167,214` | read by the consultant |
| No sibling presence file or `tests/common` defines an equivalent fixture or exit wait | `tests/presence/*.rs`, `tests/common/mod.rs` | read by the consultant |
| Field drop order on a panic: `sender_dirs`, `admin`, `daemon`, then `dir` matches today's reverse-declaration drops | `src/daemon/lifecycle.rs:244-256` | read by the consultant; that a panicking test's `sleep 90` children stay running (as today) is an inference |

## 4. Rules

1. Every request sent to the daemon carries the same literals (names, scope names, subjects, bodies, limits, sizes, exit code 7), and the order of
   the requests that depend on each other is unchanged. Two deliberate differences, both from the fixture: a sender's `Hello` may now precede the gateway
   `RedeemLeaseCode` (connecting as a sender has no side effect: `src/daemon/serve.rs:229-247` authenticates only, `views.rs:110-122` reads the
   viewer and the owner cause), and the two senders of line 743 get their own working directories instead of one shared one (a precaution: the `token` file is
   read from the session's working directory, so two sessions in one directory could read each other's token, `tests/common/mod.rs:126-160`; whether that race ever fires is not verified, and the line 743 assertion on the second sender's name passes today).
2. No sleep, deadline, expected string or assertion changes. The nine sleeps (3,500 ms at lines 66, 566, 643, 734, 737; 1,300 ms at 831 and 993; 20 ms
   at 620 and 707 inside the loop that moves to `exited_session`), the 100-iteration bound and the 2 s `Exit` timeouts stay. Do not use
   `common::eventually` (a 10 s yield loop, different deadline). A helper that asserts keeps today's failure text.
3. No test is added, removed or renamed. The crate keeps `#![allow(clippy::expect_used, clippy::unwrap_used)]`.
4. `shutdown` is explicit, as today. A panicking test leaves the daemon to its `Drop` and the state root last, as today; the field order above is part of the contract.

## 5. Out of scope

Production code; the other presence test files; `tests/common/`; any other CodeScene finding; the `HumanOutbound` assertion blocks; reordering or merging tests.

## 6. Acceptance

- `cargo test --test presence -- --list` names identical before and after.
- `cargo test --test presence`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; `git status --short` lists only the two scope files (plus the architect's docs).
- CodeScene (`scripts/codescene-count.sh` scan before and after): the total falls and `owner_presence.rs` is under 1,000 lines. NO finding may be added in any file; if the remaining look-alike warning-match blocks (lines 279, 346, 428) or `send_to_owner` (two string slices) add one, the developer changes the design instead (fewer parameters, argv-style byte-identical behavior) and reports. The findings at lines 4 and 743 are not promised to fall (the `HumanOutbound` blocks stay); Low Cohesion and the file-level aggregates are not promised either.
- Tester, request probe: in a scratch snapshot instrument `Client::request` AND `Attachment::send` (the `Mode` and `Redraw` frames bypass `request`) to record the `Debug` of each request per test (group by `std::thread::current().name()`; the test thread is named after the test, to be confirmed), with tokens redacted and random ids, lease codes and tempdir paths normalized. Compare the sorted record multisets before and after: identical except the two deliberate differences in rule 1.
- Tester, mutation pass, bounded and isolated per AGENTS.md: production mutants on the code these tests pin, run before and after with identical kill sets: `src/daemon/views.rs:111` (`viewer.remote()?`), `views.rs:113-115` (present and away inverted), `src/daemon/remote.rs:146` (the `exit_code().is_none()` filter in `remote_members`; killed by the line 743 `Kill` path and the exit tests), `src/daemon/serve.rs:32` (the gateway role check), plus two from `src/daemon/admission.rs` or `reports.rs` that the tester proposes after reading them; helper mutants: drop the `attach` size, skip `exited_session`'s poll, `send_to_owner` sends another subject, `shutdown` omitted, `sender` reuses one directory; each classified (equivalent, unobservable, no seam, gap).
- Review record per AGENTS.md.
