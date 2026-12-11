# Spec 3j54: a test pins that an idle transition resets the idle-since timestamp

## 0. Status

LOCKED after the consultant's pre-lock review (m_12692). Context id `a2amx-native-report-3j53-2026-12-11` (continues spec 3j53,
whose M1 survivor this closes). Base: the commit that holds this spec (HEAD `41d33a9` plus this file). Scope (edit):
`tests/broker/reset_diagnostics.rs` only, the number on line 172. Does not touch any `src/` file, any other test, `docs/`,
`AGENTS.md`, `Cargo.toml`. Test-only, no seam. Not a public-interface change.

## 1. Why

Spec 3j53's tester mutant M1 (`src/session/native.rs`, `native_state`: `idle_since` is set only when it is `None`, dropping the
`|| state.native.idle != report.idle` half) survived the full suite. In
`reset_diagnostic_native_timing_survives_reconnect` the bridge reports `idle: false`, the test sleeps 1100 ms (line 172), then
reports `idle: true` and asserts `timing_seconds(&second, "idle_for=") <= 1` (line 204). The daemon prints `idle_for` in whole
seconds (`as_secs`), so under M1 the stale timestamp is about 1.1 s old and prints `1`, which passes. The overseer (Majel, m_12687)
refused a ledger waiver and asked for a focused test-only close.

## 2. Change

In `reset_diagnostic_native_timing_survives_reconnect` change `Duration::from_millis(1100)` on line 172 to
`Duration::from_millis(2100)`, and nothing else: line 224's sleep, every assertion and every other test stay as they are. With the
longer sleep a mutant that never resets `idle_since` reports `idle_for` of at least 2 after the transition and fails the existing
`<= 1` assertion; the unmutated code reports 0 and passes with a margin of one second for the poll. The earlier `>= 1` assertion
(first reading, `idle_for` since the first frame) still holds. The test takes one second longer.

## 3. Order of effects

None beyond the test's own daemon and bridge, as before.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| line 172 is the first sleep, between the `idle: false` frame and the `idle: true` frame in this test; line 224 is a different sleep, before the reconnect reading | read, `tests/broker/reset_diagnostics.rs:155-230` |
| `idle_for` is formatted in whole seconds | read (consultant, spec 3j53), `native_timing` |
| `NativeGuard::drop` keeps `idle` and `idle_since` (the reconnect report is `idle: false` again), so the third reading at `:275` measures from the `idle: false` frame at `:206` | read (consultant), `native.rs:162-173` |
| under M1 `idle_since` stays at the first frame's `Instant` | read, `native.rs:59-60` |

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git diff --stat` names only `tests/broker/reset_diagnostics.rs` and shows 1 insertion and 1 deletion.
3. CodeScene compare against `target/scratch/base-3j54`: no change, no added key.
4. Mutation pass (tester; scratch snapshot; bounded; narrow-then-full per spec 3j51 Amendment 1; isolated, none touches `exe`/`current_exe`):
   - M1 (drop the `|| state.native.idle != report.idle` half in `native_state`): must be KILLED by `cargo test --test broker reset_diagnostic_native_timing_survives_reconnect`.
   - M1b (set `idle_since` on every report): expected to be killed by the third reading, `reset_diagnostics.rs:275` (`idle_for >= 1` after the reconnect, which M1b would reset to 0); the first reading at `:183` cannot kill it. Report the killer.
   - Run the test five times unmutated and report any flake.

Not chosen: the consultant's alternative of keeping the 1100 ms sleep and adding `assert!(second < first)`; it is equally sound, but the one-number change is the smaller diff and keeps the existing assertion as the pin. `== 0` is rejected (flakier, kills nothing extra).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer: none (the architect made this one-number test change directly, the tiny-change exception); tester openai-codex/gpt-5.6-luna (omp). BLOCKED/amend cycles: 0. The power outages interrupted the tester's first pass; its result was kept because the saved plan and the checks rerun by the architect agree.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the spec named the first reading (`:183`) as the killer of M1b; only the third reading at `:275` can kill it | spec section 4 and acceptance 4 corrected before the lock |
| draft review | consultant | the spec asked for the largest `idle_for` after the transition, which `as_secs` always prints as 0 | dropped from the report request |

Tester pass: M1 killed at `reset_diagnostics.rs:204` (`idle_for=2s`), M1b killed at `:275` (`idle_for=0s`), M1 against the old 1100 ms test survived as expected, five unmutated runs green, full `cargo test` rc=0. Architect, on the checkout with the file restored by checksum: M1, M1b and M1c (reset only when the new report is not idle) all killed by the named test; `cargo fmt --check`, `git diff --check`, `cargo clippy --all-targets -- -D warnings` clean; whole-tree CodeScene 800 to 800, no changed or added key. Tag: `engineering`.
