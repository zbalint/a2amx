# Spec 3hx: function-level code health of the system-notice producers in `src/daemon/notices.rs`

## 0. Status

LOCKED. Context `a2amx-3hx-daemon-notices-health`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Behaviour-preserving refactor, test-first where unpinned. Public seams: system notices as a peer receives them over a real daemon (`tests/presence/away_notice.rs`, `tests/daemon_cli/peer_exit_watch.rs`, `tests/daemon_cli/heartbeat_and_activity.rs`).

Scope (edit): `src/daemon/notices.rs` (`Runtime::post_system`, its four callers `:242`, `:280`, `:367`, `:489`, `Runtime::heartbeat_digest` `:423`, new functions), tests only for Step A gaps: appended to `tests/presence/away_notice.rs`, and in a new `tests/daemon_cli/notice_pins.rs` (`heartbeat_and_activity.rs` has 851 lines; the new file registers in the target's `main.rs`/module list as the existing files do). Does not touch: `system_notice_blocked`, `observe_peers`, `activity_body`, `heartbeat_body`, the poll loops (except the optional `activity_changes` extraction of Step B), `messaging`, `store`, any other file.

No behaviour change: same messages inserted (sender, recipient, subject, body), same notify, same log lines (levels, fields, texts), same order of store calls.

## 1. Why

`cs check` reports on `notices.rs` (8.81): "Excess Number of Function Arguments (Arguments = 5)" on `post_system` (`:121`: `self`, recipient, kind, subject, body), "Complex Method (cc = 9)" on `heartbeat_digest` (`:423`), and file-level "Overall Code Complexity".

Rules that bind (earlier refactors): a helper that exists only to clear a finding is rejected; each new function names one domain job; no out-parameter accumulator; at most four parameters per new function counting `self`; split along contiguous runs; no suppression.

## 2. Step A: pins

Existing pins (consultant-confirmed; the developer reruns each and names it in the REPORT):

| Behaviour | Pin |
| --- | --- |
| presence notice: sender, subject, exact body, one per transition, remote sessions only | `presence/away_notice.rs`: `away_notice_body_matches_the_fixed_operator_message` (:250), `away_notice_is_fixed_and_sent_once_to_remote_sessions_only` (:134), `away_notice_is_sent_only_to_the_transitioning_session` (:55) |
| peer-exit notice: subject, sender, one per watcher, negatives | `daemon_cli/peer_exit_watch.rs`: `watching_session_receives_a_peer_exit_message` (:4), `two_watchers_each_receive_one_peer_exit_message` (:59), negatives at :118, :178, :278, :334 |
| activity notice: each transition once, sorted by name; at most one open; no notice while starting | `daemon_cli/heartbeat_and_activity.rs`: `activity_notices_report_peer_transitions_once_in_order` (:254), `held_activity_delivery_keeps_at_most_one_open_message` (:533), `starting_peers_send_no_activity_notice_until_they_work` (:420) |
| heartbeat: busy peer, queued idle peer, no digest when every peer is idle with nothing queued, at most one open | `idle_watcher_receives_heartbeat_for_busy_peer` (:4, subject and sender only), `..._for_queued_idle_peer` (:110), `idle_watcher_skips_heartbeat_for_ready_peer` (:55), `held_delivery_keeps_at_most_one_heartbeat_open` (:199) |

Unpinned, so the developer adds literal-expectation tests green on the unchanged code:

- (A) the recipient address of a notice: in `away_notice.rs` next to `:360`, assert the notice's `to` equals the session's address (name and the host as `messaging::address` builds it; check the literal against a real run).
- (B) a refused activity post leaves the tracker unchanged (`:366-380`): a daemon with `max_pending_per_recipient = 2`, a watcher started with `--deliver hold` watching peer `p`, fill the watcher's queue with two `SendMessage` requests, let `p` go working (the post is refused: queue full), cancel one queued message (`Request::CancelMessage`), then an activity notice with `- p: working (was idle` arrives for the watcher. Kills the mutants "the refusal still announces the change" and "QueueFull returns true".
- (C) the heartbeat body per-peer fields, through the watcher's screen (`stty -echo; printf '\033[?2004h'; cat`, as the pattern at `heartbeat_and_activity.rs:281`): assert `busy for` (busy peer), `, 1 queued`, `, held: `, `, last message ` and not `last message none`, and the line start `- dev (dev@` (the CLI daemon uses the real hostname, so only the prefix). Kills the mutants forcing `queued` to 0, `last_message_age` to `None`, or dropping `hold`.

Review-only (no public seam): the `open_counts` failure, the age-lookup failure, a refused heartbeat post (its result is ignored at `:489`), the internal-error arm of `post_system`, the exact log texts and fields.

## 3. Step B: target shape

- `struct SystemNotice<'a> { kind: &'a str, subject: &'a str, body: String }` and `async fn post_system(&self, recipient: &Arc<Session>, notice: SystemNotice<'_>) -> bool`: four parameters; the four callers (`:242`, `:280`, `:367`, `:489`) build the notice inline. `kind` is the log label (the exit subject is dynamic and its label is "exit event", so `kind` is not derived from `subject`). Destructure `let SystemNotice { kind, subject, body } = notice;` so the `"{kind} message queue is full"` and `"{kind} message acceptance failed"` strings stay byte-identical.
- `async fn heartbeat_peer(&self, observed: ObservedPeer, queued: u32) -> HeartbeatPeer`: one peer's digest entry including the logged message-age lookup; the log fields (`%error`, `peer = %peer.id().0`, the text) unchanged. `heartbeat_digest` keeps the blocked check, the logged `open_counts` lookup, the loop (awaiting `heartbeat_peer` sequentially in watch order, every lookup still runs when no peer is busy; the busy test reads `observed.idle` before the move) and the final test (including `|| digest_peers.is_empty()`, an equivalent but kept). Hand count: `heartbeat_digest` 8, `heartbeat_peer` 2, `post_system` 2.
- File-level "Overall Code Complexity" (mean cc above 4): the two moves above may leave the mean at 3.9 to 4.2, borderline. The developer measures `cs check src/daemon/notices.rs` after them. If the finding remains, the developer also extracts, from `activity` (`:310-352`), `fn activity_changes(peers: Vec<Arc<Session>>, trackers: &mut HashMap<String, Tracker>, thresholds: Thresholds, now: Instant) -> Vec<(String, String, bool)>` (one job: which watched peers changed activity state this tick, sorted by name by the caller as today; the `trackers.retain` stays in `activity`); four parameters. If the finding still remains the developer quotes the cs text and stops.
- Order rules: the blocked check before `open_counts` before the age lookups; `notify_one` only after a successful insert; no concurrent awaits (no `join_all`).

## 4. Out of scope

Everything in section 0's does-not-touch list, the other producers' logic, the message store.

## 5. Trust boundary

None: daemon-internal messages from the fixed system sender.

## 6. Acceptance

Baseline: whole-tree cs count 834 (after 3hw, e2552a8).

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cs check src/daemon/notices.rs
git status --short
```

- All pass; `cs check` lists no function finding on `notices.rs`; whole-tree count below the baseline; new tests add no cs warning; `git status --short` lists only the files of section 0; no suppression.
- Mutation check by the tester only (scratch `target/scratch/3hx/`, own `CARGO_TARGET_DIR`, deleted before its REPORT): (1) sender set to the recipient's; (2) `recipient_session` set to the system session; (3) `recipient_address` set to the session id (killed by pin A); (4) subject replaced; (5) body replaced by empty; (6) `notify_one` removed (killed or only slower: the tester says which); (7) kind swapped in the log (expected survivor); (8) `QueueFull` returns true (killed by pin B); (9) the internal-error arm returns true (expected survivor); (10) `queued` forced to 0 in the entry (pin C); (11) the `queued > 0` busy test removed (`:110`); (12) `last_message_age` forced `None` (pin C); (13) `hold` dropped (pin C); (14) `!idle ||` removed (`:4`); (15) `!has_busy_peer` negated (`:55`, `:4`); (16) `|| digest_peers.is_empty()` removed (equivalent, expected survivor); (17) the blocked check in the digest removed (`:199`); (18) the age-lookup error log changed (expected survivor); (19) the entries built in a different order (the body order is pinned by pin C only if two peers appear: the developer adds a second peer to pin C or reports (19) as a survivor). The tester names the killing test per mutant.

## 7. Claims

| Claim | Where | Verified how |
| --- | --- | --- |
| `post_system` at `:121` has 5 arguments; four callers `:242`, `:280`, `:367`, `:489`, all inside `notices.rs` | `notices.rs` | consultant grep and read |
| `heartbeat_digest` `:423-481` has cc 9; after the split 8 (token model reproduces today's 9) | `notices.rs` | consultant hand count |
| cs thresholds: function cc warns at 9, 4 arguments, file mean cc above 4 | cs rules-config | consultant read |
| `idle == busy_for.is_none()`, so `idle` is read in the digest and must stay | `notices.rs:49,57` | consultant read |
| no test in `tests/daemon/*` or `tests/human_inbound/*` pins notices | grep | consultant grep |
| the existing pins of section 2 | tests | consultant read |
| pins A, B, C are unpinned | grep over `tests/` | consultant grep |

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (consultant session, model not exposed to the architect); developer Gemini 4 Hydrogen (Medium) on antigravity (no advisor); tester opencode-go/deepseek-v4.1-flash on OMP (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the file-level Overall Code Complexity finding would remain after splitting the cc-9 `heartbeat_digest` alone | the spec lists the `activity` loop extraction as optional and says the finding may remain; the developer did not need it, and `cs` scores notices.rs 10.00 |
| implementation | developer | new `notice_pins.rs` added a `String Heavy Function Arguments` warning (9.68) | fix request: wrapper helpers with many `&str` arguments removed, reusing `run` and a local `assert_ok`; file 10.00 |
| tester pass | tester (deepseek-v4.1-flash) | spec section 2 pin B claims the arriving notice body contains `- p: working (was idle`; `MessageInfo` has no body and `--deliver hold` never reaches the screen, so the pin checks only the `activity` subject | claim false, recorded; the tracker-unchanged behaviour is still killed (mutant 8 and the refusal mutants), no pin change |
| tester pass | tester (deepseek-v4.1-flash) | spec section 3 calls `post_system(&self, recipient, notice)` "four parameters"; it has three | wording only, no code change |
| tester pass | tester (deepseek-v4.1-flash) | mutant 6 (`notify_one` removed) survives, only slower; mutants 7, 9, 18 (log labels, the Internal arm) survive as expected | accepted; no public seam |
| architect review | consultant | pin C named "in watch order" could not tell watch order from name order (dev sorts before peer2 either way) | the architect swapped the `--watch` order to peer2 then dev and the assertion to match; pin still green |
| architect review | consultant | the refusal pin uses a fixed sleep plus an absence check, so under load it weakens the kill of mutant 8 | accepted; no public seam for the refusal; recorded |
| push gate | architect | `cs delta` reports the pre-existing 130-line Large Method `away_notice_body_matches_the_fixed_operator_message` one line longer from pin A | accepted: the whole-tree count falls 834 to 831; the test is split in the later tests batch |

Mutation result: 19 mutants, 14 killed, 1 equivalent (16), 4 survivors (6 slower, 7, 9, 18), all expected by the spec.
