# Spec 3iu: split `relay::run` and `relay::pair` into named steps

## 0. Status

LOCKED after consultant review m_10621 (applied: the initial-sync and fatal-close seams, literal-set normalization, mutation-plan fixes; no rule of the target shape changed). Context `a2amx-3iu-relay-split`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base the commit that carries this spec.

Scope (may edit): `src/relay.rs` (`run`, `pair`, and the new items of section 2); `tests/relay/` (new pins of section 3 in the existing themed files, or a new `tests/relay/<theme>.rs` module registered in `tests/relay/main.rs`); `docs/verification-debt.md` only if a row is needed.
Does not touch: `pair_only`, `connect_control`, `Relay::event`, `sync`, `pump`, `send_pieces`, `reconnect_if_due`, `mark_broken`, `member_check`; `src/gateway.rs`, `src/discord*`, `src/relay_files.rs`, `src/commands/gateway.rs`; public items (`Io`, `PairIo`, `load`, `run`, `pair_only` keep their signatures).

## 1. Why

`cs check src/relay.rs` scores 8.85 with five findings, all in two functions. `run` (line 29: Complex Method cc 12, Large Method 87 lines, Bumpy Road 2 bumps, Complex Conditional at line 114) does five jobs in one body: connect, resolve the paired author (pairing or the stored record), build the `Relay`, run the startup sync, and drive the select loop whose two tick arms each hold a reconnect, a state test and a failure branch. `pair` (line 334, cc 9) waits for the code in the control channel and then validates the author and asks for confirmation, in one body.

Rejected: a `Relay::new` constructor taking the pieces (it has five arguments: the probe scored it with an Excess Arguments finding, and the struct literal in `run` reads as plainly); a `Tick` enum or trait per arm (five arms of one loop, no reuse); moving the loop into a new module (it is the relay, `docs/architecture.md` names `relay` as the loop owner).

## 2. Target shape

Behavior, order of side effects and every output byte stay the same; the startup order is connect daemon, build Discord, `connect_control`, pairing or stored author, build the relay, initial sync, the `gateway ready` line, then the loop.

- `run` keeps its signature. Body: connect to the daemon, build Discord, `connect_control`, `match io.pair.take()`: with a `PairIo`, `pair(..)` then the same `paired with Discord account {}; starting the gateway (Ctrl-C stops it)` announcement and the user id; without, `stored_author(&loaded)?`. Then the `Relay` struct literal as today, `relay.initial_sync().await`, the unchanged comment and `eprintln!("gateway ready")`, `relay.serve(watch, io.stop).await`.
- `fn stored_author(loaded: &Loaded) -> anyhow::Result<String>` (tagged engineering: it names the stored-pairing lookup and keeps the two arms of the `match` parallel; the weakest helper, kept on purpose): the stored pairing's user id; error `not paired; run with --pair`.
- `Relay::initial_sync(&mut self)`: `sync`; on error the existing warn (`initial gateway sync failed`) and `mark_broken`; the section 2.5 comment moves with it.
- `Relay::serve(&mut self, watch: Watch, stop: Pin<Box<dyn Future<Output = ()> + Send>>) -> anyhow::Result<()>`: builds the three intervals with `MissedTickBehavior::Delay`, then loops a `tokio::select!` whose arms are: a Discord event (`self.event(event)`, or `bail!("Discord gateway stopped: {error}")`), the sync tick (`self.sync_tick()`), the idle tick (`self.idle_tick()`), the member tick (`self.member_check()`), stop (`return Ok(())`). The `Wake` enum goes.
- `Relay::sync_tick` and `Relay::idle_tick`: `reconnect_if_due`, then `if self.is_serving() && let Err(error) = <sync | pump>().await`, then `mark_broken` and the existing warn text (`gw sync failed; marking daemon broken`, `gw pump failed; marking daemon broken`).
- `Relay::is_serving(&self) -> bool`: `!paused && !broken`.
- `pair` keeps its signature: the already-paired warning, the code and its announcement, `await_code`, the author-is-an-ID check, the prompt, the confirmation, the write. Unchanged texts.
- `async fn await_code(watch: &mut Watch, control_channel: &str, code: &str) -> anyhow::Result<String>`: waits at most ten minutes for a control-channel message whose trimmed text equals the code and returns its author; a watch error is `Discord gateway stopped: {error}`; a timeout is `pairing timed out`.

