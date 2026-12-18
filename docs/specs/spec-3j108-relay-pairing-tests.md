# Spec 3j108: relay pairing tests share their pair recorder, reuse `channel_named` and split the binary pairing test

## 0. Status

LOCKED. Context `a2amx-relay-pairing-tests-3j108-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `fcc9222` (spec 3j107 pushed).

Scope (may edit): `tests/relay/pairing.rs` only. Does not touch: `tests/relay/main.rs` (its `channel_named`, `settled`, `kill_and_wait`, `write_file`, `valid_gateway` stay as they are), the other relay test files, `tests/common/`, `src/`, `docs/`.

## 1. Why

`tests/relay/pairing.rs` (798 lines, 12 tests) has these CodeScene rows in `target/scratch/base-3j107/findings.tsv`: Large Method L13 `pairing_existing_record_warns_replaces_and_announces_after_write` (102 lines) and L117 `pairing_without_record_announces_after_write` (76), and L552 `gateway_run_pair_binary_prompts_and_writes_record` (174 lines, also Complex Method cc 9 and Bumpy Road Ahead, 2 bumps); Low Cohesion at L1 is not in this spec's reach.

What the code does today:
- The first two tests copy a 44-line setup: three shared `Arc<Mutex<..>>` cells (announcements, the confirm prompt, whether the pairing record was already on disk when the success line was announced) and a `PairIo` whose `announce` and `confirm` closures fill them (L22-L62 and L121-L161); they also copy the "wait until the success line is announced" block (L78-L87, L176-L185).
- Ten tests find the control channel with the same eight-line `eventually(.. channels() ..find(.. "control"))` block (`pairing.rs` L64-L71, L163-L170, L226-L233, L269-L276, L348-L355, L396-L403, L450-L457, L531-L538, L603-L610, L780-L787), although `tests/relay/main.rs:65` already defines `channel_named(&FakeDiscord, &str) -> String` with exactly that body, and `outbound_and_reconnect.rs` uses it.
- The binary test runs two `a2amx gateway run --pair` children in sequence (first: pair and write the record; second: the record exists, the replace prompt and warning appear, `n` declines, the record is byte-identical), each with a 20-line spawn and stderr-capture block and a 7-line "find the announced code in the captured stderr" block.

Alternatives rejected: one table-driven pair-flow test (the flows differ in answer, record and expected prompt; a table hides the names); a `Harness` struct for all twelve tests (the other ten tests need none of its fields); moving the `PairingProbe` into `tests/relay/main.rs` for the other relay files (a separate spec if a second file needs it); keeping the binary test as one function with helpers only (helpers alone leave about 100 lines of two scenarios with different expectations in one name).

## 2. Target shape

All in `tests/relay/pairing.rs`.

1. `channel_named(&discord, "control").await` replaces each of the ten inline blocks; no other statement of those tests changes. (`channel_named` is in scope through `use super::*;`.) In `pairing_false_confirmation_writes_no_record` the block is spelled `common::eventually(..)`; it is the same call.

2. `struct PairingProbe { announcements: Arc<Mutex<Vec<String>>>, prompt: Arc<Mutex<Option<String>>>, persisted_on_success: Arc<Mutex<Vec<bool>>> }` and `fn start_probed_run(home: &std::path::Path, discord: &FakeDiscord) -> (PairingProbe, tokio::task::JoinHandle<anyhow::Result<()>>)`: L22-L62 of the first test (the `relay_files::load`, the three cells and their clones, the `PairIo` whose `confirm` records the prompt and answers `true`, and `tokio::spawn(run(.., Io { stop: pending, pair: Some(..) }))`), the two statements that name the success line staying as they are in the `announce` closure. `tests/relay/main.rs` imports `Arc` but not `Mutex` or `Path`; the file spells `std::sync::Mutex` and `std::path::Path` in full, as it does today. Methods on the probe: `async fn wait_for_announcement(&self, line: &str)` (the `eventually` of L78-L87 for any line) and `async fn wait_for_prompt(&self, expected: &str)` (L73-L77). The code wait stays `eventually(|| async { announced_pairing_code(&probe.announcements) })`. Used by the two tests above only; the other tests keep their own one-cell closures (their closures differ: one cell, `false`, an `AtomicBool`). The first test writes its existing record before calling `start_probed_run`, as today (the record must exist when `load` runs).

3. `pairing_existing_record_warns_replaces_and_announces_after_write` and `pairing_without_record_announces_after_write` keep their names and assertions; each is the old test with the setup replaced by `start_probed_run`, the control lookup by `channel_named`, and the waits by the probe methods. The assertions on the announcement order, the record content and mode (first test) and the absent warning (second test) stay in the tests.

4. `fn write_binary_gateway(home: &std::path::Path, discord: &FakeDiscord)`: calls `valid_gateway(home)` first (both binary tests need it; `Layout::ensure` creates the directories and `atomic_write` creates none), then L559-L573 (the bot token via `write_token` and the `gateway.toml` with `api_base` and `gateway_url`; both are written a second time over `valid_gateway`'s, as today). The tests' own `valid_gateway` call before it is dropped. `async fn spawn_pair_child(home: &Path, stdout: std::process::Stdio) -> (std::process::Child, Arc<Mutex<String>>)`: the `spawn_blocking` of `a2amx --home <home> gateway run --pair` with stdin and stderr piped and the given stdout, and the thread that copies the child's stderr into the returned text (L574-L602 and L666-L695; the two blocks differ only in the stdout argument and the variable names). `async fn announced_code(stderr_text: &Arc<Mutex<String>>) -> String`: the `eventually` of L611-L618 (identical to L696-L702).

5. The binary test becomes two tests:
   - `gateway_run_pair_binary_prompts_and_writes_record` (name kept): L556-L563 setup (`start_daemon`, `FakeDiscord`, `write_binary_gateway`), spawn with `Stdio::piped()` stdout, control lookup, announced code and its length/charset asserts, the ignored-texts comment and pushes, the prompt wait, `y\n`, the record and success-line waits, the mode assert and `kill_and_wait(child)` (L556-L663 in order).
   - `gateway_run_pair_binary_declined_replacement_keeps_the_record` (new name): the same setup, then `write_file(&home.path().join("state/gateway/pairing.json"), r#"{"guild_id":"123","user_id":"999"}"#, 0o600)` (the shape of `pairing.rs:19`), `before` read, spawn with `Stdio::null()` stdout, control lookup, announced code, push of the code from author `999`, the warning-and-replace-prompt wait with the same two strings as L707-L714, `n\n`, the exit status check (kept as the `spawn_blocking` of `wait`), the `pairing not confirmed` check and the byte-identical record (L665-L729 in order). The second child's control channel is created by the child, not reused from a first run.
   The only behaviour change: the declined-replacement test starts from a record written by the test instead of the record the first binary run wrote; see section 3, claim 5, and the lost-pin question for the consultant and tester.

The other tests (`pair_only_*`, `pairing_decline_*`, `pairing_rejects_invalid_author_*`, `pairing_true_confirmation_*`, `pairing_false_confirmation_*`, `a_fatal_discord_close_ends_pairing`, `pairing_accepts_the_code_with_surrounding_whitespace`) change only by item 1. Test count 12 to 13. The order of the tests is kept; the new test follows the first binary test.

Expected CodeScene effect (a prediction to be measured): the three Large Methods cleared, Complex Method and Bumpy Road on the binary test gone; the base has no Code Duplication row for this file, so none is expected to drop; Low Cohesion stays (the file mixes pairing helpers and tests; unchanged by this spec); a Code Duplication row between the two probe tests (they still share about ten statements after `start_probed_run`) or between the two binary tests' openings is possible and is judged on merit (two scenarios with different assertions).

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | `channel_named` has the same body as the ten inline blocks (kind 0, name match, `.map(id)`) and is reachable from `pairing.rs` through `use super::*;` | `tests/relay/main.rs:65-74`; `tests/relay/pairing.rs` L64-L71 etc. | read |
| 2 | The ten inline blocks are at the lines listed | `rg -n 'name == "control"' tests/relay/pairing.rs` (ten hits: 68, 167, 230, 273, 352, 400, 454, 535, 607, 784) | probed |
| 3 | The first two tests' setup is identical except the record write at L17-L21 and the prompt strings | `pairing.rs` L14-L62 vs L118-L161 | read |
| 4 | Nothing outside `pairing.rs` names the tests of this file | `rg -n "pairing_existing_record_warns|pairing_without_record|gateway_run_pair_binary" --glob '!target' .` (docs only: `spec-3ds`, `spec-3ey`) | probed |
| 5 | A record `{"guild_id":"123","user_id":"999"}` loads as the existing pairing (the replace prompt, the warning with `account 999 in server 123`) | `tests/relay/pairing.rs:19` uses the same shape; `src/relay.rs:428-433` builds the warning from `loaded.pairing`; `src/relay_files.rs` `Pairing` serde | read; the developer shows the new test passing |
| 6 | The replace prompt for the same account reads `replace Discord account 999 with 999? [y/N]` | `src/relay.rs:445-448` | read |
| 7 | `gateway run --pair` exits non-zero with `pairing not confirmed` on decline and leaves the record | `src/relay.rs:449-452`; `pairing.rs` L719-L729 | read |
| 8 | The cross-process write-then-load path is also pinned by `tests/gateway_background.rs:453` (returns early without bubblewrap) | `tests/gateway_background.rs:453-498` | read; the tester confirms it runs |
| 9 | `a2amx` binary tests of this file are not mutated by re-executing paths | the binary test spawns `CARGO_BIN_EXE_a2amx`, not through `current_exe` | read (mutation rule: mutants stay in `src/relay.rs` pure paths, not `foreground`) |

## 4. Mutation plan (tester)

All run in a scratch snapshot, isolated (they edit `src/relay.rs` or `src/relay_files.rs`, pure pairing paths; the binary tests spawn the built `a2amx`, no mutant touches `foreground`/`current_exe`). Each against the candidate file and the base file. M1 the warning block dropped (`src/relay.rs:430-435`): `pairing_existing_record_warns_replaces_and_announces_after_write`, and the binary decline test (the second child's warning wait). M2 `old.workspace_id` and `old.user_id` swapped in the warning: the same two. M3 move `relay_files::write_pairing(..)` from `src/relay.rs:458` into `run()` after the announce at L35-39: `persisted_on_success` becomes `[false]`, both probe tests fail (the `pair_only` tests fail too, the write leaves their path). M4 `bind` prompt text changed (`:447`): `pairing_without_record_announces_after_write`, `pairing_true_confirmation_writes_record_with_ids`, `pairing_false_confirmation_writes_no_record` and the first binary test. M5 `replace` prompt text changed (`:443-445`): the first probe test and the binary decline test. M6 `event.text.trim() == code` replaced by `event.text == code` (`:470`): `pairing_accepts_the_code_with_surrounding_whitespace`. M7 `bail!("pairing not confirmed")` removed so a decline proceeds (`:449-452`): `pair_only_decline_*`, `pairing_decline_*`, `pairing_false_confirmation_*`, the binary decline test. M8 the pairing record mode loosened (`src/relay_files.rs:170`, `atomic_write(&layout.pairing(), &payload, 0o600)` to `0o644`; do not mutate `atomic_write` itself, tokens share it): the mode asserts of the first probe test, `pairing_true_confirmation_writes_record_with_ids` and the first binary test (on base also the second child's secure read). M9 the `pair_only` success line changed (`:102`): `pair_only_pairs_without_sync_or_ready_line`. M10 `random_hex::<6>` changed to `<5>` (`:436`): the first binary test (`code.len() == 12`). Lost pin (section 2, item 5): the base's second child proves that a record the binary wrote loads in a later process (`read_secure`: no symlink, owner, mode, `deny_unknown_fields`, `validate_pairing`). The candidate no longer chains two binary runs; the same write-then-load path is pinned across processes by `tests/gateway_background.rs` `pair_handover_runs_background_gateway_after_confirmation` (`pair_only` writes, the background `gateway run` loads it, `gateway ready` asserted), which returns early without bubblewrap (`rig()`): the tester confirms it runs here (not the 'skipping real-bubblewrap' path) and runs M8 on it. A serde-rename mutant on `Pairing` is not a lost-pin probe (it is killed in-process on both sides). What the spec does not say: a panic between spawn and wait leaks a `gateway run` child, as in base (`outbound_and_reconnect.rs` has a Drop guard; out of scope); a record with another mode or owner; not in scope.

## 5. Out of scope

`tests/relay/main.rs` (including a shared `PairingProbe` for `pairing_guards.rs`), the other relay test files, the remaining nine tests' bodies beyond item 1, the Low Cohesion row, `announced_pairing_code`, any `src/` change.

## 6. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (judge: architect, fresh).
- `cargo test --test relay -- --list` lists the twelve base names plus `gateway_run_pair_binary_declined_replacement_keeps_the_record` in `pairing::` (judge: tester; base from `git show HEAD:tests/relay/pairing.rs` `fn` lines); `rg -c "#\[tokio::test" tests/relay/pairing.rs` is 13 (judge: architect).
- `rg -c 'name == "control"' tests/relay/pairing.rs` prints nothing or 0 (no inline block left); `rg -c 'channel_named\(&discord, "control"\)' tests/relay/pairing.rs` is 11 (nine non-binary tests plus one in each binary test); do not chain the zero-match `rg -c` with `&&` (it exits 1).
- `cargo test --test relay` passes twice; a full `cargo test --no-fail-fast` passes except a named known flake rerun alone.
- CodeScene staged compare against `target/scratch/base-3j107`: the three Large Methods of the file cleared, no row added (judge: architect).
- Mutation check by the developer: M1, M6 and M7 in the checkout (one `src` line each, the failing test named, restore by sha256); the tester runs section 4.

Probes before the lock recorded in the assignment event: `rg -n 'name == "control"' tests/relay/pairing.rs`, the grep of claim 4.

## 7. Order of side effects

Test-only. The binary tests start a temp daemon and the built `a2amx`, as today; no new filesystem, process or network effect except the declined-replacement test now writing its own `pairing.json` before its child starts.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: `tests/relay/pairing.rs` 798 to 686 lines, 12 tests became 13 (the binary test split in two, the second one starts from a test-written record). New items: `PairingProbe` with `wait_for_announcement` and `wait_for_prompt`, `start_probed_run`, `write_binary_gateway`, `spawn_pair_child`, `announced_code`, and the stderr capture moved from `tests/relay/startup_failures.rs` into `tests/relay/main.rs` as the one `capture_stderr` both files use; ten inline control-channel lookups replaced by `channel_named` (11 calls in the file). CodeScene 444 to 439: three Large Methods, the Complex Method and the Bumpy Road cleared, nothing added; `Low Cohesion` (file level, out of reach) remains and the file scores 8.81.

Time: developer about 26 min; tester 1 h 01 min (two invalid harness setups were discarded and rerun, plus one mistaken contamination alarm, see the table).

Mutants: developer M1, M6, M7 killed. Tester M1 to M10 and its own M11 (`event.channel == control.id` made true, killed by `pairing_guards::pairing_rejects_the_code_from_another_channel`), all isolated, on the candidate and on the base: all killed on both; M4 and M7 end in a bounded timeout because the binary child waits (a kill by timeout, no leaked process after cleanup). Lost-pin check: `tests/gateway_background.rs` `pair_handover_runs_background_gateway_after_confirmation` runs here (not skipped) and is killed by the mode mutant (M8) and by a mutant that makes `write_pairing` write invalid JSON, on both sides, so the cross-process write-then-load path the old second child proved is still pinned. Architect 1: the author-validity check in `src/relay.rs` (`if !chat.valid_user_id(&author)`) disabled, killed by `pairing_rejects_invalid_author_before_confirmation_or_write` and the two `pairing_guards` author tests; file restored by sha256. Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: the acceptance count of `channel_named(&discord, "control")` was 10; the file has 11 (nine non-binary tests plus one in each binary test), and a zero-match `rg -c` must not be chained with `&&` | count 11, chaining note |
| Draft review | consultant | MEDIUM: M3 mutant not concrete (reorder), item 2 contradicted itself about what the probe helper covers (load and spawn were outside it) | M3 is "move `write_pairing` into `run()` after the announce"; `start_probed_run` covers `load`, the cells, the `PairIo` and the spawn; wait methods named |
| Draft review | consultant | MEDIUM: mutant anchors off (M1 L430-435, M5 L443-445, M8 `relay_files.rs:170`, M10 `random_hex::<6>` L436), M4 also kills two more tests | anchors and killers corrected |
| Draft review | consultant | MEDIUM: the base's second binary child pinned that a binary-written record loads in a later process; the spec called the split lossless | the same path is pinned by `gateway_background.rs` `pair_handover...` (returns early without bubblewrap): claims row 8, the tester confirms it runs and mutates it |
| Draft review | consultant | LOW: wording and imports (no Code Duplication row existed for this file; use full `std::path::Path` and `std::sync::Mutex`; `write_binary_gateway` should call `valid_gateway`; a panic leaks a child as in base) | folded |
| Architect pre-push (Sonar) | Sonar | the new-code duplication gate failed (8.3% against 3%): `spawn_pair_child` repeated the 14-line stderr reader that `capture_stderr` in `startup_failures.rs` already holds; the spec's reuse table, the consultant and the developer all missed it (the claims table had no row for it) | the helper moved to `tests/relay/main.rs` (one definition, two callers), files `main.rs`, `startup_failures.rs`, `pairing.rs`; architect change under the tiny-change exception (a mechanical move, no behavior change), relay suite 88 passed, clippy, fmt, CodeScene unchanged |
| Tester pass | tester | reported a mutation found in the shared `src/relay.rs` as its own contamination; it was the architect's spot-check mutant, restored by sha256 right after the run | tester told (m_14150), no diff effect; a mutant in the checkout needs a message to a tester that is running |

Change tags: the probe helper, `channel_named` reuse and the binary split are `engineering` (the two probe tests shared about fifty lines; the binary test mixed a prompt scenario and a decline scenario); the declined-replacement test is new coverage of the decline path in the binary, not a CodeScene move.
