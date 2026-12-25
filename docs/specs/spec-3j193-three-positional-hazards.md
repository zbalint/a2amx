# Spec 3j193: three places where values are matched by position

## 0. Status

LOCKED. **Scope:** `src/config/daemon_file.rs`, `src/team/resolve.rs`, `src/daemon.rs`,
`tests/daemon_cli/reset_audit.rs`. Does not touch any other file, `AGENTS.md`, `docs/`, or the
public configuration, command, wire and log formats. Main checkout, branch `develop`. Test seams:
`config::load_daemon` (already used by `tests/daemon_config_errors.rs`), the team file commands,
the daemon log. Context `a2amx-codescene-triage-2026-12-22`.

## 1. Why

In three places two or more values of one type are matched only by their position, so a reorder
compiles and is wrong. Ledger rows E56, E127 and E133. These are design changes; whether
CodeScene's rows clear is recorded, not required.

Rejected: newtypes for reset sender and target (they are used by one private function); a local
closure per limit (tried in spec 3j166, it did not read better).

## 2. `src/config/daemon_file.rs`: a source carries its key (E56)

Today `resolve_limits` (line 288) returns `[Source; 10]`, and `load_daemon` (lines 427-435) names
each source by zipping the `KEYS` table with `[listen_source, host_source, away_source]` chained
with that array. The names are right only while two orders agree.

- A private `type KeySource = (&'static str, Source);`.
- `resolve_counter` and `resolve_seconds` (lines 267-286) return the source paired with the `key`
  they were given: `anyhow::Result<(u32, KeySource)>` and `anyhow::Result<(u64, KeySource)>`.
- `resolve_limits` returns `anyhow::Result<(Limits, [KeySource; 10])>`; its ten bindings and the
  array keep their names and order.
- `load_daemon` builds `sources` as `[("listen", listen_source), ("host_name", host_source),
  ("owner_away", away_source)]` chained with the limit pairs, collected. `KEYS` stays as it is for
  its other uses and is no longer zipped here.

`LoadedDaemon::sources` keeps its type, names and order.

## 3. `src/team/resolve.rs`: pass the scope whole (E127)

`resolve_agent_allow(entries, own_team, session_name, private)` (line 68) becomes
`resolve_agent_allow(entries: &[String], scope: &TeamScope, session_name: &str)`, reading
`scope.name` and `scope.private`. Its one caller (line 23) passes `scope`, the team scope before
the per-session name change, and `&session.name`. `resolve_agent_allow_entry` is unchanged.

## 4. `src/daemon.rs`: a reset attempt's two names (E133)

`reset_audit(sender, target, outcome, step)` (line 191) takes two adjacent `&str` names. Replace it
with a private type declared outside the `impl` block:

```rust
/// Who asked to reset which session, for the audit line every attempt leaves.
struct ResetAttempt<'a> {
    sender: &'a str,
    target: &'a str,
}

impl ResetAttempt<'_> {
    fn log(&self, outcome: &str, step: Option<(usize, usize)>) {
        // the same tracing::info! call, fields and message as today
    }
}
```

`reset_session` (line 249) builds it with named fields: once with the given `reference` in the
unknown-session branch, and once with `target_address` for the three later calls. The log line's
fields, their order and the message stay the same.

## 5. `tests/daemon_cli/reset_audit.rs`: pin who and whom

No test pins the audit line's `sender` and `target`, so swapping them would pass. Add, **before**
changing `src/daemon.rs`, one named test
`reset_audit_names_the_sender_and_the_target`: the same gate rejection as
`reset_audit_logs_step_one_of_one_on_gate_rejection`, then assert that one
`session reset attempt` line contains both `sender="admin"` and `target="worker@`. Share the
fixture's start-and-create steps with the existing test through a named function rather than
copying them. It passes on the old code (a contract test).

## 6. Out of scope

Every other function in these files, `resolve_reference`, `KEYS`, the other ledger rows, the
changelog (no user-visible change).

## 7. Acceptance

1. `cargo test --test daemon_cli --test daemon_config_errors --test config --test team`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass. Full `cargo test` passes
   (architect).
2. Test count: plus 1 in `daemon_cli`, otherwise unchanged; no existing assertion changed.
3. The new test passes before and after the `src/daemon.rs` change.
4. Mutation check in a bounded scratch copy, each naming the failing test: (a) swap `sender` and
   `target` where the `tracing::info!` call reads them; (b) give `resolve_seconds` for
   `limits.lease` the key `limits.code_ttl`; (c) swap `("host_name", ..)` and `("owner_away", ..)`
   sources, keeping the names; (d) in `resolve_agent_allow`, treat every scope as
   private. The tester reruns them and adds its own.