Probe (text only, `cs check` without compiling): the file scores 10.00 with no findings (`target/scratch/3iu-probe/relay.rs`, removed after lock). The probe was not compiled: `stop` as `Pin<Box<dyn Future..>>` is polled with `stop.as_mut()` inside `select!`, the `if .. && let` chain is edition-2024, and `.map(|pairing| pairing.user_id.clone())` replaces the old clone of the whole `Pairing`; the developer makes the borrow or syntax adjustments without changing behavior. Every new function gets a one-line doc comment only where the why is not obvious.

## 3. Pins

Existing tests cover the behavior through the real relay: start, sync and stop `relay_starts_syncs_control_channel_and_stops`; the unpaired error text `unpaired_relay_refuses_without_pairing_record`; pause and `is_serving` `member_limit_pauses_inbound_and_resumes_at_limit`, `member_pause_holds_agent_delivery_and_channels`; broken connection and reconnect timing `daemon_down_answers_only_the_paired_author_and_reconnects_after_restart`, `reconnect_waits_for_configured_interval`; pump failures `failed_outbound_post_reports_undeliverable`, `failed_channel_creation_reports_undeliverable`; the old-record warning and replace prompt `pairing_existing_record_warns_replaces_and_announces_after_write`; invalid author `pairing_rejects_invalid_author_before_confirmation_or_write`; declines (`pair_only_decline_does_not_write_pairing`, `pairing_decline_preserves_existing_record_and_has_no_success_announcement`, `pairing_false_confirmation_writes_no_record`); the binary run and ready line `gateway_run_pair_binary_prompts_and_writes_record`; no ready line for `pair_only` `pair_only_pairs_without_sync_or_ready_line` (consultant read).

Characterization pins to write first (green on the base), by the seams the consultant found:

1. `a_failed_initial_sync_leaves_the_relay_running_and_unreachable`: a start with the daemon stopped fails before any sync (`Client::connect_gateway` at the top of `run`), so that is not the seam. The seam: `ensure_category` and `ensure_text_channel` GET before they POST (`src/discord.rs:180-211`), so with the control channel already created (a first run, or pre-seeded in `FakeDiscord`) and `set_fail_channel_creates(true)` (`tests/common/fake_discord.rs:645`), a second run passes `connect_control`, fails the initial sync on a new category, stays up, and a message from the paired author gets the unreachable line. Template: `failed_channel_creation_reports_undeliverable` (`tests/relay/outbound_and_reconnect.rs:108`, confined daemon, skips when none). It kills "`initial_sync` skips `mark_broken`".
2. `a_fatal_discord_close_ends_the_run`: `Watch` turns close codes 4004 and 4010-4014 into a sticky `Fatal` (`src/discord/watch.rs` `classify_close`); `FakeDiscord::close_gateway` sends a transient close, so a relay test points `fake.discord_config().gateway_url` at a `ws_fake` (`tests/common/fake_discord.rs:201`; the close frame is as in `tests/discord/gateway_session.rs:7-57`) that sends hello, reads identify, sends READY and then `Close(4004)`, with the `FakeDiscord` HTTP side kept for the member count and channels. `run` returns an error containing `Discord gateway stopped:`.
3. `a_fatal_discord_close_ends_pairing`: the same ws_fake with `pair_only` (or `run` with `pair: Some`), the same error before any code is posted.
4. If no existing test posts the code with surrounding whitespace, or posts another message before the code, add `pairing_accepts_the_code_with_surrounding_whitespace` and `pairing_ignores_other_chatter_before_the_code` (the developer reads `tests/relay/pairing.rs` first and adds only what is missing).

No seam (to `docs/verification-debt.md` by the architect): the ten-minute pairing timeout (a literal on real time), and the `pairing timed out` text.

Mutation plan (tester, scratch snapshot, every mutant under a timeout): `stored_author` returns an empty id, the error text changed, accepts a missing pairing; `initial_sync` skips `mark_broken`, skips the sync; `serve` drops `Delay` on one interval (the swap of the idle and sync arms is unobservable at test intervals, as with any select!-arm order; classified ahead), ignores the stop arm, drops the watch-error bail; `sync_tick` or `idle_tick` skip `reconnect_if_due`, run while paused, run while broken, drop `mark_broken`; `is_serving` uses `||`; `await_code` matches untrimmed text, accepts any channel, the timeout shortened or removed, returns the event's text or channel instead of its author; `pair` skips the invalid-author check, skips the old-record warning. The tester also asks what the spec does not say (a stop signal that is already ready at startup, a pairing run whose control channel receives other chatter first). Each surviving mutant named and classified; a gap on the delivery path is closed by a named test, by amendment.

