# Spec 3j263: name what a prompt is and whether a quota report is admissible

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-3j263-reports`.
Public test seam: a real daemon and `Client` (`tests/broker`, `tests/delivery.rs`).

**Scope:** `src/daemon/reports.rs`, `tests/broker/quota.rs`, `tests/delivery.rs`. Does not touch
`src/daemon/bridge.rs`, `src/daemon/serve.rs`, `src/store.rs`, `src/session*`, `src/wire*` or
any other file.

## 1. Why

CodeScene reports `Overall Code Complexity` on `src/daemon/reports.rs`: `report_prompt` and
`report_quota` each decide something and act on it in one body. The decisions get names: what a
submitted prompt is, and whether a quota report's windows are in range. Rejected: splitting the
file (the same functions, the same mean in each half); a parameter object for the two windows
(names nothing).

## 2. `src/daemon/reports.rs`

Request handling, reply texts, the order of checks and effects, and the public surface do not
change.

New private items:

```rust
/// What a submitted prompt is, given the envelopes still awaiting a receipt in it.
enum Paste {
    /// No envelope of ours: the human's own text.
    Human,
    /// Exactly one envelope and nothing else.
    Delivery(i64),
    /// Envelopes mixed with other text or with each other.
    Corrupted(Vec<(i64, String)>),
}

impl Paste {
    fn classify(text: &str, known: Vec<(i64, String)>) -> Self;
}

/// Refuses a quota report whose windows are out of range.
fn validate_quota_windows(windows: [Option<QuotaWindow>; 2], now: u64) -> Result<(), &'static str>;
```

- `report_prompt` keeps its channel branch unchanged, then matches on `Paste::classify`:
  `Human` calls `note_submit(false)`; `Delivery(seq)` records the receipt, then
  `note_submit(true)`; `Corrupted(known)` returns `block_corrupted_submission`. The first two
  answer `allow`.
- The text is `messaging::unwrap_pastes(&prompt)`. `known_envelopes` reads it, `classify`
  compares exactly that text, and on corruption it goes unchanged, with the whole vector in
  envelope order, to `block_corrupted_submission`.
- `Human` means no recognised pending id (a duplicate or another session's envelope counts as
  human); it is not proof of who typed. One altered envelope alone is `Corrupted`.
- `classify` is pure: no store or session access. `block_corrupted_submission` and its order
  (`note_corrupted`, the rejections in envelope order, `notify_one`) do not change.
- `validate_quota_windows` skips absent windows, reads `store::now()` once with
  `saturating_add`, and checks `five_hour` before `weekly`, and within a window `left > 100` before
  `resets_at > now + 8 days`, with the two existing messages. `report_quota` still answers the
  role error first, then the window errors, then `session is unavailable`.

## 3. Tests (write first; they pass on the current code)

New named tests; existing tests do not change. In `tests/broker/quota.rs`, through a session
client:

1. The replies name the rule and follow the order, with `soon = now + 3600` and "far" =
   `u64::MAX`:
   - `(five_hour (101, far), none)` is `quota left must be at most 100`;
   - `(five_hour (40, far), weekly (101, soon))` is `quota reset is too far in the future`;
   - `(none, weekly (101, soon))` is `quota left must be at most 100`.
2. The bounds are inclusive: `left = 100`, `resets_at = now + 691200` is `Ok`. Read `now`
   before the request and again after it; repeat, at most five times, until both reads are the
   same second, and fail if none is. Every attempt asserts `Ok`. Only a same-second attempt can
   tell `>` from `>=`.

In `tests/delivery.rs`:

3. `a_human_submit_does_not_reset_the_corruption_count`: corrupt `m_1` twice
   (`send_and_corrupt_once`, then `interleaved()` is `block_final()`), send the next message and
   wait for `submitted`, report `hello` (`allow()`), then `interleaved_for("m_2")` is `block()`
   and the message's `hold_reason` is `corrupted_submissions`. It fails if the human path counts
   as a clean submission.

## 4. Out of scope

`record_receipt`, `channel_prompt_verdict`, `known_envelopes`, draft recovery, the two
`shortcut:` comments, any other CodeScene finding, backlog items.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cs check` reports no finding for `src/daemon/reports.rs` and no new finding for
  the two test files, which stay under 1,000 lines. The architect's `codescene-count.sh` compare of the staged tree and
  the base removes exactly the `reports.rs` finding and adds none. A new finding goes to the
  architect as a design question, not into a workaround.

Mutation (tester, scratch snapshot, all isolated): `classify` returns `Delivery` for one known
envelope whatever the text; returns `Human` for two or more; `Human` alone passes `true` to
`note_submit`; `Delivery` alone passes `false`; `Delivery` records no receipt;
`validate_quota_windows` skips `weekly`, swaps the two checks in a
window, checks `weekly` first, uses `>=` for either bound, or accepts everything. Each survivor
is named and classified.

