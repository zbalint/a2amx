# Spec 3j129: the broker tests open a hold session through `hold_session`, and `session` names its one varying input

## 0. Status

LOCKED. Context `a2amx-broker-session-helper-3j129-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `dcabb21` (spec 3j128).

Scope (may edit): `tests/broker/main.rs` (`session`, `hold_session`), and the call sites of `session(` in `tests/broker/agy.rs` (4), `storage_and_retention.rs` (7), `reset_basics.rs` (1), `quota.rs` (2), `limits_and_lifecycle.rs` (1).

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/common/` (`new_agent` and `new_team_agent`, whose argument rows are a suite-wide design for a later spec), every other helper, every other test line, the 6-argument helper at `agy.rs:3`.

Public test seams, unchanged: the real daemon and the authenticated client of a session. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j128/findings.tsv` (355 findings): `tests/broker/main.rs:57` Excess Number of Function Arguments (5) on `session(admin, dir, name, harness, deliver)`. Of its 15 direct callers, 12 pass `Harness::Generic, Deliver::Hold`, which is what `hold_session` already spells in three arguments, and each of the 12 re-spells it in a 7-line call. Only `quota.rs` (Claude and OMP, both hold) and one site in `limits_and_lifecycle.rs` (Claude, `Deliver::Auto`) differ.

Target:

- the 12 Generic/Hold sites call `hold_session(&mut admin, dir, name)`;
- `session` loses `deliver`: `session(admin, dir, name, harness)` opens a hold session of that harness (its two callers, in `quota.rs`), and `hold_session` delegates to it with `Harness::Generic`;
- the one `Deliver::Auto` site in `limits_and_lifecycle.rs` calls `common::new_agent` and `Client::connect_addr` itself, because it is the only caller that needs auto delivery and the reason (the recipient must be a native-delivery Claude session) is visible at that call.

Alternatives rejected: a `SessionSpec` struct (one field varies in practice, a type for it adds a layer for three callers); keeping `deliver` and moving to `common` (the `common` rows are the larger design, later spec); a `deliver` default through `Option` (hides which sessions hold).

## 2. Target shape

```rust
/// Opens a session of `harness` whose deliveries are held.
async fn session(
    admin: &mut Client,
    dir: &Path,
    name: Option<&str>,
    harness: Harness,
) -> (String, String, Client) {
    let (id, token, address) = common::new_agent(admin, dir, name, harness, Deliver::Hold).await;
    let client = Client::connect_addr(address, &token).await.unwrap();
    (id, token, client)
}

async fn hold_session(admin: &mut Client, dir: &Path, name: Option<&str>) -> (String, String, Client) {
    session(admin, dir, name, Harness::Generic).await
}
```

Call sites: every `session(&mut admin, dir, Some(n), Harness::Generic, Deliver::Hold)` becomes `hold_session(&mut admin, dir, Some(n))`, keeping the binding pattern. The two `quota.rs` calls drop `Deliver::Hold`. The `limits_and_lifecycle.rs` site becomes:

```rust
let (_, token, address) = common::new_agent(&mut admin, dir.path(), Some("recipient"), Harness::Claude, Deliver::Auto).await;
let _recipient = Client::connect_addr(address, &token).await.unwrap();
```

(rustfmt expands the first line to about 8; that is expected.) The binding keeps the client alive as `_recipient`, as today. No import changes: every converted file uses `use super::*`, and `main.rs` still names `Harness` and `Deliver`. Each converted call keeps its first two arguments as today (`agy.rs:104` passes `&mut self.admin, self.dir.path()`) and its binding pattern; `storage_and_retention.rs:125` stays `let _ = ..` (the client drops at once, as today; do not rename it to `_recipient`). Tag: `engineering` (12 sites stop re-spelling a helper that exists; the Auto site shows why it is the odd one out).

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the finding is one row `main.rs:57`, five arguments | `target/scratch/cand-3j128/findings.tsv` | read |
| 2 | 15 direct `session(` callers: agy 4, storage 7, reset_basics 1, quota 2, limits 1 | `rg -n "[^_a-z]session\(" tests/broker` (17 hits with the definition and the `hold_session` body) | probed |
| 3 | 12 of them pass `Harness::Generic, Deliver::Hold`; quota passes Claude and OMP with Hold; limits passes Claude with Auto | `rg -n -A6 "[^_a-z]session\($" tests/broker/{agy,limits_and_lifecycle,storage_and_retention,reset_basics,quota}.rs` | probed |
| 4 | `hold_session` has 43 hits today (callers plus its definition) | `rg -n "hold_session\(" tests/broker` | probed |
| 5 | `common::new_agent(admin, dir, name, harness, deliver)` returns `(id, token, address)` | `tests/common/mod.rs:414` | read |
| 6 | `tests/broker` lists 81 tests | `cargo test --test broker -- --list` | probed |

## 4. Out of scope

`tests/common/mod.rs` rows (85, 122, 414, 424: a shared agent-spec design for a later spec), `agy.rs:3` (6 arguments) and the `agy.rs` duplication rows, `quota.rs:14` Large Method, `limits_and_lifecycle` duplications, any `hold_session` caller that already uses it.

## 5. Acceptance

- `cargo test --test broker` passes twice (81 tests); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- The compiler rejects any leftover five-argument call. Conversion checks: `rg -n '[^_a-z]session\(' tests/broker` lists exactly four lines (the definition and the `hold_session` body in `main.rs`, `quota.rs` two calls); `rg -c 'hold_session\(' tests/broker` gives agy 4, storage_and_retention 7, reset_basics 1, limits_and_lifecycle 27, sessions_and_naming 15, main 1 (55 total, from 43); `rg -n 'Deliver::' tests/broker/main.rs tests/broker/quota.rs` shows only the `session` body's `Deliver::Hold` plus the existing struct-literal lines; `rg -n -B3 -A3 'Deliver::Auto' tests/broker/limits_and_lifecycle.rs` shows the inlined `new_agent` site.
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j128`: `main.rs:57` cleared, nothing added. Rows that move line numbers are matched by file and kind; a duplication row in `agy.rs`, `storage_and_retention.rs` or `reset_basics.rs` that disappears because its calls shrank is a bonus, to be recorded, not a mismatch.
- Tester pass: no `src/` mutants are needed (the diff changes only how tests open sessions). In a scratch copy of `tests/broker/main.rs` the tester runs `session` with `Deliver::Hold` changed to `Deliver::Auto`, runs the whole `cargo test --test broker`, and names the tests that fail and the class of the survivors (many hold users may never observe the delivery mode: those are unobservable, not a gap, unless a message-delivery test passes). It also confirms by `rg` against `git diff` that each converted site was Generic/Hold before.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0 BLOCKED, 0 amendments. One tester blocker (environment, below).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: both acceptance greps were vacuous (single-line patterns over rustfmt-expanded calls; `[^)]*` stops at `dir.path()`) | replaced by per-helper `rg -c` call counts and listings, since the compiler already rejects a leftover five-argument call |
| draft review | consultant | F2: the tester mutation target (`hold_session` delivery) no longer exists after the change | mutation moved to `session`'s `Deliver::Hold` and the inlined Auto site |
| draft review | consultant | F3, F4, F5, F7: moot import sentence; unbound `token` in the Auto snippet; `session` silently means hold; `let _ =` and `&mut self.admin` call-outs | all fixed before lock (doc comment on `session`, snippet corrected, call-outs added) |
| tester pass | tester | first mutation attempt used a plain `ulimit -u`, which lowered the hard process limit to 306 for its persistent shell; a session reset does not restart the shell, so cargo could not run; two attempts failed | the architect's assignment had not said "soft limit only"; the owner restarted the tester; later assignments say `ulimit -S -u` only, recomputed per run (AGENTS.md wording to be tightened) |
| tester pass | tester | first baseline used a checkout-root cargo target by mistake | deleted its own dir, rerun with the required path |
| architect review | none | no problems found in the diff: it matches section 2 (+24/-109, 81 tests before and after) | accepted |

Times: not measured for this spec; the tester pass was delayed by the environment blocker (duration not measured).

Mutants (scratch copy, full `cargo test --test broker`): baseline 81 passed. M1 `session` `Deliver::Hold` to `Deliver::Auto`: 10 failed (six in `limits_and_lifecycle`, two in `sessions_and_naming`, two in `storage_and_retention`, all on `recipient_hold`), 71 survived; classified unobservable for the survivors, which never observe the delivery mode (two `limit_edge_*` tests exercise queued delivery to hold recipients but pin limits, not the mode; no security path). M2 inlined Auto site to Hold: killed by `not_ready_and_queued_hold_reasons`. No ledger rows. Lifetime review by the tester: no changed drop or shutdown order; `let _ =` at the storage site still drops the client at once.

CodeScene: 355 to 353 (`main.rs` Excess Number of Function Arguments, `storage_and_retention.rs` Overall Function Size; nothing added). Tags: `engineering`. Fresh checks by the architect: full `cargo test` 75 `test result: ok`, `exit=0`; clippy, fmt, `git diff --check` clean.
