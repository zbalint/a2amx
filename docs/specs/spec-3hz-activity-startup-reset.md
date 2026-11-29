# Spec 3hz: activity notices ignore a starting or resetting peer and its settling tail

## 0. Status

LOCKED.

Scope (edit): `src/daemon/views.rs` (`session_working` and its doc comment `:345-364`), `src/session.rs` (one private `AtomicU64` field, `pub(crate)` `activity_starting` and `calm_from`, the stamp written where the ready latch first sets `:233-235`; `starting()` `:239-243` is rebuilt on `activity_starting`), `src/session/spawn.rs` (the one initializer line at `:339`), `src/session/reset.rs` (the stamp written where `resetting` is cleared `:26`), tests: new `tests/daemon_cli/activity_start_reset.rs` (registered in `tests/daemon_cli/main.rs`, which joins the scope) and `tests/broker/agy.rs` (the Agy pin, and the amended pin `:629`, section 2). `tests/daemon_cli/kill_and_down.rs` stays out of scope. Does not touch: the public `starting` flag's behavior (`tests/daemon/status_reporting.rs:147` and `:228` stay green), `session_activity_cause`, `Tracker` (`src/activity.rs`), the wire, `a2amx.toml`, docs.

Location: main checkout, branch `develop`. Context_id `a2amx-3hz-activity-startup-reset`. Baseline: whole-tree cs 828 (HEAD 46d4983).

## 1. Why

The activity watcher announces a peer after it holds `working` for `working_after`. A peer start and a peer reset both look like work (the screen is not ready, then it changed less than `ACTIVITY_QUIET` = 10 s ago, `src/daemon.rs:42`), so with a short `working_after` a watcher is told "working" and later "idle" for a start or a reset. The team file therefore keeps `working_after = 35s`, which hides short real work and leaves no idle notice after a reset (an idle peer that never announced working never announces idle).