5. CodeScene: report the findings of the three source files before and after. A finding that stays
   is not a failure and gets no further change.

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| sources are named by zipping `KEYS` with two positional arrays | `daemon_file.rs:427-435` | read |
| every key's source is pinned by name and position | `tests/daemon_config_errors.rs:420-520`, `tests/config/daemon_file.rs:58,132` | read (grep of assertions) |
| `resolve_counter`, `resolve_seconds` have no caller outside `resolve_limits` | `rg 'resolve_counter\|resolve_seconds' src` | probed |
| `resolve_agent_allow` has one caller | `rg resolve_agent_allow src` | probed |
| `reset_audit` has four callers, all in `reset_session` | `daemon.rs:252,257,262,266` | probed |
| the audit tests assert step and outcome only | `tests/daemon_cli/reset_audit.rs`, `tests/daemon_cli/main.rs:100-115` | read |

## Amendment 1 (2026-12-25): wording, and the audit line pinned whole

From a source review of this spec by the owner's assistant and from the tester pass. The three source
changes of §2 to §4 are unchanged.

- **§3 wording.** The caller passes the team scope as given (`scope`, not the per-session copy) and
  `&session.name`, which at that point is already the prefixed name. Every diagnostic keeps naming
  the prefixed name, and the checks keep their order.
- **§4 wording.** The line's fields are `sender`, `target`, `outcome`, `step`, in that order. In the
  unknown-session branch `target` is the reference as received; in the other three it is the
  canonical address.
- **§5.** Edit scope gains `tests/daemon_cli/main.rs` and `tests/daemon_cli/notice_pins.rs`, only for
  this: `start_daemon_with_info_log` takes a second argument, extra `daemon start` options, passed by
  its three callers (empty except in `reset_audit.rs`).
  - `reset_audit.rs` starts its daemons with `--host-name host-a`.
  - `reset_audit_names_the_sender_and_the_target` asserts that one line contains, contiguously,
    `session reset attempt sender="admin" target="worker@host-a" outcome="not_ready" step=Some((1, 1))`
    (adjust only the order of message and fields to what the old code prints, and report it).
  - A second named test, `reset_audit_names_an_unknown_reference_as_it_was_given`: through the client
    API (`Client::connect(&home)`, `reset("nobody")`; the CLI resolves names itself and never reaches
    this branch), then one line contains
    `sender="admin" target="nobody" outcome="unknown_session" step=None` contiguously.
  - Both pass on the old `src/daemon.rs` (contract tests); show it in a scratch snapshot.
- **§6.** `show_daemon` still zips `KEYS` with `loaded.sources` by position and ignores the carried
  names. That is a separate open improvement; E56 covers the producer only.
- **§7.** Test count: plus 2 in `daemon_cli`. Added mutants: (e) in `ResetAttempt::log`, write the
  `target` field before `sender`; (f) in the unknown-session branch, pass `sender` as `target`. Both
  survived the tests of the unamended spec.
- **Claims correction.** The audit tests of the unamended tree assert the step, and an outcome only in
  `tests/daemon_cli/reset.rs` (`step_timeout`), not on the gate rejection.

## Review record

Models: architect Claude Sonnet 5.6; developer Gemini Helium (Medium), one model slot; tester
`opencode-go/deepseek-v4.1-flash`. No independent spec review: the consultant's app-server was
unreachable and the review request was never delivered. The owner's assistant gave a source review of
the spec's substance after the lock; it is advice, not a peer review.
BLOCKED/amend cycles: 0 (one amendment, before acceptance). All three source changes are
`engineering` in the architect's judgement; no consultant confirmed the tags.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| assistant review | owner's assistant | `show_daemon` still zips `KEYS` with the sources by position | recorded as a separate open item (ledger) |
| assistant review | owner's assistant | §3's "before the per-session name change" could be read as applying to `session.name` | Amendment 1 |
| assistant review, tester pass | assistant, tester | the new test did not pin the unknown-reference target; a mutant there survived | Amendment 1, second named test |
| tester pass | tester | a swapped field order in the audit line survived | Amendment 1, one contiguous string |
| tester pass | tester | the claim that the audit tests assert outcome was wrong for the gate rejection | corrected in Amendment 1 |
| architect review | architect | the first tester plan and developer plan were gone from `target/scratch/3j193/` after the developer's second pass | noted; the reports carry their results |
| architect review | architect | the fixture option in `tests/daemon_cli/main.rs` added one String Heavy finding there, so the raw total stays 181 | recorded in the ledger; the fixture is not reshaped for the ratio |

Mutants: all killed on the accepted tree. Spec's (a) to (d) and the tester's three further kills on
the first pass; (e), (f) and one more on the amendment; the architect's two (resolved branches log
the raw reference; one limit carries another's key). No survivor is left open.
Architect checks on the accepted tree: `cargo test` 2380 passed, 0 failed, 3 ignored; clippy and fmt
clean.
