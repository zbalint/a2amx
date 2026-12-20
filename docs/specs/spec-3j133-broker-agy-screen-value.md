# Spec 3j133: the fake AGY screen is one named value, so `agy_screen_command` has no three-text signature (clears the row spec 3j131 introduced)

## 0. Status

LOCKED. Context `a2amx-broker-agy-screen-3j133-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `6c9c3eb` (spec 3j132; the scan baseline is `target/scratch/cand-3j132`, 344 findings). The pre-lock review ran on a consultant session that was not reset first ("consultant not fresh"). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/broker/agy.rs` only.

Does not touch: `src/`, `docs/` (the architect amends the 3j131 review record), every other test file, `agy_reset_target`, `AgyFixture`'s other methods, the activity-watcher tests (from `spawn_screen_session` on).

Public test seams, unchanged. Behavior-preserving test refactor.

## 1. Why

Spec 3j131 split the six-argument `agy_reset_target` into a pure `agy_screen_command(above: &str, composer: &str, redraw: Option<&str>)` and recorded the one row that split introduced, CodeScene `String Heavy Function Arguments` at `tests/broker/agy.rs:1` (`target/scratch/cand-3j131/findings.tsv:92`), as accepted. The owner's overseer did not accept it: a metric row introduced by a spec is still new even when the net count fell, and the review record is not approval to carry it. Spec 3j131's own review record is amended by this spec's commit (section 5).

The row points at a real readability cost, not only a metric: the two recheck tests call `agy_screen_command("", "", Some(redraw))`, two blank positional strings to say "the default screen", and `AgyFixture::start_with` takes an arbitrary shell `String` where the domain value is "what the fake agy paints". A value with named fields lets those tests name the one thing they vary. (`AgyFixture::start(harness, above, composer)` keeps two positional texts for its 11 callers; it is not changed here, and the swap hazard it carries is not the reason for this spec.)

Shape (not a wrapper that hides arguments: the type is the domain thing, "what the fake agy paints, and what it repaints on the first input byte"):

```rust
/// What a fake agy target paints: `above` the composer rules, the `composer` text, and, when
/// `redraw` is given, a repaint once the first input byte arrives.
#[derive(Default)]
struct AgyScreen<'a> {
    above: &'a str,
    composer: &'a str,
    redraw: Option<&'a str>,
}

impl AgyScreen<'_> {
    /// The shell command that paints it.
    fn command(&self) -> String
}
```

`command` has the body of the old `agy_screen_command`, unchanged (`self.above`, `self.composer`, `self.redraw`). `agy_screen_command` is removed.

Alternatives rejected: adding a non-text argument to leave the ratio (gaming); two functions `agy_screen_command(above, composer)` and `agy_redraw_command(..)` (the redraw clause must sit before `exec cat` in one command, so two functions duplicate the shell text); changing the 11 `AgyFixture::start(harness, above, composer)` callers to struct literals (`start` has two text arguments, is not flagged, and every caller reads naturally with them; only the redraw callers need the third field).

## 2. Target shape

2.1 Replace `agy_screen_command` (lines 3-17, with its doc comment) by `AgyScreen` and `impl AgyScreen { fn command }` as above.

2.2 `AgyFixture::start_with(harness: Harness, screen: AgyScreen<'_>)` builds `screen.command()` for `agy_reset_target`; `start` becomes `Self::start_with(harness, AgyScreen { above, composer, redraw: None }).await`.

2.3 The two recheck tests: `AgyFixture::start_with(Harness::Agy, AgyScreen { redraw: Some(redraw), ..AgyScreen::default() }).await` (rustfmt may wrap it; keep its output).

2.4 `agy_default_delivery_is_auto`: its target call becomes `agy_reset_target(&mut admin, Harness::Agy, None, AgyScreen::default().command()).await`.

Nothing else changes: the redraw strings, markers, assertions and the shell text stay byte for byte.

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the only `agy.rs` finding after 3j131 is `String Heavy Function Arguments` at line 1 | `target/scratch/cand-3j131/findings.tsv:92` (`rg agy.rs`) | probed |
| 2 | `agy_screen_command` has four callers: `AgyFixture::start` (`:85`), `agy_default_delivery_is_auto` (`:169`), the two recheck tests (`:282`, `:299`), none outside `agy.rs` | `rg -n "agy_screen_command" tests` | probed |
| 3 | String Heavy Function Arguments is a file-level ratio of string-typed parameters over the file's functions (the row is at line 1, not at a function); a hand count of non-self arguments: before 3j131 (`4274bdd`, not flagged) 22 arguments, 12 string-typed (10/22 if `Option<&str>` and `Vec<String>` are not counted); at `a0a0739` (flagged) 25, 14 (12/25); after this spec 22, 10 (9/22), at or below the last unflagged state under both rules. The count is the consultant's, CodeScene's rule is unknown, the scan decides | consultant hand count, then the scan | read (counts), scan to follow |
| 4 | the body of `agy_screen_command` reads the three arguments only as `above`, `composer`, `redraw` and `unwrap_or("")` on `redraw` | `agy.rs:5-17` | read |
| 5 | `AgyFixture::start_with` has three callers after the change (`start` and the two recheck tests) | `rg -n "start_with" tests/broker/agy.rs` | to probe after implementation |
| 6 | `tests/broker` lists 84 tests, unchanged | `cargo test --test broker -- --list` | probed (84 at `6c9c3eb`) |

## 4. Out of scope

The shell text, `agy_reset_target`, the fixture's other methods, `spawn_screen_session` and the activity tests, the `AgyFixture::start` callers, any other file.

## 5. Acceptance

- `cargo test --test broker` passes twice (84 tests, names unchanged); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`; `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- `rg -c "agy_screen_command" tests/broker/agy.rs` is 0; `rg -n "AgyScreen" tests/broker/agy.rs` lists the type, the impl, `start_with`'s parameter, `start`'s literal, the two recheck literals (each wrapped by rustfmt over several lines) and the default-delivery call.
- Whole-tree scan against `cand-3j132` (`git add -u tests`): `agy.rs:1` `String Heavy Function Arguments` cleared and nothing added. If the row is not cleared, or a new row appears (the two recheck tests now share about six more identical lines of a wrapped struct literal, so a Code Duplication row on that pair is the named risk), the architect reverts to the 3j131 shape (`git checkout` of the file) and records the row for the owner; no further helper is added to clear it.
- Tester pass in a scratch snapshot: helper mutants (`command` drops the redraw clause: both recheck tests fail; `command` swaps `above` and `composer`: the composer and busy tests fail as in 3j131, the Generic spinner test survives; `start` swaps the two fields it passes: same family; `start_with` uses `Some(Deliver::Hold)`: the five tests of 3j131). The src mutants of 3j131 are not rerun: the production code and what the tests assert are unchanged. Each converted test passes alone twice. The tester uses `ulimit -S -u` only (never plain `ulimit -u`), deletes only paths it created, and leaves the owner's `AGENTS.md` alone.
- The architect appends to spec 3j131's review record a line that the String Heavy row it accepted was reversed by this spec (and why).
