# Spec 3j103: activity tracker tests name their timeline and thresholds once

## 0. Status

LOCKED. Context `a2amx-activity-tests-3j103-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `5acbbbd` (spec 3j102 pushed).

Scope (may edit): `tests/activity.rs` only. Does not touch: `tests/common/`, `src/`, any other test file, `docs/`.

## 1. Why

`tests/activity.rs` (196 lines, 8 tests of `a2amx::activity::Tracker`) has 7 CodeScene Code Duplication findings in `target/scratch/base-3j102/findings.tsv`, at L23, L46, L75, L97, L125, L150 and L174 (the first test is not flagged). Each test builds its own `Tracker` from a five-line setup (`let base` and the four-line `Tracker::new(Thresholds { .. })` block) (six tests with `working_after` 120 s and `idle_after` 30 s, one with `working_after: None`, one with `idle_after: None`; `rg -c "Tracker::new"` is 8) and writes every observation as `tracker.observe(base + Duration::from_secs(N), working)` (rustfmt breaks the longer ones across four lines). The setup and the time arithmetic are the repeated part; the observation sequences are the behavior each test pins.

Alternatives rejected: a table of `(seconds, working, expected)` rows per test (the tests interleave `announced(..)` calls with observations, and a row table hides which step announces); merging tests (each name pins one transition rule).

## 2. Target shape

File-local, in `tests/activity.rs`:

- `struct Timeline { base: Instant, tracker: Tracker }`.
- `fn timeline(working_after: Option<u64>, idle_after: Option<u64>) -> Timeline`: `base = Instant::now()`, `Tracker::new(Thresholds { working_after: working_after.map(Duration::from_secs), idle_after: idle_after.map(Duration::from_secs) })`. The only place `Thresholds`, `Tracker::new` and `Duration::from_secs` for thresholds appear.
- `impl Timeline { fn observe(&mut self, seconds: u64, working: bool) -> Option<bool> }`: `self.tracker.observe(self.base + Duration::from_secs(seconds), working)`. `announced` is called as `timeline.tracker.announced(..)` (a pass-through method is not added).

Every test keeps its name, its observation order, its second values, its expected values and its `announced` calls; only the setup and the time arithmetic change, for example `assert_eq!(timeline.observe(160, true), Some(true));`. The first test keeps its message `"idle baseline at t={seconds}s"`. Every `observe(base, x)` (the first observation of tests 2 to 8) becomes `observe(0, x)`, and the `observe(base + Duration::from_secs(0), false)` of `disabled_idle_direction_advances_reference_silently` (L131) becomes `observe(0, false)`; `base + 0 s` is `base`, so the meaning is unchanged. rustfmt will collapse the four-line asserts that now fit in 100 columns; that is formatting, not a change.

Expected remainder (decided, option a): `pending_idle_notice_survives_unsettled_working_observation` (L150) and `returning_to_reference_before_announcement_cancels_notice` (L174) share six statements (an announced working session with an idle notice pending; they differ in the last observation's second, 190 vs 200, and the second test's extra final line), so CodeScene may keep that pair flagged. They are two named rules that start from the same state and each test shows its whole setup; a shared fixture would hide what each test sets up and is not added. If the pair stays flagged the review record says so with the finding line.

## 3. Out of scope

`src/activity.rs`, `src/daemon/notices.rs`, other test files, new behavior cases, the choice of seconds in any test.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo test --test activity -- --list` lists the same 8 tests as before, all pass; `rg -c "#\[test\]" tests/activity.rs` is 8.
- Staged `scripts/codescene-count.sh scan --out target/scratch/cand-3j103 --index` (remove the directory first, stage the file first, `git reset -q` after), then `compare target/scratch/base-3j102 target/scratch/cand-3j103`: the Code Duplication findings cleared except possibly the L150/L174 pair described in section 2, nothing added; anything that remains is dispositioned on merit.
- Full `cargo test --no-fail-fast` once.
- Tester pass: diff read against this spec (every observation, second value and expected value unchanged); mutants on `src/activity.rs` in a scratch snapshot: L44 `<` changed to `<=` (settle only after strictly more than the threshold; killed by tests 2 and 3), the working and idle thresholds swapped (L39-43; test 2), `announced` a no-op (test 2), L49 without `|| threshold.is_none()` (the disabled-working test), L49 without `self.reference.is_none() ||` (test 1); `L70 threshold.map(|_| settled)` changed to `Some(settled)` and `saturating_duration_since` to `duration_since` are expected to be equivalent or unobservable (no test announces the opposite state while a disabled direction is settled; time never goes backwards in the tests) and are classified as such, each also run against the base test file; `src/activity.rs` has no re-exec path, so the mutants are isolated, with `timeout` and `pgrep -c -x a2amx` as usual.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 196 lines, 8 tests, 8 `Tracker::new` | `tests/activity.rs` | read, probed with `rg -c` |
| findings: Code Duplication at L23, L46, L75, L97, L125, L150, L174 | `target/scratch/base-3j102/findings.tsv` | probed |
| `Thresholds { working_after: Option<Duration>, idle_after: Option<Duration> }`, `Tracker::new`, `observe(&mut self, Instant, bool) -> Option<bool>`, `announced(&mut self, bool)` are public | `src/activity.rs` L3-56 | read |
| only `tests/activity.rs` and `src/daemon/notices.rs` name `activity::` | `rg -l "activity::" tests src` | probed |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/activity.rs` 196 to 123 lines, same 8 tests. CodeScene 460 to 460: the 7 Code Duplication findings stay (now at L41, L54, L67, L79, L91, L103, L114; advisory file score 9.38), nothing added. The repeated setup is gone; what CodeScene still flags is the shared shape of independent scenario scripts. Disposition on merit: false positive, recorded as row 21 in `docs/cs-false-positive-candidates.md` for Zoli (a step table would hide where `announced` is called; a fixture for the L150/L174 pair would hide what each test sets up). The change is `engineering`, not `cs-driven`: it does not satisfy CodeScene and was kept because it reads better.

Time: developer about 15 min (including a full `cargo test --no-fail-fast`, 2219 passed); tester about 25 min.

Mutants: developer 1 (L44 `<` to `<=`, killed by six tests). Tester 9: M1 L44, M2 thresholds swapped, M3 `announced` no-op, M4 L49 without `threshold.is_none()`, M5 L49 without `reference.is_none()`, M8 reference equality inverted and M9 `current_since` kept all killed on the candidate and the base with identical failure sets; M6 `Some(settled)` survives (unobservable: no test announces the opposite state while a disabled direction is settled) and M7 `duration_since` survives (equivalent on monotonic test times). Architect 1: `self.settled != Some(working)` to `==` (L47), killed by four tests, file restored by sha256. The first attempt used the wrong line and was a no-op (not credited).

Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MAJOR: the test 7/8 pair (L150, L174) shares six statements after the change and would probably stay flagged; the draft had no disposition | option (a): recorded as the expected remainder, no shared fixture |
| Draft review | consultant | MEDIUM: the `>=` for `>` mutant did not match the code (L44 is `<`); a likely-equivalent mutant was missing | mutant list corrected, M6 and M7 named as expected survivors |
| Draft review | consultant | MINOR: the setup was five lines, not "nine"; `Clock` is not a clock; `observe(base, x)` rewrite not explicit | claim fixed, renamed `Timeline`, rewrite stated |
| After the change | architect | the spec expected the 7 findings to clear; the staged compare is 460 to 460 (the refactor moves the duplicated lines) | disposition on merit, row 21, no contortion |
| Tester pass | tester | the first mutation run used a limit above the inherited `ulimit -u` and failed before Cargo | rerun with the limit at the count plus 300, not credited before |
