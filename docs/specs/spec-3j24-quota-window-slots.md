# Spec 3j24: `quota.rs` fills a window's slot in one place

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendment A1, section 9; review record section 10). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j24-2026-12-07`. Developer plan file: `target/scratch/3j24/plan.md`.
Developer: junior (two small edits in one module; the OMP report parser and the status-line reader are pinned by `tests/quota/`).

**Scope (may be edited):** `src/quota.rs` only: the body of `parse_omp_usage` and `read_windows`, `omp_window_left` placed right after `parse_omp_usage`, and `window_slot` placed right after the `Window` enum.
**Does not touch:** any test (the pins are in the lock commit), public signatures, `src/wire.rs` (`QuotaInfo`), `docs/` (except the review record the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seams: `quota::parse_omp_usage` and `quota::read` through `tests/quota/` (`omp_usage_parsing.rs`, `omp_usage_limits.rs`, `screen_reading.rs`); the daemon tests in `tests/quota/omp_usage_daemon.rs` reach `parse_omp_usage` through a real daemon.

## 1. Why

Owner goal (standing): zero CodeScene findings, reached by a better design and never by satisfying the number. `src/quota.rs` has three findings: `parse_omp_usage` (Complex Method, cc 9), `read_windows` (Deep, Nested Complexity, depth 4) and the file-level Overall Code Complexity that follows from them. Both functions do the same two things inline: choose the `QuotaInfo` field that belongs to a window, and decide what a limit or a token is worth before storing it. A senior developer would name both. `parse_omp_usage` mixes reading one OMP limit (three optional fields, a window id, a fraction to a percent) with merging it into a provider's quota; `read_windows` nests a token scan inside a row scan.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `parse_omp_usage` has one caller in `src`, `daemon/omp_usage.rs:131`; `read_windows` is private and reached only by `quota::read`. | grep | read |
| A limit counts only when `window`, `window.id`, `amount` and `amount.remainingFraction` are all present, and the id is exactly `"5h"` or `"7d"`; any other limit is skipped, not an error. The percent is `(fraction * 100).round()` clamped to 0..=100. Within one provider a window keeps the lowest percent seen, across reports and across limits of one report. A provider without a string name is skipped; a provider with no supported window is dropped; no provider left gives `None`. | `src/quota.rs:208-242` | read |
| Pinned before this spec: the two ids, the clamp and rounding, providers kept apart, the lowest percent across two reports (`merges_omp_usage_reports_for_one_provider`), one window only, no supported window or provider is `None`, identity fields ignored. NOT pinned by the old tests, found by the architect and pinned in the lock commit by `tests/quota/omp_usage_limits.rs`: a limit missing any one of its four fields is skipped while the others count; the ids `"weekly"`, `"5H"`, `"1h"` name no window (the screen reader accepts `weekly` and `7d`, the OMP report only `7d`; each ignored limit carries a LOWER percent than the real 5h limit, because the lowest-percent merge would hide an accepted id with a higher one); the lowest percent wins in either order (the old `merges` test also passes when the last value wins). | `tests/quota/` | read |
| Each pin fails under its mutant on the old code (last value wins; `"7d" \| "weekly"`; a missing fraction read as 0; a case-insensitive id), and the file is restored by checksum. | architect probe | probed |
| `read_windows` scans the last three rows from the bottom up and, per row, every start position; the first token found for a window wins (`get_or_insert`), so the bottom row wins; a row outside the cell buffer aborts the read with `None` (`row_to_text(..)?`). Pinned by `the_bottom_row_wins`, `looks_only_at_the_last_three_rows` (its outside token now sits on row 21, directly above the three scanned rows, so a four-row scan fails; the consultant found the old row 19 let it survive), the new `the_leftmost_token_of_a_window_in_a_row_wins` (a reversed in-row scan fails) and the malformed-token tests. A row outside the cell buffer (`row_to_text(..)?` returning `None`, which aborts the whole read) is not produced by the emulator, but `Screen.cells` is public, so a test can truncate a real screen's cells and call `quota::read`; amendment A1 (section 9) pins it with `a_screen_with_fewer_cells_than_its_size_reads_nothing`, shown failing under mutant 11. | `src/quota.rs:268-284`, `tests/quota/screen_reading.rs` | read |
| The architect's probe of the target shape (scratchpad, nothing in the tree) takes `quota.rs` from 8.54 to 10.00: no finding left. | stdin probe | probed |
| `Window` is private to `quota.rs` and today only labels the screen tokens; reusing it for the OMP ids adds no public type. | `src/quota.rs:185` | read |

The architect re-checks every row at lock time.

## 3. Target shape

`parse_omp_usage` keeps its signature. For each report with a string provider it gets the provider's `QuotaInfo` entry, then `for (window, percent) in report.limits.into_iter().filter_map(omp_window_left)` lowers that window's slot: `let slot = window_slot(info, window); *slot = Some(slot.map_or(percent, |current| current.min(percent)));`. The final `retain` and the `None` for an empty map stay as they are. `read_windows` keeps its signature; its inner scan becomes `for (window, percent) in (0..text.len()).filter_map(|start| token_at(&text, start)) { window_slot(&mut info, window).get_or_insert(percent); }`. Write the slot update line exactly as given (`Option<u8>` is `Copy`; `slot.min(Some(percent))` is wrong because `None` orders below `Some`). Two new private functions:

1. `fn omp_window_left(limit: OmpLimit) -> Option<(Window, u8)>`: the window and percent left of one OMP limit, `None` when a field is missing or the id is not `"5h"` or `"7d"`. It reads `limit.window?.id?`, matches `"5h"` to `Window::FiveHour` and `"7d"` to `Window::Weekly`, then `limit.amount?.remaining_fraction?` and the same rounding and clamp as today.
2. `fn window_slot(info: &mut QuotaInfo, window: Window) -> &mut Option<u8>`, placed right after the `Window` enum because it is about `Window`, not about OMP: the field of `info` that holds `window`. It replaces the same `match` written in both functions today.

`omp_window_left` does not reuse `LABELS`: `LABELS` accepts `"weekly"`, the OMP report must not. No other function, type, parameter object or trait; `OmpUsage`, `OmpReport`, `OmpLimit`, `LABELS` and `token_at` are unchanged. One-line doc comments. The order in which a limit's fields are tested is not observable (every missing field skips the limit). No behaviour change.

## 4. Pins

The unpinned behaviours of section 2 are pinned by the architect before the lock: the new `tests/quota/omp_usage_limits.rs` (three named tests, one helper, `cs check` 10.00), one changed fixture row and one new test in `tests/quota/screen_reading.rs` (`cs check` 10.00). All pass on the unchanged code and each is shown failing under its mutant. The developer does not edit tests. Before editing, the developer lists, for each branch of the two new functions (each of the four missing fields, each id, the match arm for each window), the test that reaches it, and reports a branch no test reaches.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j24-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". Every mutant is isolated: `parse_omp_usage` and `read` are pure functions and `cargo test --test quota` is filtered to the pure tests (`omp_usage_parsing`, `omp_usage_limits`, `screen_reading`, `quota_info`), which spawn no daemon. Do not run the daemon tests of that binary for a mutant.

Mutants, each to be killed by a named test or classified: (1) `window_slot` swaps the two fields; (2) `omp_window_left` accepts `"weekly"`; (3) the id match is case-insensitive; (4) a missing `amount` or `remainingFraction` counts as 0; (5) a missing `window` or `id` counts as `5h`; (6) the last value wins instead of the lowest; (7) the percent is floored or not clamped (rounding and clamp pins); (8) a provider with no supported window is kept with an empty `QuotaInfo`; (9) `read_windows` overwrites a slot instead of keeping the first token (bottom row wins); (10) `read_windows` scans only one row, or four; (11) `read_windows` swallows a row outside the buffer instead of returning `None` (killed by `a_screen_with_fewer_cells_than_its_size_reads_nothing`, amendment A1); (12) the screen reader accepts only `5h`/`weekly` and drops `7d`; (13) `omp_window_left` swaps `"5h"` and `"7d"`; (14) `read_windows` scans each row from the right (the leftmost token must win); (15) a provider entry is created only when a window is found (equivalent: `retain` drops empty entries anyway). What the spec does not say: a `remainingFraction` that is NaN, negative or above 1 (JSON has no NaN; clamp pins cover the other two), a report with no `limits` key, and `provider` present but not a string (pinned by the `provider: 42` fixture); classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test quota`. Then the edit.
2. Same binary, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/quota.rs`: no finding. `cs check tests/quota/omp_usage_limits.rs`: 10.00.
4. `git status --short` shows only `src/quota.rs`; scratch deleted.

## 7. Out of scope

`ClaudeRateLimits` and the Agy functions in `quota.rs` (no finding), `read_omp_limit`, `cell`, moving the OMP report types into their own module (the file is 348 lines), the existing `omp_usage_parsing.rs` duplication warnings (a test-file spec later), any rename.

## 8. Review record (pre-lock)

Consultant findings: H1 (high) the `5H` and `1h` fixtures of the id pin were masked by the lowest-percent merge (the ignored limit had a higher percent than the real one), so a case-insensitive id survived and the claim "each pin fails under its mutant" was false for it: the ignored limits now carry 0.1 against 0.3, and the case-insensitive mutant is shown failing; M1a mutant 10 (four rows) survived because the outside token sat on row 19: moved to row 21, mutant shown failing; M1b mutant 11 cannot be reached through `quota::read`: classified unobservable, claims row corrected; M1c no test had two tokens for one window in one row: pin added and mutant 14 shown failing; M2 the slot-update line is to be written as given; m1 `window_slot` sits next to `Window`; m2 `LABELS` is not reused (stated); m3 mutants 14 and 15 added. Claims rows 4 and 6 (the cs probe, 10.00) were probed by the architect, not re-run by the consultant.

## 9. Amendment A1 (tester BLOCKED m_11850)

The tester, grounding its mutation pass, refuted the lock-time classification of mutant 11 as unobservable: `Screen.size` and `Screen.cells` are public (`src/emulator.rs:98-103`) and `quota::read` takes any `&Screen`, so a test can cut a real screen's cell buffer and a swallow-and-continue mutant then reads a token from an earlier row where the original returns `None`. The consultant's finding M1b and the architect's adoption of it both said the branch could not be reached; both were wrong about the seam (the emulator never builds such a screen, but the seam does not require the emulator). Resolution: the architect added `a_screen_with_fewer_cells_than_its_size_reads_nothing` to `tests/quota/screen_reading.rs` (three rows, the cells cut to the first row, a token on that row; expects `None`), passing on the developer's code and failing under mutant 11 (`let Some(text) = row_to_text(screen, row) else { continue };`), the file restored by checksum; sections 2 and 5 corrected above. No change to section 3, the scope, or the developer's diff. The tester re-syncs its snapshot (the checkout now also changes `tests/quota/screen_reading.rs`) and runs mutant 11 against the new pin.

## 10. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed this session; pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna (advisor model not exposed); tester (omp) opencode-go/deepseek-v4.1-flash (advisor model not surfaced). BLOCKED/amend cycles: 1 (tester, mutant 11).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft | architect | the old `omp_usage_parsing.rs` already had two Code Duplication warns, so new pins would raise them | the new pins went into their own file `omp_usage_limits.rs` with one helper | engineering |
| Draft review | consultant | H1: the `5H` and `1h` fixtures were masked by the lowest-percent merge, so a case-insensitive id survived and the claim "each pin fails under its mutant" was false | ignored limits carry a lower percent; the mutant shown failing | engineering |
| Draft review | consultant | M1a: the four-row mutant survived (outside token on row 19); M1c: no pin for the leftmost token within a row; M2, m1, m2, m3 text | pin moved to row 21, new pin, spec text | engineering |
| Draft review | consultant, adopted by architect | M1b: mutant 11 classified unobservable because the emulator always builds `rows * cols` cells; false, `Screen.cells` is public | tester pass, below; review-miss logged | engineering |
| Tester pass | tester | BLOCKED m_11850: mutant 11 is observable by truncating a real screen's cells | amendment A1: pin `a_screen_with_fewer_cells_than_its_size_reads_nothing`, shown failing under mutant 11 | engineering |
| Tester pass | tester | F1: `read` for `Harness::Agy` returning `None` had no test (mutant 16 survived); F3: the one-to-three digit bound of a token had no test (mutant 18 survived); both are in code this diff does not change | pins `an_agy_status_line_is_not_read_from_the_screen` and `a_percent_has_up_to_three_digits` added by the architect, each shown failing under its mutant | engineering |
| Tester pass | tester | F2: an empty provider name is accepted as a key and nothing pins it | `docs/verification-debt.md` row (gap: the intended behaviour is undecided) | none |
| Tester pass | tester | its first mutant runner ran from the checkout, so all 17 mutants showed as survivors | the run discarded, rerun from the snapshot with the cwd and sha in every log; no effect on the result | none |

Tester pass: 15 spec mutants plus three guard mutants; 14 killed, 15 equivalent (confirmed by an 87-case old-versus-new probe: identical), 16 and 18 closed by the pins above, 17 in the ledger. The architect reran mutants 1, 7b and 12 and the new pins' mutants in the checkout (file restored by checksum each time). Result: cs `quota.rs` 8.54 to 10.00.
