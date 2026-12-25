# Spec 3j195: one definition of an open message in the store's SQL

## 0. Status

LOCKED.

Scope: `src/store.rs`, and new tests under `tests/` (`delivery.rs`, `messaging/`, `daemon_cli/`, and
`common/` only for a shared helper). No schema, wire, CLI or behaviour change. Location: main
checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

A message is open while it is `pending` or `delivering` (`MessageState::is_open`,
`src/messaging.rs:302`). `src/store.rs` spells that list out seven times: restart recovery,
queue admission, the two `fail_open` updates, open counts, the open system notice and
earlier-message ordering. A new open state, or one edit missed, would classify messages
differently between them. Ledger E5 and E6 report two of the seven.

Rejected: binding the states as parameters (changes bind order and what SQLite can plan);
a column, view or function (schema change); formatting the SQL at run time.

## 2. `src/store.rs`

Add near the SQL helpers:

```rust
/// The SQL form of `MessageState::is_open`.
macro_rules! is_open_sql {
    () => {
        "state IN ('pending', 'delivering')"
    };
}
```

Use it through `concat!` at all seven sites, so each statement is a `&'static str` whose text,
ignoring line breaks and indentation, equals today's. Bind parameters and their order do not
change. The two `state IN ('delivering', 'submitted', 'unsubmitted')` lists and every
`state = 'pending'` are different sets and stay as they are.

## 3. Tests

First, on the old code: for each of the seven sites alone, in a scratch copy, reduce its list to
`('pending')` and run `cargo test --test delivery --test messaging --test daemon_cli`. Record the
failing test per site. For each survivor add one named test, through the daemon's public
interface, that has a message in `delivering` and asserts what that site does with it. If a site
cannot be reached without a new seam in `src/`, do not add one: report which and why.

## 4. Out of scope

Other SQL, `MessageState`, splitting `store.rs`, the ledger, changelog.

## 5. Acceptance

- `rg -c "'pending', 'delivering'" src/store.rs` prints 1.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- After the change, dropping `'delivering'` from the macro, and separately restoring each site to a
  literal `state IN ('pending')`, fails a named test for every site not reported under §3.
  Mutants in scratch only, bounded as `AGENTS.md` says.
- New tests pass on the old `src/store.rs` (contract tests).

## 6. Claims

| claim | where | verified |
| --- | --- | --- |
| seven sites use the pair | `src/store.rs` 479, 498, 712, 718, 792, 820, 853 | probed (`rg`) |
| no partial index or constraint depends on the text | `migrate`, `messages_recipient` is on columns only | read |
| `is_open` is `Pending \| Delivering` | `src/messaging.rs:302` | read |
| which tests already pin each site | | not checked; §3 establishes it |

## Amendment 1

From the consultant review. Replaces the test command in §3 and supplements its survivor rule: each
reachable survivor still gets one named test through the daemon's public interface. §5 is unchanged,
and its post-change mutant checks use this command.

- The mutant command is `cargo test --lib --test delivery --test messaging --test daemon_cli --test broker`.
  `src/delivery/tests.rs`, `a_later_message_waits_while_an_earlier_one_is_still_delivering`, is a
  library unit test that already seeds `delivering`; it is expected to kill the earlier-message
  ordering site (not yet run), so no new test is due there if it does.
  `tests/broker/storage_and_retention.rs`, `retention_includes_the_exact_nonzero_expiry_boundary`,
  seeds a `delivering` row and expects `daemon_restarted`, so it is expected to kill the recovery
  site (not yet run). A test in any binary counts as the kill, once it has been run against that
  isolated mutant and failed. Before adding a test for a survivor,
  look for an existing fixture or assertion outside these five targets too.
- New tests may also go under `tests/broker/`.
- A new test must tell its site apart from a neighbouring path that gives the same result. For the
  two `fail_open` updates, assert the exact `detail` (one is recipient exit, the other shutdown
  after the sessions are killed). For earlier-message ordering, normal in-flight serialization can
  hide the mutant: observe the queued message where no higher-priority hold applies.
- A site with no seam is reported, not forced. The architect records it in
  `docs/verification-debt.md`; the developer does not edit that file.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0. The macro is tagged `engineering`
by the consultant's review.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | architect | the spec was locked and assigned without a consultant review while the consultant was unreachable | owner direction: held, then reviewed; every spec is now reviewed before lock |
| draft review (after lock) | consultant | the test command left out `--test broker`, which already pins recovery, and did not warn against kills by a neighbouring path | Amendment 1 |
| draft review (after lock) | consultant | a library unit test already pins earlier-message ordering; `--lib` was missing | Amendment 1; the developer dropped two duplicate tests |
| architect review | architect | the shutdown test inlined its fixture and copied the composer-ready loop from `tests/delivery.rs` | `common::attach_ready`, a named fixture |
| architect review | architect | that fixture copied `status` and the send code of the other one | one `TestSender` |
| architect review | architect | the architect's mutant script mutated the wrong `insert_message` and `open_counts`, then reused a mutated base | the wrong run was discarded; the target lines were checked, and the tester's clean kills agree |

The per-session `fail_open` site has no test seam and is in `docs/verification-debt.md`.
`session::exit::tests::graceful_exit_holds_the_reset_guard_and_spaces_the_two_keys`, untouched here,
failed once under load in a tester scratch run and passed five reruns.