### Amendment 1 (after the tester pass)

The tester's mutants M19, M27, M12, M16, M9 and M13 survived the five pins; none is pre-classified. Closed by pins (the developer writes them, the tester confirms the kills; the control-channel guard is security-relevant, the tick failure paths are the delivery path):

- `pairing_rejects_the_code_from_another_channel`: the pairing code posted in a channel other than the control channel is ignored; pairing completes only when it is posted in the control channel (kills M19).
- `pairing_ignores_chatter_from_another_author_before_the_code` (tester F7; the existing test posts the chatter and the code from the same author, so it cannot tell a removed text match from a kept one): a control-channel message from a different author, posted before the code, is not paired; the code's author is (kills M27, the text guard accepting any control-channel message). Claim in section 3 pin 4 that other chatter was already pinned is withdrawn.
- `a_failed_tick_marks_the_relay_broken_without_inbound_traffic` (one test for the sync tick and one for the idle tick if the seams differ): with no inbound message, a daemon failure during a tick marks the relay broken and the next due tick reconnects and resumes (kills M12 and M16; the developer chooses the seam: stop the daemon, wait one tick, restart it, then observe the resumed sync or pump).
- A test with different `sync` and `idle` intervals (the gateway config keys are read in `src/config.rs`; if one interval cannot be set apart from the other the developer reports it) in which only one tick can reconnect, to kill M9 and M13. If the config cannot separate them, M9 and M13 are classified unobservable at the shipped intervals and the architect records that.
- Bounded failure (tester F6): `unpaired_relay_refuses_without_pairing_record` and `a_fatal_discord_close_ends_the_run` await `run` through `settled` or a `tokio::time::timeout` so a regression fails in seconds instead of hanging; the second must not busy-loop a current-thread runtime.

- `the_initial_sync_failure_is_logged_before_the_ready_line` (tester addendum 2: M5, `initial_sync` skipping `sync`, is a gap, not unobservable): with the control channel already created and `set_fail_channel_creates(true)` and a team agent, the binary run's captured output (the seam of `gateway_run_with_trace_logs_leak_no_token`) holds `initial gateway sync failed` before `gateway ready`.