## 6. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| A prompt is human when no envelope awaits a receipt, a delivery when exactly one does and the text equals its paste view, else corrupted | `src/daemon/reports.rs` `report_prompt` | read |
| Window order is five_hour then weekly; `left` before `resets_at` | `report_quota` | read |
| Quota tests assert only `Response::Error`, not the text or the order | `tests/broker/quota.rs:85-111`, `rg "quota left must\|quota reset is too" tests` finds nothing | read |
| Both block reasons, requeue, receipt, duplicate, foreign, mixed and interleaved cases are pinned | `tests/delivery.rs:452-830`; `tests/broker/reset_stale_draft.rs` checks block and hold | read |
| Nothing pins that a human prompt keeps the corruption count (`three_corruptions...` submits `hello` only after the cap) | `tests/delivery.rs:832-869`, `src/session.rs` `note_submit` | read |
| The §2 shape removes the finding, adds none | candidate tree of HEAD plus the §2 production change, `codescene-count.sh` compare 77 to 76 | probed; not compiled. The §3 test shapes scored 10.00 per file (`quota.rs` as first drafted) |

## Amendment 1

The tester pass found three rules of §2 that no test holds, and a doc comment narrower than the
code. The first two tests of §3 gain these assertions (all pass on the current code):

1. In the error-and-order test: `(none, weekly (40, u64::MAX))` is
   `quota reset is too far in the future`; and the admin client reporting
   `(five_hour (101, soon), none)` gets `report_quota needs a session token`, so the role check
   stays first.
2. In the bounds test, each attempt also reports `(five_hour (40, before + 691_201), none)`,
   before the accepted report. When both clock reads match, that reply is
   `quota reset is too far in the future`. Nothing is asserted about it in any other attempt.

In `src/daemon/reports.rs` the comment on `Paste::Corrupted` reads: "Envelopes that were altered,
or mixed with other text or with each other." Nothing else changes; §5 applies again.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6, as it reported); developer Gemini
Helium (Medium), one model for planning, working and advisor; tester `deepseek-v4.1-flash` (high)
on OMP, advisor model not exposed. BLOCKED cycles: 0. Amendments: 2.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Codex) | Nothing pinned that a human prompt must not reset the corruption count: the existing test submits one only after the cap | `a_human_submit_does_not_reset_the_corruption_count` |
| Draft review | consultant (Codex) | A wall-clock inclusive-bound test cannot kill `>=` unless the request runs in the same second as the clock read | The test brackets the request with two reads |
| Draft review | consultant (Codex) | No weekly-only invalid case; the far-future value was too close to the bound | Both added to §3 before lock |
| Tester pass | tester (DeepSeek) | A reset limit one second too loose passed every test | Amendment 1 |
| Tester pass | tester (DeepSeek) | Skipping the reset check of the weekly window passed every test | Amendment 1 |
| Tester pass | tester (DeepSeek) | Validating the windows before the role check passed every test | Amendment 1 |
| Tester pass | tester (DeepSeek) | The `Paste::Corrupted` comment left out a single altered envelope | Amendment 1 |
| After the push | the owner's assistant, model not known | The same-second bounds test, proposed by the consultant and accepted by the architect at lock, fails on a stalled machine | Amendment 2, fixed in the commit that adds this row |

Design read (consultant, before lock): `Paste` with `Paste::classify`, and
`validate_quota_windows`, are `engineering`.

Result: `codescene-count.sh` compare of the staged tree against `4c7b284` goes from 77 to 76
findings, the `Overall Code Complexity` of `src/daemon/reports.rs`, none added. Architect's run:
77 suites, 2464 passed, 0 failed, 3 ignored; clippy and fmt clean; the three surviving mutants
and the two `note_submit` mutants are killed by the named tests.

## Amendment 2

`quota_window_bounds_are_inclusive` needs one of five attempts to finish within a wall-clock
second, so a stalled machine fails it on correct code. The exact bounds move to a test with a
fixed `now`. Behavior is unchanged.

**Scope:** `src/daemon.rs`, `src/daemon/reports.rs`, `tests/broker/quota.rs`.

1. `validate_quota_windows` becomes `pub`, and `src/daemon.rs` re-exports it
   (`pub use reports::validate_quota_windows;`), which makes it a public test seam. It stays in
   `reports.rs`: moving it adds a CodeScene finding there or at the destination.
2. A new `#[test] quota_window_bounds_are_inclusive` in `tests/broker/quota.rs` calls it with
   `now = 1_000_000`: both windows `(100, now + 691_200)` are `Ok`; `(101, now)` is the left
   error; `(40, now + 691_201)` is the reset error, as the five-hour and as the weekly window.
   With `now = u64::MAX - 1`, `(40, u64::MAX)` is `Ok`.
3. The daemon test of that name becomes `quota_report_at_the_reset_limit_is_accepted`: one
   report of both windows `(100, unix_now() + 691_200)` gets `Response::Ok`. The loop, the
   `+691_201` report and the same-second assertion go away. No other test changes.

Mutants, isolated: `>=` for either comparison and a limit one second longer are killed by the
fixed-time test; `report_quota` passing `now = 0` is killed by the daemon test. A caller whose
`now` is off by a few seconds is not detected (`docs/verification-debt.md`).

Acceptance: `cargo test`, clippy, fmt; `cs check` on the three files reports no new finding.