Causes in `session_working` (`views.rs:346-364`):
1. it returns no verdict only while `session.starting()`, which is false for `Generic` and `Agy` (`session.rs:241`; the Agy exemption of the public flag is spec 3en's and is pinned);
2. it ignores `session.resetting()`;
3. every not-ready-to-ready transition (the ready latch, the end of a reset) leaves `last_change` fresh, so for `ACTIVITY_QUIET` (10 s) after it `session_working` still answers working. Ignoring the starting or resetting period alone would announce at its end (a reviewed timeline: idle peer, 15 s reset, 1 s thresholds gives a working notice at the reset end and an idle one ten seconds later).

Target: a watcher sees no verdict (the tracker neither starts nor ends a working period) while the peer is resetting, while it is starting (including `Agy`, for activity purposes only), and for `ACTIVITY_QUIET` after either ends. Short thresholds (1 s and up) then do not announce a start or a reset. Cost, accepted: real work starting within 10 s after a reset or a ready latch is detected up to 10 s late.

Accepted limit: a peer that was working but not yet announced before a reset keeps its tracker `current_since`; at the reset end it may announce working earlier than `working_after` after the reset. Only tracker-side state would fix it; rejected as out of proportion.

Rejected: changing the public `starting` flag for Agy (reverses 3en, wire-visible); changing `working_after` in `a2amx.toml` (hides real short work; applied at launch only); special-casing resets in `Tracker` (the verdict knows the state, the tracker does not); a Generic exemption removal (a Generic session that never enables bracketed paste would then never be announced, and many pins rely on it being Working).

## 2. Step A: pins

Existing seams the developer reads first: `tests/daemon_cli/heartbeat_and_activity.rs:420` `starting_peers_send_no_activity_notice_until_they_work` (`--activity-working-after 15s`) and `:254`; `tests/daemon_cli/reset.rs:15` `fake_reset_composer`; `tests/broker/agy.rs:512` `spawn_screen_session` (an Agy session started from an `sh` script) and `:592` `spawn_activity_watcher` (an in-process watcher with thresholds 1 s / 1 s; the in-process path runs the activity watcher).

The Tracker's first settled state sets its reference silently (`src/activity.rs:47-52`): suppressing a start tail turns a pin's first "idle (was working)" into nothing. Two existing pins encode the start artifact only if the latch stamp applies to a harness they use; the stamp is therefore written only for non-Generic harnesses (section 3), which leaves `:254` and `:533` unchanged.

1. Reset pin (new `tests/daemon_cli/activity_start_reset.rs`), red on the old code. Generic peer `p` with a fake composer variant that, on the reset's `/clear`, writes `ESC[?2004l` (not ready), prints a tick every 0.5 s for at most about 20 s, then writes `ESC[?2004h` and goes static (a longer not-ready period reaches the 30 s `STEP_TIMEOUT`, `reset.rs:13`, and stamps early). A watcher with `--activity-working-after 1s --activity-idle-after 1s` watching `p`. Wait 12 s or more after `p`'s first draw (its own latch window) until the tracker has settled `p` idle, run `a2amx reset p`, wait for it to finish plus 15 s, assert the watcher's inbox holds no `activity` notice. Old code: a working notice; new code: none.
2. Agy pin (in `tests/broker/agy.rs`, reusing `spawn_screen_session` and `spawn_activity_watcher`), red on the old code. Script: `stty raw -echo; printf '\033[?2004h'`, then a non-composer screen that ticks for about 20 s, then the Agy composer and static. Assert no `- <name>:` activity line over the run plus 15 s. Old code: a working notice (Agy `starting()` is false).
3. Amended pin `tests/broker/agy.rs:629` `agy_background_job_suppresses_idle_activity_notice_while_row_stays`: the job row now stays about 14 s (`sleep 14`) and the deadline becomes about 40 s, so a working period outlives the 10 s settle window; the test still means the same thing (a background job row suppresses the idle notice). Green on the old code and on the new.
4. Contract pins green throughout (named, run first): `heartbeat_and_activity.rs:254`, `:420` (margin shrinks from about 13 s to about 2-3 s: the developer checks it is not flaky over five runs), `:533`; `tests/daemon_cli/notice_pins.rs:64`; `tests/daemon/status_reporting.rs:147` and `:228` (the public flag untouched).

The `Request::List` ACTIVITY `busy` ("reset running") check is not a pin: it exercises `session_activity_cause`, not `session_working`.

## 3. Step B: target shape

- `session.rs`: a private `calm_from: AtomicU64` (nanoseconds since `started`, 0 meaning unset; `resetting` and `ready_latched` are atomics too, and `observe_ready` runs with the state lock held, so no nested mutex). The one initializer line is added in `session/spawn.rs:339`. `pub(crate) fn calm_from(&self) -> Option<Instant>` returns `started + the stored duration` when set. The window stays a policy of `views.rs`.
- Stamp, written in two places only: (a) in `observe_ready`, on the first latch transition only (`if !ready_latched.load(Acquire) { stamp; ready_latched.store(true, Release) }`), and only when the harness is not `Generic` (a Generic session never "starts", so its latch ends no start); (b) in `ResetGuard::drop` (`reset.rs:25-28`), BEFORE `resetting` is cleared. Every reset outcome (error, timeout, success) stamps; that is intended.
- `pub(crate) fn activity_starting(&self) -> bool`: `self.exit_code().is_none() && !matches!(self.harness, Harness::Generic) && !self.ready_latched.load(Ordering::Acquire)`. `starting()` becomes `self.activity_starting() && !matches!(self.harness, Harness::Agy)`: one body, no copy. (`starting` stays the wire flag; both are `pub(crate)` Rust items.)
- `views.rs` `session_working`: `observe_ready` stays BEFORE the new checks (it sets the latch and the stamp). Then return `None` when `session.resetting() || session.activity_starting() || session.calm_from().is_some_and(|calm| now.saturating_duration_since(calm) < ACTIVITY_QUIET)` (after the `exit_code` check), with `now` taken before `observe_ready` as today. Update the doc comment `:345` ("starting, resetting or settling") and delete the `shortcut:` sentence `:356-357` about a ready latch tick announcing below ten seconds (now false); "never-ready sessions stay starting and are never announced" stays true.

Behavior elsewhere unchanged: `list` ACTIVITY words, the `starting` flag, heartbeat digests (they use `session_activity`), `session_activity_cause`. Cost, accepted: real work within 10 s after a non-Generic ready latch or after a reset is detected up to 10 s late.

## 4. Out of scope

`a2amx.toml` (the owner may then lower thresholds at the next restart); the public `starting` flag; the tracker; wire; docs/cli.md (no user-visible interface change: notices appear less often, the changelog line is the architect's); a `Generic` readiness definition.

## 5. Acceptance

- `cargo test > <log> 2>&1`, sum the `test result` lines: 0 failed; confined tests run, not skipped (bwrap).
- `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`.
- `CS_DISABLE_VERSION_CHECK=1 cs check` on every touched file: no new finding; whole-tree count not above 828 (`(git ls-files '*.rs'; git ls-files -o --exclude-standard '*.rs')` as the file list).
- Step A pins 1 and 2 are red on the old code and green after Step B; pin 3 green throughout.
- Mutation check by the tester only (scratch `target/scratch/3hz/`): `resetting()` removed from the verdict (killed by pin 1); `activity_starting()` removed (pin 2); the calm check removed (pins 1 and 2, their tails); the stamp not written at the reset end, or written after `resetting` clears (pin 1); the stamp not written at the ready latch (pin 2); the calm window changed to 0 (pins 1 and 2); the stamp written for Generic as well (`heartbeat_and_activity.rs:254`); the Generic exemption removed from `activity_starting` (existing running-activity pins, which sit on a Generic peer); `starting()` rebuilt without the Agy exclusion (`status_reporting.rs:228`). The `exit_code` guard mutation inside `activity_starting` is killed only through `starting()` (`status_reporting.rs:147`); the tester says so.

## 6. Claims

| claim | file:line | verified how |
| --- | --- | --- |
| `session_working` ignores `resetting()` and returns no verdict only while `starting()` | `views.rs:346-364` | read |
| `starting()` excludes Generic and Agy | `session.rs:239-243` | read |
| the Agy exemption was added with the harness profile | `git show 7d7fa46 -- src/session.rs` | read |
| Agy never-starting is pinned | `tests/daemon/status_reporting.rs:228` | named by grep |
| `session_working` has one caller | `notices.rs:348` | grep (`session_working` over src: `views.rs:346`, `notices.rs:15`, `:348`) |
| `resetting` is true until the step's gate clears, so the flag drops at the last redraw | `src/session/reset.rs:203-272` | consultant read |
| every PTY read sets `last_change`, so 10 s of working follows any ready transition | `session/spawn.rs:96`, `daemon.rs:42` | consultant read |
| Generic readiness is bracketed paste and not scrolled | `harness.rs:436-437` | read |
| `resetting` is not harness-gated | `session.rs:324-326`, `reset.rs` | consultant read |
| the existing startup pin uses `working_after 15s` | `heartbeat_and_activity.rs:438` | consultant read |
| the in-process path runs the activity watcher for Agy sessions | `tests/broker/agy.rs:592`, `:629` | consultant read |
| `:254` breaks if the stamp applies to Generic (the idle notice never arrives), `broker/agy.rs:629` breaks with a 2 s job row | `heartbeat_and_activity.rs:253-404`, `broker/agy.rs:629` | consultant hand timeline, not run |
| the only `Session` literal is at `session/spawn.rs:330-342` | grep | consultant read |

## Amendment 1

After the tester pass and the consultant design read (the implementation is accepted; these correct the spec's claims and the pins):

- Section 2 item 2: on the old code the Agy pin fails with an `idle (was working)` notice, not a working one (the Tracker's first settled state is silent; the artifact surfaces about 11 s after the latch). The tester's pristine-HEAD run confirms it.
- Section 5, mutation list: the mutant "stamp written after `resetting` clears" is an expected survivor (equivalent at a 1 s poll with thresholds of 1 s or more: the gap is a few instructions and one working sample never reaches `working_after`). The `exit_code` guard in `activity_starting` is killed by `status_reporting::exited_never_ready_team_member_is_not_starting`, not by `:147`. Removing the Generic exemption is killed by `status_reporting.rs:147` (`generic never starting`), not by the running-activity pins.
- Pins 1 and 2 need a positive control and a stronger oracle (a fixed-wait "no notice" pin leaves about 3 s of margin under load): after the quiet window, `p` does real work for 3 s or more, and the test waits until the watcher shows `- p: working`, then asserts that this is the first and only `- p:` line before the control's own idle (the old-code artifact appears earlier). Pin 1 drops the vacuous `a2amx messages` check (it prints only a subject table, never the body); the watcher screen is the oracle.
- `Session::stamp_calm_from` is private (its only callers are `session.rs` and its child `session/reset.rs`); the Generic skip in `observe_ready` carries a one-line why comment.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (consultant session, model not exposed to the architect); developer Gemini 4 Hydrogen (Medium) on antigravity (no advisor); tester opencode-go/deepseek-v4.1-flash on OMP (advisor model not exposed).

BLOCKED/amend cycles: 0 BLOCKED; 1 amendment (Amendment 1, after the tester pass and the design read).

Origin: the spec was not a `cs` finding. It fixes a defect found while working: a peer start or reset is announced as work by an activity watcher with short thresholds, so the team file kept `working_after = 35s`. The architect drafted the first version without checking the 10 s settling tail; the owner pointed out the symptom (notices on agent start-up when thresholds are lowered).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the first draft cannot go green: the 10 s `ACTIVITY_QUIET` tail after every not-ready-to-ready transition announces working at the reset end and idle ten seconds later, even when the reset itself is ignored | spec rewritten: a calm stamp at the ready latch and at the reset end, so short thresholds work |
| draft review | consultant | the first draft's fallback pin (`Request::List` ACTIVITY `busy`) exercises `session_activity_cause`, not `session_working` | dropped |
| second draft review | consultant | stamping the latch for every harness breaks `heartbeat_and_activity.rs:254` deterministically and `broker/agy.rs:629` depending on the poll phase (both encode the start artifact) | stamp only for non-Generic harnesses; `:629` amended (`sleep 14`, deadline 40 s) |
| second draft review | consultant | `Mutex<Option<Instant>>` would nest a lock under the state lock; stamp ordering at the reset end and first-latch-only were unstated | `AtomicU64` nanoseconds since `started`; both rules written into section 3 |
| second draft review | consultant | the Agy pin could not use the `kill_and_down.rs` fake-agy seam; the in-process path in `tests/broker/agy.rs` runs the activity watcher | pin 2 moved to `tests/broker/agy.rs`; `kill_and_down.rs` out of scope |
| tester pass | tester (deepseek-v4.1-flash) | spec section 5 names the wrong killers: the `exit_code` mutant is killed by `status_reporting::exited_never_ready_team_member_is_not_starting` and the Generic-exemption mutant by `status_reporting.rs:147`, not by the running-activity pins | corrected in Amendment 1 |
| tester pass | tester (deepseek-v4.1-flash) | the stamp-after-clear mutant survives (a few instructions against a 1 s poll) | recorded as an expected survivor |
| tester pass | tester (deepseek-v4.1-flash) | pin 1's `a2amx messages` check is vacuous (it prints a subject table, never a body) | removed in the fix round |
| architect review | consultant | both negative pins lacked a positive control and relied on a fixed wait (about 3 s margin under load); the spec said the old-code failure is a working notice, it is an idle notice | positive control added to both pins (first and only `- p:` line is the working one); spec corrected in Amendment 1; verified red on `git archive HEAD` |
| architect review | consultant | `stamp_calm_from` visibility; the Generic skip had no why comment | made private; comment added (the architect shortened the comment and removed its test line number) |
| after tester pass | developer (self-reported) | an unrelated timing flake in `tests/relay` `pairing::gateway_run_pair_binary_prompts_and_writes_record` under load on one run | full rerun clean (1552 passed); recorded as a pre-existing flake |
| tester rerun | tester (deepseek-v4.1-flash) | its own report counted mutant kills wrongly and overstated pin 2: Agy pin 2's control `- p: working` comes from the not-ready branch (the screen clear makes the Agy composer disappear), so its kills show the latch-tail rule, not the last-change detection; pin 1 exercises both | tester sent a correction (FYI m_9952); recorded here, no change to the pins |
| push gate | architect (cs delta) | `Session.spawn` (pre-existing Large Method) grows from 118 to 119 lines by the one `calm_from` initializer; the whole-tree count stays 828 (not lowered) | accepted: the field is required by the fix and `spawn` is outside this spec's scope; the split of `spawn` belongs to the commands/session batch |

Mutation result: 10 mutants M1-M10; 9 killed, 1 survivor (stamp after the `resetting` clear, equivalent at a 1 s poll).

Engineering note (cs-driven vs engineering): this is a defect fix, not a metric move. The cost accepted: real work within 10 s after a non-Generic ready latch or after a reset is detected up to 10 s late.