Placement (architect, after the whole-tree count came out one over): `tests/relay/outbound_and_reconnect.rs` (682 lines) gained two warnings from pins 1 and 2, so the developer moves those two pins out of it into a new `tests/relay/startup_failures.rs` (registered in `tests/relay/main.rs`; it also takes the M5 pin and the tick-failure and reconnect-interval pins above), and the new pairing pins go into a new `tests/relay/pairing_guards.rs` (pins 3 and 4 may stay in `pairing.rs`, which went down one warning). Shared helpers (`spawn_relay`, `fatal_close_ws`) stay in `tests/relay/main.rs`. Whole-tree bound: 775 or fewer measured against a clean `HEAD` baseline of 780 (the tester's 776 came from the two warnings in the grown test file).

Survivors left, classified: a dropped `Delay` on the sync interval (M6) and the removed ten-minute timeout (M21) have no seam; the idle and sync arm swap (M26) is unobservable.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass (as in `AGENTS.md`); the relay tests are `cargo test --test relay`.
- `CS_DISABLE_VERSION_CHECK=1 cs check src/relay.rs` reports no warns and a score of 10.00 or the nearest the developer can reach without an artificial parameter; whole tree (`git ls-files '*.rs'` plus new untracked `.rs` files, `cs check --file-list`, count `^warn:`) is 775 or fewer (780 before; five findings gone in `relay.rs`).
- `rg -n "enum Wake" src/relay.rs` finds nothing; `rg -n "fn (stored_author|initial_sync|serve|sync_tick|idle_tick|is_serving|await_code)" src/relay.rs` finds each once.
- No user-visible text changes: the set of distinct string literals in `src/relay.rs` is identical before and after once placeholder names are normalized (`{name}` to `{}`), because inlining the author into the bind prompt (`bind Discord account {author}? [y/N]`) is forced by clippy's `uninlined_format_args` (the tester compares; the rendered output is the same).
- `git diff --stat` touches only scope files.
- Judge for readability: the architect and the consultant (design read).

## 5. Claims (read or probed before locking)

| # | Claim | Where | How |
| --- | --- | --- | --- |
| C1 | `run` has one production caller (`gateway run`, which the background launch re-executes); `pair_only` has one | `src/commands/gateway.rs:149`, `:128` | read (`rg -n "relay::run" src`) |
| C2 | the relay tests drive `run` through the public API with `FakeDiscord` and a real daemon | `tests/relay/*.rs`, `tests/common/fake_discord.rs` | read (file list and test names) |
| C3 | `Relay::paired_author` is read at `src/relay.rs:205` and `:216` (so the struct literal keeps the field) | `src/relay.rs` | read |
| C4 | a `Pin<Box<dyn Future + Send>>` `stop` field can be polled as `stop.as_mut()` in a `select!` arm of a `&mut self` method | `src/relay.rs:101` today (in `run`) | read; the developer compiles |
| C5 | no ledger row concerns `src/relay.rs` (the one `relay` hit is `ChannelRelay` in `src/mcp.rs`) | `docs/verification-debt.md:26` | probed: `rg -n "relay" docs/verification-debt.md` |

## 6. Out of scope

`pair_only`, `connect_control`, the `Relay` event and sync methods, the Discord and gateway modules; a `Relay::new`; any text change.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Sonnet 5.5-family peer (design read; pre-lock model not confirmed); developer (senior) Gemini 4 Hydrogen Medium; tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 BLOCKED (M16 has no test-only seam, adjudicated as no seam); 1 amendment (pins for surviving mutants).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft | architect | the probe `Relay::new` had five arguments (Excess Arguments); the draft claimed the initial-sync pin had no seam | struct literal kept; the seam exists (pre-created control channel plus `set_fail_channel_creates`), pin added |
| implementation | developer | new pins grew `outbound_and_reconnect.rs` from 9 to 11 file-level warnings | pins moved to new themed modules `startup_failures.rs`, `pairing_guards.rs`; the file is back at HEAD |
| tester pass 1 | tester | gaps: M19, M27, M9, M13, M5 and the fatal close during pairing had no killing pin | amendment 1 pins written by the developer; killed 5 of 5 in re-pass |
| tester pass 1 | tester | the tester's own claim that chatter from another author was already pinned was false (a same-author test exercised the path without distinguishing M27) | corrected by its addendum; `pairing_ignores_chatter_from_another_author_before_the_code` added |
| tester pass 1 | tester | M12 and M16 (`mark_broken` dropped in a tick) survived: the other interval's immediate first tick masked them | tick pins rewritten (exact control reply, pre-queued outbound, post-restart tick-only effect, no Discord inbound); M12 now dies 5 of 5 |
| tester pass 1 | tester | M8 (watch-error bail removed) hung: the busy loop starved the test's own timeout on the shared runtime | `spawn_relay_on_thread` and `settled_rx`: the relay runs on its own thread and runtime; M8 and M3 fail at 15 s, no orphan |
| tester pass 2 | tester | M16 still survived about 1 run in 8: the sync first tick can run only after the outage and mark the relay broken, and no test can observe that tick beforehand | BLOCKED by the developer with an instrumented trace; architect classified M16 no seam (verification-debt row); the pin stays and carries a comment saying what it proves |
| tester pass 2 | tester | the tester's first proposed fix (pre-outage agent plus channel gate) would not have worked (the first tick has already run at sync=60s) | withdrawn by the tester's correction before assignment |
| architect | architect | the baseline count was trusted from claims (developer 781, tester 776 against 775) | measured on a clean `git archive HEAD` copy; 780 at HEAD, 774 with the diff |
| design read | consultant | a moved comment in `initial_sync` said "setup above" and pointed at `run` | reworded |
| design read | consultant | `spawn_relay_on_thread` had no why-comment and could be merged away; the idle-tick pin's name over-claims what it pins | why-comment added; comment on the pin points at the debt row |
| design read | consultant | nits left open: the capture-the-code block is repeated in `pairing.rs`; `seed_control_and_fail_new_channels` inlines what `wait_for_channel` does; a hand-rolled poll loop and unexplained sleeps in the sync-tick pin | recorded, not fixed (follow-up) |

Changes tagged engineering: `run`'s `match io.pair.take()`, `stored_author`, `Relay::initial_sync`, `Relay::serve` (the `Wake` enum removed), `sync_tick`, `idle_tick`, `is_serving`, `await_code` returning the author. No cs-driven-only change; the consultant confirmed none reads worse. Surviving mutants: M16, M6, M21 no seam (verification debt); M26 unobservable (arm order of a non-biased `select!` does not change the mapping).
