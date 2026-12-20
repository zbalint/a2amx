# Spec 3j131: the broker AGY tests build the fake screen apart from the session, and the delivery recheck tests use `AgyFixture`

## 0. Status

LOCKED. Context `a2amx-broker-agy-fixture-3j131-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `4c1c8de` (spec 3j130). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/broker/agy.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/broker/main.rs` and every other file, `spawn_screen_session`, `wait_screen_contains`, the activity-watcher tests (lines 373 to 648), the other `AgyFixture` tests (their bodies stay, apart from the one call named in section 2.4).

Public test seams, unchanged: the real daemon, `Request::NewSession` with a fake agy screen, `send`/`status`, `Request::Reset` and `Request::Explain`. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j130/findings.tsv` (352 findings), five rows in `tests/broker/agy.rs`: `:3` Excess Number of Function Arguments (6, `agy_reset_target(admin, harness, above, composer, deliver, post_input)`), and Code Duplication at `:181`, `:270`, `:298`, `:354`.

- The six arguments are two groups: what the fake agy prints (`above`, `composer`, the optional redraw after the first input byte), which the helper already turns into one shell command string, and how the session is created (`harness`, `deliver`). The shell-command text is a pure function of the first group and is the part a reader has to understand; it sits inside a session-creating function.
- `AgyFixture` (daemon, admin, target, dir; `start`, `sender`, `hold_human_draft`, `assert_reset_busy`, `finish`) already exists for the tests that start the target with `Deliver::Auto` and no redraw. The two recheck tests (`agy_delivery_recheck_with_pasted_composer_is_submitted` at `:270`, `agy_delivery_recheck_without_composer_is_unsubmitted` at `:298`) and `agy_default_delivery_is_auto` re-spell the same eight setup lines by hand (tempdir, daemon, admin, sender, target, ready); the first two are the duplicated pair at 270 and 298. They differ from the fixture only in the redraw (and `agy_default_delivery_is_auto` in `deliver: None`).
- `:181` and `:354` are the two tests whose 7-line `reset_rejection_admin(.., "draft_present", "composer not empty")` call is identical.

Prior disposition: spec 3j62 accepted the six arguments of `agy_reset_target` as a finding to keep ("three callers need every argument and a parameter object would only move the count") and named the condition for reopening it: the redraw tests folded into the fixture without a wrapper. This spec meets that condition (the two recheck tests move onto `AgyFixture::start_with`) and replaces the rejected parameter object with a different design, a pure command builder split by role (what the fake screen prints, versus how the session is created). The order change of the sender session has precedent: 3j62 made the same change for the fixture tests, and `agy_delivery_while_turn_in_flight_is_submitted` already creates its sender after the ready target and asserts `m_1`.

Target (a hand count, to be confirmed by the scan): the argument row, the duplicated recheck pair (270, 298) cleared; `:181` and `:354` expected to clear with the named assertion below. The recheck pair keeps parallel tails (`accepted(send ..)`, `wait_screen_contains`, `wait_status`) that differ in the redraw text, the marker, the state predicate and the final assertion; if a duplication row remains on 270/298 or on 181/354 it is read and recorded as parallel on purpose, and no further helper (for example a `recheck(redraw, marker, predicate)`) is added to clear it. A `String Heavy Function Arguments` row on the new `agy_screen_command` (3j62 cleared one on this helper) is a risk the scan would show: it is recorded, not contorted away.

Alternatives rejected: a parameter struct `AgyScreen { above, composer, redraw }` (three strings that are only ever turned into one command; a pure function returning the command says it better and adds no type); a boolean or enum flag on `AgyFixture::start` for the redraw (a new parameter on the helper every other caller uses, the second 3et lesson: no second flag); changing `agy_default_delivery_is_auto` to the fixture (it needs `deliver: None`, which the fixture does not offer and no other test needs).

## 2. Target shape

2.1 A pure builder, the text of the old `agy_reset_target` up to the session request:

```rust
/// The shell command a fake agy target runs: it paints `above`, the composer rules and
/// `composer`, and, when `redraw` is given, repaints once the first input byte arrives.
fn agy_screen_command(above: &str, composer: &str, redraw: Option<&str>) -> String
```

Body: the old `rules`, the `format!` with the old `redraw` handling (`redraw.unwrap_or("")`, empty means no `head -c 1` clause), the same escapes and text, unchanged.

2.2 The session creator loses the two screen arguments and takes the command:

```rust
async fn agy_reset_target(
    admin: &mut Client,
    harness: Harness,
    deliver: Option<Deliver>,
    command: String,
) -> String
```

Body: the old `NewSession` request with `argv: vec!["sh".into(), "-c".into(), command]`, unchanged otherwise.

2.3 `AgyFixture` gains one constructor, and `start` delegates to it:

```rust
async fn start(harness: Harness, above: &str, composer: &str) -> Self {
    Self::start_with(harness, agy_screen_command(above, composer, None)).await
}

