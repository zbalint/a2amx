# Spec 3j53: what an OMP session reports about itself is one value

## 0. Status

LOCKED after the consultant's pre-lock review (m_12653); relocked with Amendment 1 after the consultant's second review (m_12672). Context id `a2amx-native-report-3j53-2026-12-11`. Base: `6dfa6bb`,
tree `16c6c6ff46add2cb7f1a2cdeb535a4f1eb90afea`, baseline `target/scratch/base-3j53` (`cs` 1.0.58, rules none, 801 findings: src 41,
tests 740, other 20). Scope (edit): `src/session/native.rs`, `src/session.rs` (one re-export line), `src/daemon/bridge.rs`, and (Amendment 1) one new test in
`src/session/tests.rs` and one backlog row in `docs/backlog.md`. Does not touch any other test, `docs/` other than this spec's review
record and that row, `AGENTS.md`, `Cargo.toml`.
Public seam: the OMP bridge state frame and the reset gate (`busy` text with `ext_queue`/`ext_pending`), through
`tests/bridge`, `tests/broker/reset_diagnostics.rs`, `tests/daemon_cli/reset.rs`. No new seam. Not a public-interface change.

## 1. Why

`src/session/native.rs:47` `Session::native_state(self, idle, draft, pending, provider)` has five arguments (Excess Number of Function
Arguments). Its only caller, `bridge_frame` (`src/daemon/bridge.rs:98`), passes three adjacent positional values of two kinds
(`idle`, `draft`, and `pending && !waiting_for_turn`, all `bool`), so a swapped pair compiles. The four values are the agent state
that gates native delivery: they mirror `NativeSlot`'s `idle`, `draft`, `in_flight` and `provider`, `native_reason` reads them to
decide delivery, and writing them is what wakes the delivery loop. The frame's `queue` and `host_pending` are display-only
diagnostics set by `native_diagnostics` under its own lock with no wake-up. So the gating state becomes one value with named
fields (`NativeReport`) and the two methods stay two, with their two lock acquisitions, the notify between them and their call
order unchanged (the overseer rejected merging them: it would change which snapshots a concurrent reader can observe). Tag:
`cs-driven` with an engineering benefit (the swap hazard above); the design read confirms the tag. The honest design would hold
this value as a `NativeSlot` field; that renames fields and touches `native_reason`, `is_busy` and `native_timing`, so it is
backlog, not this spec.

## 2. Change (SUPERSEDED by Amendment 1; kept for the record: the merged `native_report` design was rejected)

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

## Amendment 1: keep the two lock acquisitions (owner overseer, m_12666)

The owner's overseer (Majel, ordinary direction) did not accept the merged single-lock design: merging `native_state` and
`native_diagnostics` changes which diagnostic snapshots a concurrent reader can observe (the new state with the old
`ext_queue`/`ext_pending` text becomes impossible), so it is a behavior change in a refactor that must preserve behavior. The overseer chose
option A. This amendment supersedes sections 1 (rewritten above), 2 and the M-list of section 5 item 4; acceptance 1 and 2 stand and
acceptance 3 is replaced below; the claims table stands. The torn-read idea (one atomic snapshot of the state and the
diagnostics, and holding the value in `NativeSlot`) goes to one new row in `docs/backlog.md`.

Change (replaces section 2): in `src/session/native.rs` add

    /// The agent state that gates native delivery, as OMP reports it: `in_flight` is already adjusted for a reminder held while
    /// idle. The frame's display-only diagnostics go separately through `native_diagnostics`.
    pub(crate) struct NativeReport {
        pub(crate) idle: bool,
        pub(crate) draft: bool,
        pub(crate) in_flight: bool,
        pub(crate) provider: Option<String>,
    }

and make `Session::native_state` take `(&self, report: NativeReport)`; its body is unchanged except that it reads the four
values from `report` (`idle_since`, `reported_at`, `provider`, `idle`, `draft`, `in_flight` assignments exactly as today, one
lock, `Instant::now()` after the lock, `drop(state)`, then `notify_one`). `native_diagnostics(&self, queue, host_pending)` stays
exactly as it is (its own lock, no notify, two parameters). Re-export `NativeReport` next to `NativeGuard` in `src/session.rs:31`.
In `src/daemon/bridge.rs` the `BridgeUp::State` arm calls, in this order and with nothing between them,
`session.native_state(NativeReport { idle, draft, in_flight: pending && !waiting_for_turn, provider })` and then
`session.native_diagnostics(queue, host_pending)`. The two lock acquisitions, the `notify_one` between them (inside
`native_state`) and the call order are preserved; this change affects no observable behavior. A frame cannot fail in this arm, so a rejected frame leaves nothing.

Acceptance replacement: item 3's first half becomes `git diff --stat` names only `src/session/native.rs`, `src/session.rs`,
`src/daemon/bridge.rs`, `src/session/tests.rs` and `docs/backlog.md` (the review record's spec file is added by the architect's commit,
not the developer). Its grep becomes `grep -rn "native_state(" src tests` matches only the definition and the one
call in `bridge.rs` (no positional call remains; `native_diagnostics` is still defined and called). Item 2 is unchanged: the
`src/session/native.rs` Excess Number of Function Arguments row must be gone with no added key.

