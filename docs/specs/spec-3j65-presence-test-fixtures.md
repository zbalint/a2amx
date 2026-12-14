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

## Amendment 1 (architect, 2026-12-14): close the exited-member lease gap in the same candidate

The tester's mutation pass (M3) found a gap that predates this spec and that no presence test touches: removing `session.exit_code().is_none()`
in `remote_members` (`src/daemon/remote.rs:146`) survives `cargo test --test presence` and `cargo test --test human_inbound` in the committed tree.
`issue_lease_code_requires_a_running_remote_member_of_the_team` (`tests/human_inbound/inbound_admission.rs:64`) never exercises it: `kill` removes a
session from the registry (`src/daemon/launch.rs:502`), so a remote team member that has EXITED on its own, and stays listed as exited, is never
checked. The filter decides who joins a remote-messaging lease, so it sits on the message-delivery path; the owner's direction (relayed by Majel,
2026-12-14) is to close feasible gaps before the commit, not to record them.

Scope grows by one file: `tests/human_inbound/inbound_admission.rs`, one new test; no other test in it changes. Everything else in sections 0 to 6
stands, except that rule 3's "no test is added" and the list-parity acceptance apply to the presence crate only: `cargo test --test human_inbound -- --list`
gains exactly one name.

New test `issue_lease_code_skips_a_remote_member_that_has_exited` (a named test, not a row in an existing one):

