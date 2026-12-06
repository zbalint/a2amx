# Spec 3j9: the first Discord heartbeat's jitter becomes a config value, so its tests stop racing it

## 0. Status

DRAFT (pre-lock). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at `a0c2cd9`. Context: `a2amx-codescene-refactor-3j9-2026-12-06`. Plan file for the developer: `/tmp/a2amx-3j9-developer-plan.md`.
Developer: junior (one field, one parameter and two test edits; the design is fixed below).

**Scope (may be edited):**
- `src/discord.rs` (`DiscordConfig`: the field, its default, its `Debug` line);
- `src/discord/watch.rs` (`Heartbeat::start` and its one caller);
- `tests/discord/gateway_backlog.rs` (the flaky pin, one new pin);
- `docs/verification-debt.md` is the architect's (the row "`Heartbeat::start` jitter" is removed by the architect when this lands).

**Does not touch:** every other source and test file, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (no user-visible change: `None` keeps today's behaviour), `docs/`, `.semgrep/`, `scripts/`.
Public test seam: `DiscordConfig` and `Discord::watch()` against `ws_fake`, as the other discord tests do.

## 1. Why

The pin `server_heartbeat_request_without_ack_ends_in_zombie_close` (spec 3j6, fix request 1) fails in about one run in three: `Heartbeat::start` delays the first heartbeat by `interval * f`, where `f` is the sub-second nanoseconds of the wall clock, uniform in `[0, 1)`. When `f` is small the timer fires before the server's op 1 arrives, so the first frame the fake reads is the timer's heartbeat and the op 1 answer is the second: the pin sees text where it expects a close. The race is the random jitter itself, so no timing change of the test can remove it. The same missing seam is why the jitter has a row in `docs/verification-debt.md` (removing it survives every test).

A senior developer would make the one random input an explicit setting that tests can fix, with the random draw kept as the default, rather than add retries or sleeps to the test.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `Heartbeat::start(interval)` is called once, from the connection setup, and draws `f` from `SystemTime` subsecond nanos (0 when the clock is before the epoch). | `src/discord/watch.rs:208`, `:351-361` | read |
| The failing pin reads the first and the second frame after an op 1 and expects text then close 4000; it fails with `Text({"d":1,"op":1})` as the second frame when the timer wins the race. | `tests/discord/gateway_backlog.rs:213-247` | probed (2 of 6 isolated runs of `cargo test --test discord` failed on 2026-12-06) |
| `DiscordConfig` is built by `DiscordConfig::new` and its fields are set by assignment in tests; its `Debug` lists every field except the redacted token. | `src/discord.rs:13-64` | read |
| No test or source builds `DiscordConfig` with a struct literal outside `new`. | grep `DiscordConfig {` | probed |

## 3. Target shape

1. `DiscordConfig` gets `pub heartbeat_jitter: Option<f64>`. Doc comment: the fraction of the heartbeat interval to wait before the first heartbeat; `None` draws it from the clock (today's behaviour, and the only value outside tests). `new` sets `None`. The `Debug` impl lists it.
2. `Heartbeat::start(interval: Duration, jitter: Option<f64>)`: `jitter.unwrap_or_else(clock_fraction)`, clamped to `0.0..=1.0` (a NaN or negative value must not panic `Duration::mul_f64`: `f64::clamp` keeps NaN, so treat a non-finite value as 0.0). The clock draw stays as it is, moved into the `unwrap_or_else` closure or a private `fn clock_fraction() -> f64` if a closure would be longer than the call it replaces.
3. The call site passes `config.heartbeat_jitter`.
4. The flaky pin sets `config.heartbeat_jitter = Some(0.5)` (interval 500 ms, so the timer fires at 250 ms, long after the op 1 answer). No other change to its assertions.
5. One new pin in `tests/discord/gateway_backlog.rs`, `first_heartbeat_waits_the_configured_fraction_of_the_interval`: interval 400 ms, `Some(0.5)`; the fake records the time between its READY (or the end of the identify) and the first heartbeat frame; the test asserts it is at least 150 ms and arrives within 1 s. Mutant: the delay removed (`sleep(Duration::ZERO)`) fails the lower bound. This closes the verification-debt row.

## 4. Behaviour preservation

`None` is today's code path bit for bit. Mutation plan for the tester: `Some` ignored (draw always from the clock) fails the flaky pin over repeated runs and the new pin; clamp removed is unobservable with in-range values (record it as such); `jitter` multiplied by 2 fails the upper bound of the new pin only if the bound is below 800 ms (the pin's bound is 1 s: set the lower bound 150 ms and the upper 600 ms instead if the tester shows the mutant surviving).

## 5. Order of work, and acceptance

1. Show the flaky pin failing in at least 1 of 10 isolated `cargo test --test discord gateway_backlog::server_heartbeat` runs on the current tree (evidence for the plan), then make the change and show 30 consecutive isolated runs of the whole discord target green.
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/discord.rs src/discord/watch.rs tests/discord/gateway_backlog.rs`: no `warn:` line.
4. `git status --short` shows only the assigned files.

## 6. Out of scope

Any other timing pin, a clock abstraction, the other random draws of the project.