New test (closes M5, deterministic, no clock): in `src/session/tests.rs`, next to the existing in-crate `Session` tests, add
`native_state_wakes_the_delivery_loop`: spawn a session with `spawn_test_session`; drain any stored permit with
`tokio::time::timeout(Duration::from_millis(10), session.message_notify().notified()).await` (ignore its result); call
`session.native_state(NativeReport { .. })`; assert `session.message_notify().notified().now_or_never().is_some()` (`futures-util`
is a dependency). It uses a `pub(crate)` method, as its neighbours do (`begin_delivery`); this is the one seam the overseer is
asked to accept. Claim for the table: `tokio::sync::Notify::notify_one` stores one permit when nobody waits (documented; the
developer's passing test is the probe).

Mutants for the new diff (replace the old list; none touches `exe`/`current_exe`, all isolated). Killers (consultant, read, not run):
M1 `idle_since` set only when `None`: EXPECTED SURVIVOR, class gap on diagnostic text only (`tests/broker/reset_diagnostics.rs:204`
`idle_for <= 1` after a 1100 ms sleep at `:172` cannot tell it); not a delivery or security path; reported to the owner overseer
with the cheap closer (assert `idle_for=0` right after the transition, or sleep at least 2 s), no waiver and no ledger row without
the overseer's word; M2 the `native_diagnostics` call removed from `bridge.rs`: `reset_diagnostics.rs:103-110,:118-130`;
M3 `draft` and `in_flight` swapped when building the report in `bridge.rs`: `reset_diagnostics.rs:83,:322`; M3b swapped when
assigning in `native_state`: the same; M4 `provider` not stored: `tests/quota/omp_usage_daemon.rs:165,:232`; M4b `provider` stored
only when `Some`: `omp_usage_daemon.rs:219`; M5 `notify_one` removed from `native_state`: the new test (must be KILLED; a survivor
goes to the owner, never the ledger); M7 the `native_diagnostics` call moved before the `native_state` call in `bridge.rs`:
EXPECTED SURVIVOR, class unobservable (equivalent sequentially; only an intermediate snapshot between two synchronous lock
acquisitions differs); recorded as a design-intent decision, the overseer having rejected the change of snapshots.
M1 and M5 are reported separately in the tester's report and the review record.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer Antigravity CLI Gemini 4 Hydrogen (Medium); tester openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0; one design reversal (Amendment 1) on the owner overseer's direction.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | claims fine; M1 would survive (timing assertion), M4b missing, M5 no seam | M1 and M5 named, M4b added |
| architect review | owner overseer (Majel m_12664) | the merged `native_report` design (one lock) changes which diagnostic snapshots a concurrent reader can observe; the spec called it an equivalent refactor | architect conceded it was a behavior change; option A chosen (m_12666): keep two lock acquisitions, the notify and the call order; the merged design, its staged diff and the first tester pass (stopped by STOP, m_12667) discarded |
| amendment review | consultant | the amendment contradicted section 0, section 1 (which rejected exactly this design), the acceptance 3 grep, and said `native_state` was a wrapper; the value is a parameter object, borderline | section 1 rewritten on the gating-state rationale, tag `cs-driven` with the swap-hazard benefit, contradictions fixed |
| amendment review | consultant | M5 (`notify_one` removed) is not no-seam: a deterministic in-crate test exists | test `native_state_wakes_the_delivery_loop` added to scope (owner overseer asked to accept the `pub(crate)` seam) |
| architect review | owner overseer (m_12687) | the architect classed M7 (call order swapped) as equivalent; an order that was explicitly preserved is not equivalent because tests cannot see it | corrected: M7 is no seam (a test needs a hook between two synchronous lock acquisitions); ledger row only with the overseer's approval, pending |
| tester pass | tester | M1 (idle-since reset) survives: `reset_diagnostics.rs` asserts `idle_for <= 1` after 1100 ms | spec 3j54 (test-only) closes it, the overseer having refused a waiver |
| tester pass | tester | removing the permit-draining timeout from the new test leaves it passing with production intact | the drain is what makes M5 killable (the spec says so); not a production gap |

Mutants: M2, M3, M3b, M4, M4b KILLED by the named broker and quota tests; M5 KILLED by the new test (`src/session/tests.rs:302`), 5 of 5 runs green unmutated; M1 SURVIVED (gap on diagnostic text; closed by 3j54); M7 SURVIVED, class no seam, pending the overseer's ledger approval. Fresh checks: `cargo fmt --check`, `git diff --check`, clippy `-D warnings` clean; full `cargo test` 2,057 passed, 0 failed. CodeScene 801 to 800: the `src/session/native.rs` Excess Number of Function Arguments row gone, no added key. Backlog row G24 records the atomic-snapshot idea.
