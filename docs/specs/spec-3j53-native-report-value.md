# Spec 3j53: what an OMP session reports about itself is one value

## 0. Status

LOCKED after the consultant's pre-lock review (m_12653). Context id `a2amx-native-report-3j53-2026-12-11`. Base: `6dfa6bb`,
tree `16c6c6ff46add2cb7f1a2cdeb535a4f1eb90afea`, baseline `target/scratch/base-3j53` (`cs` 1.0.58, rules none, 801 findings: src 41,
tests 740, other 20). Scope (edit): `src/session/native.rs`, `src/session.rs` (one re-export line), `src/daemon/bridge.rs`. Does not
touch any test, `docs/` other than this spec's review record, `AGENTS.md`, `Cargo.toml`.
Public seam: the OMP bridge state frame and the reset gate (`busy` text with `ext_queue`/`ext_pending`), through
`tests/bridge`, `tests/broker/reset_diagnostics.rs`, `tests/daemon_cli/reset.rs`. No new seam. Not a public-interface change.

## 1. Why

`src/session/native.rs:47` `Session::native_state(self, idle, draft, pending, provider)` has five arguments (Excess Number of Function
Arguments). Its only caller, `bridge_frame` (`src/daemon/bridge.rs:98`), unpacks one `BridgeUp::State` frame and calls it and then
`native_diagnostics(queue, host_pending)` (`:99`) with the rest of the same frame: one report passed in two calls, six fields in
all. A parameter object for the four arguments alone would be a wrapper added to clear a finding; the report is one thing, so it
becomes one value and the two methods become one.

## 2. Change

In `src/session/native.rs` add

    /// What an OMP extension reports in one state frame, `in_flight` already adjusted for a reminder held while idle.
    pub(crate) struct NativeReport {
        pub(crate) idle: bool,
        pub(crate) draft: bool,
        pub(crate) in_flight: bool,
        pub(crate) provider: Option<String>,
        pub(crate) queue: Option<u32>,
        pub(crate) host_pending: Option<bool>,
    }

replace `native_state` and `native_diagnostics` with `pub(crate) fn native_report(&self, report: NativeReport)` whose body is the
two old bodies joined under one `self.lock()`: the `idle_since` / `reported_at` / `provider` / `idle` / `draft` / `in_flight`
assignments exactly as in `native_state`, `state.native.diagnostics = report.queue.zip(report.host_pending)` before `drop(state)`,
then `self.message_notify.notify_one()` once. Re-export `NativeReport` next to `NativeGuard` in `src/session.rs:31`. In
`src/daemon/bridge.rs` the `BridgeUp::State` arm keeps the `waiting_for_turn` comment and line and calls
`session.native_report(NativeReport { idle, draft, in_flight: pending && !waiting_for_turn, provider, queue, host_pending })`;
the `native_diagnostics` call goes. `native_provider` stays. Field names and the `NativeSlot` struct are unchanged.

Order of effects: one lock; the diagnostics are now set before `notify_one` instead of after it, so a reader never sees the new
state with the old diagnostics. This is the only observable difference and it removes a torn read; no message text, code or
order of delivery changes. A rejected frame leaves nothing (the arm cannot fail).

## 3. Claims about existing code (read this turn unless marked)

| Claim | Basis |
| --- | --- |
| `native_state` has one caller, `bridge.rs:98`; `native_diagnostics` one caller, `bridge.rs:99`; no test names either | read, grep over `src` and `tests` |
| `diagnostics` is read only at `src/session/reset.rs:55-60` (format `ext_queue`/`ext_pending`) | read |
| `native_diagnostics` does not notify; `native_state` does | read, `native.rs:47-66,72-75` |
| `diagnostics` is also written by `NativeGuard`'s `Drop` (`native.rs:167`, sets `None`); this spec does not touch it | read (consultant) |
| CodeScene reports exactly one src finding on `native.rs` (line 47, Arguments = 5) | read, `target/scratch/base-3j53/findings.tsv` |

## 4. Out of scope

Renaming `NativeSlot` fields, `is_busy`, the bridge protocol (`BridgeUp`), tests, other `src/session` files, candidate rows.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. Count compare against `target/scratch/base-3j53`: the `src/session/native.rs` Excess Number of Function Arguments row gone, no added key.
3. `git diff --stat` names only the three scope files; `grep -rn "native_diagnostics\|native_state" src tests` matches nothing.
4. Mutation pass (tester; scratch snapshot; bounded; narrow-then-full per spec 3j51 Amendment 1; none touches `exe`/`current_exe`, all isolated). Expected killers (consultant, read):
   - M1 `idle_since` set only when `None` (drop the `|| idle != report.idle` half): EXPECTED SURVIVOR, a pre-existing gap on diagnostic text, not on delivery or security. The only transition check is `tests/broker/reset_diagnostics.rs:204` (`idle_for <= 1` after a 1100 ms sleep at `:173`), which `as_secs` truncation lets pass. Ledger row in `docs/verification-debt.md`, gap, closed by asserting `idle_for=0` after a transition or sleeping at least 2 s. The tester confirms the survival on the narrow and then the full run.
   - M2 `diagnostics` always `None`: `reset_diagnostics.rs:105,:146`.
   - M3 `draft` and `in_flight` swapped: `reset_diagnostics.rs:83` (`reset_diagnostic_busy_names_native_flags`) and `:322`.
   - M4 `provider` not stored: `tests/quota/omp_usage_daemon.rs` `list_and_list_agents_report_omp_usage_percentages` (about `:165`) and `send_message_uses_recipient_omp_provider_quota` (`:232`).
   - M4b `provider` stored only when `Some` (a frame without a provider no longer clears it): `omp_usage_daemon.rs:219` ("provider omission did not clear List quota").
   - M5 `notify_one` removed: EXPECTED SURVIVOR, no seam (delivery falls back to its one-second pass); ledger row like `deliver_head` and `mark_down`.
   - M6 `queue.zip(host_pending)` replaced by `host_pending.map(|p| (0, p))`: `reset_diagnostics.rs:105,:146,:147`.
   Take `Instant::now()` after the lock exactly as `native_state` does. In `bridge.rs` the wire field `pending` becomes the report's `in_flight`.