async fn start_with(harness: Harness, command: String) -> Self   // the old `start` body, `Some(Deliver::Auto)`
```

(`start_with` is the old `start` body with the command passed in; the two recheck tests call it directly, so it is not a single-caller helper, and `start` keeps its three arguments for its 11 callers.)

2.4 The three tests:

- `agy_delivery_recheck_with_pasted_composer_is_submitted`: `let mut f = AgyFixture::start_with(Harness::Agy, agy_screen_command("", "", Some(redraw))).await; let mut sender = f.sender().await;`, then `accepted(send(..))`, `wait_screen_contains(f.dir.path(), &f.target, "pasted envelope")`, the status wait, `f.finish().await`. The redraw text and every assertion stay.
- `agy_delivery_recheck_without_composer_is_unsubmitted`: the same shape with its own redraw, `"MCP"` and the `screen_not_ready` detail assertion.
- `agy_default_delivery_is_auto` keeps its hand-written setup (it needs `deliver: None`): its target call becomes `agy_reset_target(&mut admin, Harness::Agy, None, agy_screen_command("", "", None)).await`.
- The shared `draft_present`/`composer not empty` assertion gets a name on the fixture: `async fn assert_reset_rejected_composer_not_empty(&self)` calls `reset_rejection_admin(self.dir.path(), &self.target, "draft_present", "composer not empty").await`, and the two tests at `:181` and `:354` call it (two callers, named by the reason it pins; the name avoids `human_draft`, the other `draft_present` source in this file). It is a fixed-argument call over `reset_rejection_admin`, so it is tagged `cs-driven` in the review record unless the design read finds it clearer.

Order change to note: in the two recheck tests the sender session is now created after the target is ready, instead of before it is created. Message ids (`m_1`) and names do not depend on the order.

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | five rows in `agy.rs`: 3 (6 arguments), 181, 270, 298, 354 (duplication) | `target/scratch/cand-3j130/findings.tsv` | read |
| 2 | `agy_reset_target` has four callers: `AgyFixture::start` (`:85`), `agy_default_delivery_is_auto` (`:156`), and the two recheck tests (`:276`, `:304`), none outside `agy.rs` | `rg -n "agy_reset_target\(" tests` (older specs name it in prose only) | probed |
| 3 | `AgyFixture::start` has 11 callers and starts with `Some(Deliver::Auto)` and no redraw | `rg -n "AgyFixture::start\(" tests/broker/agy.rs` (11), `agy.rs:80-98` | probed |
| 4 | the two recheck tests and the default-delivery test spell the same eight setup lines | `agy.rs:150-160, 269-296, 297-323` | read |
| 5 | `:181` and `:354` bodies call `reset_rejection_admin(f.dir.path(), &f.target, "draft_present", "composer not empty")` identically | `agy.rs:180-191, 353-364` | read |
| 6 | `tests/broker` lists 84 tests, the change keeps 84 | `cargo test --test broker -- --list` | probed (84 after 3j130) |
| 7 | `wait_screen_contains(home: &Path, target: &str, marker: &str)` | `agy.rs:48` | read |

## 4. Out of scope

`spawn_screen_session` and the activity tests (`:373` onward), the `sleep(2200)` timing in the stale-hold tests, the `AgyFixture` method set otherwise, `tests/broker/main.rs` helpers, any change to the fake screen text.

## 5. Acceptance

- `cargo test --test broker` passes twice (84 tests, names unchanged); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn agy_reset_target" -A6 tests/broker/agy.rs` shows four parameters; `rg -n "agy_reset_target\(" tests/broker/agy.rs` lists exactly two call sites (the fixture's `start_with` and `agy_default_delivery_is_auto`) plus the definition.
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j130`: `agy.rs:3` and the two recheck duplication rows cleared; `:181` and `:354` read, and recorded if they remain; nothing added.
- Tester pass in a scratch snapshot: hand mutants of the tests' own helper (not `src/`): `agy_screen_command` drops the redraw clause (the two recheck tests must fail); `agy_screen_command` swaps `above` and `composer` (expected: the four tests with a `"draft"` composer and the busy tests fail, the Generic spinner test survives; name them); `start_with` uses `Some(Deliver::Hold)`; `start_with` passes `None` instead of `Some(Deliver::Auto)` (expected equivalent: the agy default is Auto, pinned by `agy_default_delivery_is_auto`); and src mutants: `src/session.rs:648` the `screen_not_ready` branch; `src/session/reset.rs` `agy_gate_reason` (about `:135-149`, the `DRAFT_PRESENT` "composer not empty" and `BUSY` "turn in flight" results), `STALE_DRAFT_MARGIN` (`:11`) and `human_draft_is_quiet` (`:78-83`) run with `cargo test --test broker agy` or, for the reset family, `cargo test --test broker reset`, each against the old and the new file. Each converted test passes alone twice. The tester uses `ulimit -S -u` only (never plain `ulimit -u`), deletes only paths it created, and leaves the owner's `AGENTS.md` alone.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | the 6-argument finding was already accepted in spec 3j62, which named the reopen condition; the draft did not cite it | section 1 cites 3j62 and says what is new (pure builder split by role, redraw tests folded into the fixture) |
| draft review | consultant | the recheck pair had no fallback if a duplication row remained; no ban on a further helper | fallback and ban added to section 1 |
| draft review | consultant | tester mutant anchors named `src/session.rs` for gates that live in `src/session/reset.rs` | anchors corrected to `agy_gate_reason`, `STALE_DRAFT_MARGIN`, `human_draft_is_quiet` |
| draft review | consultant | the `None` delivery mutant was called unobservable; it is equivalent (agy default is Auto, pinned) | wording corrected |
| draft review | consultant | the new method name `..._for_composer_draft` could be confused with the `human_draft` hold reason | renamed `assert_reset_rejected_composer_not_empty`, tagged `cs-driven` |
| architect review | architect | the scan shows one new row, `String Heavy Function Arguments` on `agy_screen_command` (three text inputs by nature), which section 1 had named as a risk to record | recorded as accepted; net 352 to 348; see CodeScene below |

Times: not measured for this spec.

Mutants (tester, scratch snapshot, `ulimit -S -u`, all isolated): 11 run. Killed: redraw clause dropped (both recheck tests), above/composer swap (7 tests; the Generic spinner test survives, expected), `start_with` Hold (5 tests), `screen_not_ready` branch (recheck-unsubmitted test, new and old file), `DRAFT_PRESENT` and `BUSY` results (2 and 2 tests), `STALE_DRAFT_MARGIN`, `human_draft_is_quiet`, and two wrong-expectation mutants of the new assertion method. One survivor: `start_with` passing `None` instead of `Some(Deliver::Auto)`, equivalent (the default is Auto, pinned by `agy_default_delivery_is_auto`). The sender-before-target order has no seam, classified unobservable (precedent in `agy_delivery_while_turn_in_flight_is_submitted`). The src mutants were run on the old and the new file: no killing power lost.

CodeScene (whole tree, `scripts/codescene-count.sh`): 352 to 348. `tests/broker/agy.rs`: Code Duplication 4 to 0, Excess Number of Function Arguments 1 to 0, String Heavy Function Arguments 0 to 1 (`agy_screen_command`, `agy.rs:1`). Tags: the builder split and the fixture reuse are `engineering`; `assert_reset_rejected_composer_not_empty` is `cs-driven` (fixed-argument call over `reset_rejection_admin`, two callers, named by the reason it pins). The new String Heavy row is recorded as accepted: three text inputs are the helper's whole job, and a parameter object was rejected in 3j62 and again here.

Fresh checks (architect): `cargo fmt --check`, `git diff --check`, `cargo clippy --all-targets -- -D warnings` clean; no new suppressions; full `cargo test` exit 0, 75 `test result: ok`, 0 failed.

Amended after acceptance: the new `String Heavy Function Arguments` row recorded above as accepted was reversed by spec 3j133 (the three text inputs of `agy_screen_command` became the named fields of `AgyScreen`; scan 344 to 343, row cleared). A row a spec introduces is new even when the net count falls, and a review record does not approve carrying it: the 3j131 acceptance of that row was an architect miss, found by the owner's overseer before the push. The 3j131 table row "recorded as accepted" and the section 1 fallback that allowed it are superseded.