1. `start_confined_daemon_with_limits(limits_with(10, 17))`, `admin = Client::connect(dir.path())`, one scratch `tempfile::tempdir()`.
2. Build the exiting member from the existing helper, without a new helper: `let Request::NewSession(mut session) =
   new_session_request_with_remote(Some("exited-member"), &["sh", "-c", "exit 0"], Some(RemoteMode::Both)) else { unreachable!() }` (use `panic!` with a
   message if the repository's lint forbids `unreachable!`), set `session.team = Some(team_scope("exit-team"))` and `session.cwd = Some(scratch.path().to_string_lossy().into_owned())`, and send
   `Request::Confine { confine: ConfineRequest::default(), request: Box::new(Request::NewSession(session)) }`; the reply must be `Response::Created`.
3. Wait for the exit with the loop already in this file at `inbound_admission.rs:481-494` (`Request::Explain` on the id from `Response::Created`, 10 s deadline, 10 ms sleep, until `info.exit_code.is_some()`); do not use `common::eventually` with `&mut admin` inside its closure (the future would borrow the closure's capture and not compile; `tests/daemon/session_creation.rs:519` connects a fresh client per probe instead). After the wait, `assert_eq!(info.exit_code, Some(0))` separately, so another exit code fails with its value and not as a timeout.
4. `Request::IssueLeaseCode { team: "exit-team" }` must answer `Response::Error` with the message `no agent in this team has remote messaging enabled`
   (with the filter removed it answers `LeaseCode` listing the exited member).
5. Control: `create_confined_with_team(&mut admin, scratch, "running-member", Some(RemoteMode::Both), Some(team_scope("exit-team")))`, then `IssueLeaseCode` for
   the same team must answer `LeaseCode` whose `agents` equal `["running-member (both)"]` (the exited member is not listed).
6. `daemon.shutdown().await.unwrap()`.

Order of effects: confined session creation, exit, list poll, first issue (a rejected issue stores nothing), second member creation, second issue. Claims: the
filter and `issue_lease_code` at `src/daemon/remote.rs:141-190` (read); an exited session stays in the registry listed with its exit code and only
`kill_session` removes it (`src/daemon/launch.rs:502`; read by the consultant for 3j64); `new_session_request_with_remote` returns a plain
`Request::NewSession` with `team: None` (`tests/common/mod.rs:28-51`, read); `create_confined_with_team` starts `sleep 30` (`tests/common/mod.rs:76-111`, read);
the helpers imported by `tests/human_inbound/main.rs` already include `new_session_request_with_remote`, `create_confined_with_team`, `limits_with`, `team_scope` and `ConfineRequest`
(read). A confined remote team member with `sh -c` is accepted by the existing precedent `tests/relay/sync_and_members.rs:336-372` (read by the consultant; remote mode requires only confinement and a cwd, `src/daemon/session_request.rs:82-90`); that bwrap returns exactly 0 is not probed, hence the separate `assert_eq`.

Acceptance additions: the new test passes; the tester shows mutant M3 killed by it (in the committed tree M3 survives `--test presence` and `--test human_inbound`; the tester also runs M3 against `--test relay`, where the only member that exits on its own, `relay/sync_and_members.rs:328`, is checked through `gateway_agents`, which filters on `exit_code` itself), and the other production mutants M1, M2, M4 to M6 keep
at least their kill sets (the new test can only add kills); `cargo test --test human_inbound` green; CodeScene adds no finding in `inbound_admission.rs` (the test is about 50 lines). The developer's presence diff stays
as it is. The review record names the amendment and the tester's M3 find.

## Amendment 2 (architect, 2026-12-14): the new test goes to `remote_mode.rs`

The developer reported BLOCKED: the new test fits in about 51 lines, but its position in `tests/human_inbound/inbound_admission.rs` (723 lines with it, three findings
already) adds the file-level finding Overall Code Complexity (scan `target/scratch/3j65-dev-cand2` against `target/scratch/base-3j65`: 0 to 1). That contradicts
Amendment 1's "no finding added". The architect verified the claim (the report's compare output) and resolves it by placement, not by accepting the finding:
the test pins which sessions a remote lease admits (remote eligibility), which is what `tests/human_inbound/remote_mode.rs` (223 lines, one finding) already covers,
while `inbound_admission.rs` holds lease expiry and inbound admission.

Change to Amendment 1: the scope file `tests/human_inbound/inbound_admission.rs` is replaced by `tests/human_inbound/remote_mode.rs`; the new test
`issue_lease_code_skips_a_remote_member_that_has_exited` is added there, and the developer reverts the test from `inbound_admission.rs` (that file must show no diff).
In `remote_mode.rs` the polling loop is the same shape as the one at `inbound_admission.rs:481-494` (copied into the new test; `common::eventually` is still not used with
`&mut admin`). Everything else in Amendment 1 stands (the six steps, the claims, the acceptance: the tester shows M3 killed against `--test presence`, `--test human_inbound` and
`--test relay`). If the new test adds any finding in `remote_mode.rs`, the developer reports the exact finding and rule; a file-level aggregate is not accepted without the
architect's decision. `cargo test --test human_inbound -- --list` gains exactly one name, as before. The imports of `tests/human_inbound/main.rs` apply to
`remote_mode.rs` through `use super::*` (to be confirmed by the developer by compiling).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness.

BLOCKED/amend cycles: 1 BLOCKED cycle (the developer's report that the new test's position in `inbound_admission.rs` added a file-level finding, resolved by Amendment 2) and one owner-driven amendment (Amendment 1, the exited remote member lease test).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Row 6 of the draft claimed `drop(attachment)` precedes shutdown in two tests; it does in six | Spec corrected |
| Draft review | consultant | The draft counted nine plain 80x24 attaches; there are eight (the ninth is the `Viewer` one) and the two exit loops differ only in variable names | Spec corrected |
| Draft review | consultant | Traps the draft missed: senders sharing one token directory (`create_confined_with_token` reads `<cwd>/token`; the race is unverified) and struct fields drop in declaration order, so the daemon must drop before the state-root `TempDir` | Per-sender tempdirs as a precaution; field order `sender_dirs, admin, daemon, dir` is part of the contract |
| Draft review | consultant | The architect cited a memory from a digest without reading it | Treated as a lead only; the claim re-read in the code |
| Implementation | developer | The first scan added two Code Duplication findings in `main.rs` (`recv_exit`, `receive_data`) | Extracted `recv_until`; rescan none added |
| Tester pass 1 | tester | Production mutant M3 (remove `session.exit_code().is_none()` in `remote_members`, `src/daemon/remote.rs:146`) survives `--test presence` and `--test human_inbound` in the committed tree too: the only lease test uses `kill`, which removes the session, so a remote member that exited on its own is never exercised | The owner (via Majel) refused to accept a delivery-path gap as open debt and did not want a follow-up spec; Amendment 1 adds one test to this candidate |
| Amendment 1 review | consultant | The poll must not use `common::eventually` (its closure cannot borrow `&mut Client`); the exit wait should be `is_some()` with the code asserted apart; `cwd` is `Option<String>`; two claims-table line anchors off; M3 also survives `--test relay` unless run | All applied in Amendment 1; the tester ran M3 against presence and human_inbound |
| Amendment 1 implementation | developer | BLOCKED: the new test in `inbound_admission.rs` (about 51 lines, under the Large Method limit) adds the file-level finding Overall Code Complexity there (0 to 1), contradicting "no finding added" | Verified; Amendment 2 moves the test to `remote_mode.rs`, which already covers remote eligibility; rescan none added |
| Tester pass 1 | tester | Helper survivors H1 (`attach` ignores its `Size`) and H4 (`shutdown` body omitted) | Ledger rows (unobservable, no seam) |
| Tester pass 2 | tester | M3 still dies without the exit wait (a race), so the wait and the `Some(0)` assertion are not proven necessary by a mutant; exit code 7 and the error text are killed | Kept as written: the wait makes the precondition causal; no row |
| Tester pass 2 | tester | M3 survives `--test presence` and `--test relay` on their own | Expected: the new `human_inbound` test is the killer |

Final checks (architect, final tree): see the acceptance commit message; `--list` parity: presence 29 identical, human_inbound 50 to 51 (one name added); CodeScene 728 to 717 with no added finding (owner_presence.rs Code Duplication 2 to 0, Complex Method 2 to 0, Large Method 6 to 2, Low Cohesion, Overall Code Complexity and Overall Function Size each 1 to 0; `remote_mode.rs` none added).

Change tags: `engineering` for `PresenceFixture`, `recv_until`, `send_to_owner` and `recv_exit` (each replaces copies a senior would collapse). The new test is `engineering` (it closes a delivery-path coverage gap), placed by responsibility, not by a finding count.

