# Spec 3j18: the delivery loop's tests live in their own file, with the repeated loop set-up named

## 0. Status

ACCEPTED (architect's probes, section 2; no consultant review: a pure test move, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j18-2026-12-07`. Developer plan file: `target/scratch/3j18/plan.md`.
Developer: junior (a move of existing tests plus two small test helpers; no production code changes).

**Scope (may be edited):** `src/delivery.rs` (the inline `#[cfg(test)] mod tests { ... }` block at the end becomes `#[cfg(test)] mod tests;`; nothing else in the file), new `src/delivery/tests.rs`.
**Does not touch:** every production line of `src/delivery.rs`, every other file, `docs/` (the architect's), `AGENTS.md` (no responsibility moves), `CHANGELOG.md`, `Cargo.toml`.
Test seam: unchanged (the existing tests use `run`, `Channel`, `Ticket`, `Store` through `use super::*`).

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/delivery.rs` has `Low Cohesion` (`:1`) and four `Code Duplication` findings, all from the inline test module (`:498` to the end, about 420 lines): the production half scores 10.00 alone. The tests also repeat the same set-up and tear-down in nine and six places: spawn `run` with a `FakeChannel`, and at the end abort the task, await it and close the store. A senior developer would put the tests in the file they belong to (the house form: `src/team/tests.rs`, `src/store/tests.rs`, `src/session/tests.rs`) and name the two repeated steps. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The inline `mod tests` is the last item in `src/delivery.rs` (`:497-920`, `#[cfg(test)]` on line 497); no production item follows it; no `src/delivery/` directory exists. | `src/delivery.rs` | read |
| The production part (lines 1-496) alone scores 10.00 with no warn, so the Low Cohesion finding comes from the test module. | `cs check --file-name delivery.rs` over stdin | probed (architect) |
| The test module dedented into its own file scores 9.38 with four `Code Duplication` warns (the spawn-and-abort set-up). | `cs check --file-name tests.rs` over stdin | probed |
| In the dedented file, with five of the nine `tokio::spawn(run(FakeChannel(state.clone()), store.clone(), "boot-a".into(), Arc::new(\|_\| None)))` blocks replaced by `spawn_loop(&state, &store, Arc::new(\|_\| None))` and six of the `task.abort(); let _ = task.await; store.close().await?;` tails replaced by `finish(task, store).await?`, the file scores 10.00. | same | probed |
| The test module uses `use super::*;` and the private `FakeChannel`, `FakeTicket`, `FakeState`; no production code refers to any of them. | `src/delivery.rs` | read |

## 3. Target shape

1. `src/delivery.rs` ends with `#[cfg(test)]` and `mod tests;` and loses the inline body (a move: no test body changes except items 3 and 4).
2. `src/delivery/tests.rs` holds the module body dedented by four spaces, imports unchanged (`use super::*;` and the others).
3. Two helpers, placed before the first test: `fn spawn_loop(state: &Arc<FakeState>, store: &Store, recheck: RecheckFn) -> tokio::task::JoinHandle<()>` (spawns `run(FakeChannel(state.clone()), store.clone(), "boot-a".into(), recheck)`) and `async fn finish(task: tokio::task::JoinHandle<()>, store: Store) -> anyhow::Result<()>` (aborts the task, awaits it ignoring the join error, closes the store).
4. Every test that has the exact spawn block or the exact tail uses the helper; a test with a different shape keeps its code (the one with the `move |message|` recheck passes its closure to `spawn_loop`). No other change to a test body.
5. No test is renamed, removed or added; the test count of `cargo test --lib delivery` is the same before and after.

## 4. Pins

None added: the move changes no behaviour and the nine tests are the pins. The developer records `cargo test --lib delivery` (count and names) before and after.

## 5. Mutation plan (tester)

A text pass: the set of test function names before and after is equal; each moved test body is identical to HEAD except the helper calls (the helper bodies are checked by reading). Three production mutants of `run` in a scratch snapshot (`target/scratch/3j18-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`): the recheck result ignored; the exited-channel branch removed; the head-of-line wait removed. Each must be killed by the same tests that kill it at HEAD (run the same three mutants against HEAD to compare), which shows the move did not weaken a test. Classify every difference.

## 6. Order of work and acceptance

1. `cargo test --lib delivery`, record names and counts. Then the move and the helpers.
2. Same test, same names and counts; `cargo test --no-fail-fast` (alone), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/delivery.rs src/delivery/tests.rs`: expected 10.00 and no warn for both.
4. `git status --short` shows only the two assigned files; scratch deleted.

## 7. Out of scope

Any production change, splitting the channels into modules (the production half is already 10.00), renaming a test, other test files.

## 8. Review record (pre-lock)

No consultant review: a mechanical test move with two helpers, every claim probed or read by the architect, and the consultant is saved for specs that change production code. The tester's text pass and the HEAD-versus-moved mutant comparison are the independent check.

## 9. Review record

Models: architect Claude Sonnet 5.5; no consultant review (section 8); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Implementation | developer | The first `cargo fmt --check` failed on the new file (formatter-only) | formatted, all final checks rerun on the final snapshot | engineering |
| Implementation | developer | Process: an ACK said the full suite could not be run, corrected one message later; two BLOCKED/progress messages while the suite ran (it takes about 9 to 20 minutes under load) | none needed, no code changed | engineering |
| Tester pass | tester | Survivor H1: a `finish` helper that drops the store without `close` is not noticed by any test. Classified unobservable: the helper is test-only code, and the old inline tail's `close` had no assertion either, so the move lost no check | no row; recorded here | engineering |
| Tester pass | tester | `a_later_message_waits_while_an_earlier_one_is_still_delivering` also passes when the loop never finds its boot id (H2), for the wrong reason | already true at HEAD; the other five tests kill that mutant | engineering |

Result: text pass clean (9 names equal; bodies identical apart from the six `spawn_loop` and six `finish` substitutions and rustfmt layout); the three production mutants of `run` are killed by the same tests at HEAD and after the move. cs: `delivery.rs` 10.00 (Low Cohesion and four duplication findings gone), `delivery/tests.rs` 10.00. The change is `engineering`: tests in their own file (the house form) and two named steps instead of nine and six copies. Fresh checks by the architect: `cargo test --no-fail-fast` 1952 passed, 3 ignored, clippy and fmt clean; whole tree 811 to 806.
