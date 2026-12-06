# Spec 3j9: the first Discord heartbeat's delay can be set, so its tests stop racing a random draw

## 0. Status

ACCEPTED (implementation committed with this record). Locked after consultant review (section 7). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j9-2026-12-06`. Developer plan file: `target/scratch/3j9/plan.md` (the architect's `/tmp` is private to its session).
Developer: junior (one field, one parameter, three test edits; the design is fixed below).

**Scope (may be edited):**
- `src/discord.rs` (`DiscordConfig`: the field, its default, its `Debug` line);
- `src/discord/watch.rs` (`Heartbeat::start` and its one caller);
- `tests/common/fake_discord.rs` (one new helper, `ws_config`, section 3.4);
- `tests/discord/gateway_backlog.rs` (the flaky pin, one new pin);
- `tests/discord/config.rs` (one assertion on the default).
- `docs/verification-debt.md` is the architect's (it narrows the "`Heartbeat::start` jitter" row when this lands).

**Does not touch:** every other source and test file, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (no user-visible change: `None` keeps today's behaviour), `.semgrep/`, `scripts/`.
Public test seam: `DiscordConfig` and `Discord::watch()` against `ws_fake`, as the other discord tests do.

## 1. Why

The pin `server_heartbeat_request_without_ack_ends_in_zombie_close` (spec 3j6, fix request 1) fails in about one isolated run in seven (the architect saw 2 of 6, the consultant 2 of 12 and 2 of 15): `Heartbeat::start` delays the first heartbeat by `interval * f`, where `f` is the sub-second nanoseconds of the wall clock, uniform in `[0, 1)`. When `f` is small (below about 0.14 at interval 500 ms, so the timer fires within a few tens of milliseconds of the READY write) the timer wins against the server's op 1, so the first frame the fake reads is the timer's heartbeat and the op 1 answer is the second: the pin sees text where it expects a close. The consultant's reading is that the loopback latency between the fake's two small back-to-back writes is tens of milliseconds (probably Nagle with delayed ACK; not traced), so the race window is not about 1 ms and a delay of 10% of the interval would not be safe. The race is the random draw itself; no timing change of the test can remove it.

A senior developer would make the one random input an explicit setting that tests can fix, with the random draw kept as the default, rather than add retries or sleeps to the test.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `Heartbeat::start(interval)` is called once, from the connection setup right after the client sends identify and before READY arrives, and draws `f` from `SystemTime` subsecond nanos (0 when the clock is before the epoch). | `src/discord/watch.rs:201-208`, `:351-361` | read |
| The failing pin builds its client with `discord_for_ws(&fake.url, "123")`, so it has no `config` variable to set a field on; the helper sets five config fields and wraps `Discord::new`. | `tests/discord/gateway_backlog.rs:243`, `tests/common/fake_discord.rs:269-275` | read |
| The pin fails with `got Text({"d":1,"op":1})` at `gateway_backlog.rs:238` when the timer wins the race. | `tests/discord/gateway_backlog.rs:213-247` | probed (2 of 6 isolated runs on 2026-12-06 by the architect, 2 of 12 and 2 of 15 by the consultant) |
| `DiscordConfig` is built by `DiscordConfig::new`; tests set fields by assignment; no struct literal outside `new`. Its `Debug` prints the token as `<redacted>` and lists every other field. | `src/discord.rs:13-64`, `tests/common/fake_discord.rs:450` | read and probed (grep `DiscordConfig {`) |
| Other tests that run the random jitter (`gateway_session.rs:4` expects a heartbeat before READY at interval 100; `gateway_queue.rs:81` counts ACKs) behave the same under `None`, so nothing else depends on the change. | `tests/discord/` | read (consultant) |
| `tests/discord/config.rs::defaults_use_discord_gateway_and_api` asserts the other defaults but not this one. | `tests/discord/config.rs:4-11` | read |

## 3. Target shape

1. `DiscordConfig` gets `pub first_heartbeat_delay: Option<Duration>`. Doc comment: the wait before the first heartbeat; `None` waits the heartbeat interval times a fraction drawn from the clock (Discord's jitter rule, and the only value outside tests). `new` sets `None`; the `Debug` impl lists it. A `Duration` has no invalid values, so there is no clamp, NaN or overflow case.
2. `Heartbeat::start(interval: Duration, first_delay: Option<Duration>)`: the timer sleeps for `first_delay.unwrap_or_else(|| interval.mul_f64(clock_fraction))`, with the clock draw staying exactly as it is today (moved into a private `fn clock_fraction() -> f64` only if the closure would be longer than the call it replaces). The call site passes `config.first_heartbeat_delay`.
3. `tests/common/fake_discord.rs`: `pub fn ws_config(url: &str, guild: &str) -> DiscordConfig` holds the five lines `discord_for_ws` has today, and `discord_for_ws` becomes `Discord::new(ws_config(url, guild))`. No other behaviour change; every existing caller keeps working.
4. The flaky pin builds `let mut config = ws_config(&fake.url, "123"); config.first_heartbeat_delay = Some(Duration::from_millis(250));` then `Discord::new(config)` (its fake's interval stays 500 ms). No other change to its assertions.
5. One new pin in `tests/discord/gateway_backlog.rs`, `first_heartbeat_waits_the_configured_delay`: fake interval 400 ms, `first_heartbeat_delay = Some(300 ms)`; the fake records the time from its receipt of the identify frame to the first heartbeat frame it reads; the test asserts the elapsed time is at least 250 ms and at most 550 ms. The window is chosen so that the delay removed (zero) fails the lower bound and a delay doubled (600 ms) fails the upper bound, with 200 ms of headroom for a loaded machine.
6. `tests/discord/config.rs::defaults_use_discord_gateway_and_api` gains `assert_eq!(config.first_heartbeat_delay, None);` so a default of `Some(..)` fails.

## 4. Behaviour preservation and mutation plan

`None` is today's code path bit for bit. For the tester:

- `Some` ignored (always the clock draw): killed by the new pin, probabilistically (a draw in `[0, 400)` ms fails the 250 ms lower bound in about 62% of runs) and by the flaky pin (about one run in seven); the tester repeats the new pin 20 times against this mutant and reports the count.
- delay replaced by zero; delay doubled: killed by the new pin (lower and upper bound).
- `new` sets `Some(Duration::ZERO)` instead of `None`: killed by the config assertion.
- default branch `unwrap_or_else(clock draw)` replaced by `unwrap_or(Duration::ZERO)` or `clock_fraction` fixed at 0.0: survives every test (no seam for the clock). This is the narrowed verification-debt row, class no seam, closed by an injectable clock only.
- the `Debug` line removed: unobservable (nothing asserts the list); record it as such.
- What the spec does not say: a `Some` larger than the interval is allowed (the caller sets a delay; the heartbeat just starts later).

## 5. Order of work, and acceptance

1. Evidence first: on the current tree run `cargo test --test discord gateway_backlog::server_heartbeat_request_without_ack_ends_in_zombie_close` repeatedly until it fails, at most 40 runs, and report the count (the consultant measured about 14% per run, so a miss is under 0.3%). Then make the change.
2. Show 30 consecutive green isolated runs of the flaky pin and 5 consecutive green runs of the whole `cargo test --test discord` (the pre-change rate makes a 30-run green streak by chance about 1%).
3. `cargo test --test discord`, then the whole `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/discord.rs src/discord/watch.rs tests/common/fake_discord.rs tests/discord/gateway_backlog.rs tests/discord/config.rs`: no new `warn:` line (compare with the same command on a scratch copy of the files at the base commit; this spec's `tests/discord/gateway_backlog.rs` and `src/discord/watch.rs` have no baseline warn).
5. `git status --short` shows only the assigned files.

## 6. Out of scope

Any other timing pin, a clock abstraction (the narrowed debt row needs one), the other random draws of the project.

## 7. Review record (pre-lock)

Consultant findings, all accepted: (F1) the seam does not close the verification-debt row, because the default branch stays unpinned: the row is narrowed, not removed, and the surviving mutants are in section 4; (F2) the flaky pin has no `config` to set, so a `ws_config` helper is added in `tests/common/fake_discord.rs` and put in scope; (F3) `Option<f64>` carries a clamp and NaN question that cannot be pinned, so the field is `Option<Duration>`; (F4) the red evidence "1 of 10" misses about one time in four at the measured rate, so it is "until it fails, at most 40"; (F5) the race window is tens of milliseconds, stated in section 1, and the pin delay is 250 ms; (F6) the new pin measures from the identify and has fixed 250 to 550 ms bounds, and the repeat count for the probabilistic mutant is stated; (F7) the default is pinned by a config assertion; (F8) the plan file moves under `target/scratch/`; (F9) the tree commit and the `Debug` wording are corrected.

## 8. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft | architect | The draft claimed the seam closes the verification-debt row; it closes only the `Some` path | consultant F1: row narrowed, not removed | engineering |
| Draft review | consultant | Eight further findings (flaky pin had no `config`; `Option<f64>` carried an unpinnable clamp; red evidence too weak for a 14% failure rate; ambiguous time origin; default unpinned; private `/tmp` plan path; wrong tree sha) | all absorbed (section 7) | engineering |
| Tester pass | tester | Gap: the new pin could not tell the configured delay from the interval (fake interval 400 ms inside the 250-550 ms window) | fake interval 800 ms (fix request 1) | engineering |
| Tester pass | tester | Gap: nothing pinned the cadence after the first heartbeat (`Heartbeat::sent` re-arming with the first delay survived) | pin `heartbeat_after_the_first_repeats_every_interval` (fix request 1) | engineering |
| Tester pass | tester | Spec silent on whether the delay applies on every connection (each connection and resume takes it) | one doc sentence on the field | engineering |
| Tester pass | tester | Survivors: `Debug` line (unobservable), `ws_config` `stable_after` line (unobservable), `None` default draw (no seam) | ledger rows in `docs/verification-debt.md` | engineering |
| Tester pass | tester | `gateway_backlog::backlog_drains_in_arrival_order` failed once (Fatal 4004) in a mutant run; 0 of 6 baseline and 5 of 5 reruns green | not reproduced; recorded as a possible timing flake to watch | engineering |

Result: the flaky pin passes 40 of 40 isolated runs (tester) and 30 of 30 (developer), from about 1 in 7 failing before; `cargo test --test discord` 43 passed, 8 of 8 consecutive runs (architect). Developer's full `cargo test` 1861 passed before fix request 1. `src/discord.rs` keeps one baseline cs warn (String Heavy Function Arguments, not in this spec's scope).
