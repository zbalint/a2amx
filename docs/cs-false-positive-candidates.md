# CodeScene and Sonar false-positive candidates (awaiting owner decision)

Status: DRAFT reconstruction, 2026-11-30; rows 1 to 5b re-checked 2026-12-01. Nothing here is dismissed. Per the owner rule, a finding is
dismissed only by an owner-approved entry in `.codescene/code-health-rules.json` (CodeScene) or an owner-approved
Sonar status change. Until then every finding below still counts in the whole-tree total (815 at 6581000).

Sources searched: `## Review record` sections and triage tables in `docs/specs/`, the SALTMDB backlog
classification of 2026-11-30 (consultant read, not re-verified finding by finding by the architect), and the
`cs delta` advisories of the pre-push runs. Before the 2026-11-30 session compaction there was no central list, so
earlier candidates that were only discussed in chat or in compacted context may be missing. Completeness is not
claimed. Each row says how well it is verified.

## CodeScene

| # | File and finding | Why it may be a false positive | Recorded in | Verified |
| --- | --- | --- | --- | --- |
| 1 | `src/store.rs` async wrappers: Code Duplication at lines 279, 300, 318, 338 | the wrappers differ in the call they forward; a macro would read worse | backlog classification | architect read code and `cs check`, 2026-12-01: holds |
| 2 | `src/store.rs` `open_system_message` / `has_earlier_open` duplication (lines 804, 839) | two distinct `EXISTS` queries (sender `daemon` and subject vs `seq <`) | backlog classification | architect read code, 2026-12-01: holds |
| 3 | `src/team/validate.rs` repeated `session X:` prefixes (lines 190, 224) | the message text is pinned by tests (`tests/team/reset_and_validation.rs`, `tests/daemon/session_creation.rs`, `tests/team/parse_sessions.rs`) | backlog classification | architect read code and tests, 2026-12-01: holds. The same file also has a real Complex Method (cc = 9, line 34), not a candidate |
| 4 | Large Assertion Blocks in `tests/attach_model`, `tests/status`, `tests/emulator_render` | literal expectations, one assertion per screen cell is the test | backlog classification | architect `cs check`, 2026-12-01: holds only for the Large Assertion Blocks. The same files also report Large Method (up to 212 lines in `attach_model/mouse.rs:309` since spec 3j37 split the file, 90 and 101 in `emulator_render.rs`, 76 in `status.rs`), Low Cohesion and Duplicated Assertion Blocks; those are not covered by this row |
| 5 | File-level findings on `src/client.rs`, `src/delivery.rs`, `src/codex.rs` | cohesive files; splitting would be cs-driven | backlog classification | architect `cs check`, 2026-12-01: `client.rs` Excess Arguments (spec 3ij) and the two Low Cohesion rows hold. `delivery.rs:398` (cc = 13) and `codex.rs:707` (cc = 15) are real Complex Method findings on the backlog (`delivery::run`, `codex::run`), not false positives |
| 5b | `src/grant.rs`: `GRANTS` table (Overall Code Complexity, String Heavy Function Arguments) | table-shaped | backlog classification | architect `cs check`, 2026-12-01: the classification was wrong for most of the file: `denial_help` (Large Method 128 lines, cc = 19, 5 arguments) and `parse_accepted` (cc = 12) were real findings, fixed by spec 3is (src/grant.rs 7.81 to 9.68). Residual: String Heavy Function Arguments only (the file-level share of string-typed arguments); it came back when the redundant `no_default_hides` guard was dropped, and clearing it would need an artificial parameter |
| 6 | Low Cohesion on `tests/broker/reset_diagnostics.rs` (11 functions) | a set of independent behaviour tests for one feature; a split would move code to satisfy the gate | spec 3ib Review record | accepted by architect, owner not yet asked |
| 7 | Low Cohesion on `tests/team/dry_run.rs` | same: tests of one command; the honest fix is a later spec that moves the old tests onto the helper | spec 3ih Review record | architect and consultant agree, owner not yet asked |
| 8 | Large Method on `tests/presence/remote_status.rs::attach_status_reports_remote_lease_and_gateway_lifecycle` (80 to 90 lines, threshold 70) and `tests/broker/reset_in_flight.rs::reset_real_omp_draft_hold_survives_margin_then_clears` (72 lines) | the 3ij rewrite made the attach calls multi-line (rustfmt); the tests are linear scenarios | `cs delta` advisory, spec 3ij push | not a false positive yet: could be fixed by a helper; decision pending |
| 9 | Large Method on `tests/relay/provider_seam.rs::SeamFixture::start` (73 lines after spec 3iy added one field line, threshold 70) | one linear fixture constructor (confined daemon, agent and token, gateway lease, config and pairing files, stub relay start, wait for the first sync); the only split a reader could name would return more than three things or create a single-caller helper to cut the count | spec 3iw Review record | architect read code and `cs check`, 2026-12-04: holds; tester agrees; owner not yet asked |
| 10 | Low Cohesion, Large Assertion Blocks and Code Duplication on `tests/slack/rest.rs` (14 findings) | scripted-reply tests of one REST client: the duplication is the fake's reply list and the assertion block is the request form under test; a split or a table would hide the behavior each test names | spec 3iz Review record | architect `cs check`, 2026-12-05; owner not yet asked |
| 11 | Low Cohesion, Code Duplication and two Large Methods on `tests/slack/watch.rs` (13 findings) | scripted WebSocket and REST fakes for one watch: each test spells its envelope and reply script, which is the behavior under test; a helper per script would hide the frames a test pins | spec 3j0 Review record | architect `cs check`, 2026-12-05; owner not yet asked |
| 12 | Code Duplication on `src/store.rs` at lines 279, 300, 318, 338 (the `Store` async facade) | each facade method clones its arguments and calls the matching synchronous SQL function through `self.run(..)` on a blocking thread (the AGENTS.md blocking-thread rule); a macro or generic wrapper would hide the argument ownership each call needs and read worse. Lines 804 and 839 (`open_system_message`, `last_message_age`: separate SQL functions of similar `query_row` shape) are not part of this row; they are an open design question for the next spec | architect read, 2026-12-09, `cs check src/store.rs` 9.09 | proposed, owner pending |
| 13 | Overall Code Complexity on `src/daemon/reports.rs` (score 9.38, 213 lines, no function-level finding) | the module holds five small handlers of what a session reports about itself; every function is short and linear, the mean cyclomatic count comes from many `?` and early returns on `Result` and `Option` (each counts as a branch), not from nested logic. The one honest readability gap is the `(i64, String)` tuples (`known[0].1`), a naming change that would not move the score; not worth a spec on its own | architect read, 2026-12-09, `cs check src/daemon/reports.rs` | proposed, owner pending |
| 14 | Excess Number of Function Arguments on `src/client.rs:155` (`Client::attach(self, session, force, size, mode)`, 5 counting the receiver) | a public client method of the library API, called at about 100 sites in the integration tests; the four arguments are the four independent inputs of the `Attach` request, and `attach::AttachRequest` already groups them for the interactive caller; a parameter object here would change every test call for the finding's sake | spec 3j44 section 4 | proposed, owner pending |
| 15 | Excess Number of Function Arguments on `src/commands/team/dry_run.rs:67` (`dry_run_report(home, origin, actions, existing, accepted)`, 5) | five distinct inputs of one report over a team plan: `home` and `origin` pass through to the cwd, the confine plan and the wiring, `existing` supplies the already-running confine mode, `accepted` the project's accepted grants; any one-function bundle would exist only for the count. The real clump is `(home, TeamOrigin)` at seven sites in `commands/team` (five functions and two structs), a separate design decision | spec 3j47 section 1 | proposed, owner pending |

Not false positives (real design choices, listed so they are not mistaken for FPs): `render_envelope` Excess
Arguments and `messaging.rs` Low Cohesion (spec 3go, a separate spec if the owner agrees); `Client::attach`
Excess Arguments = 5 counts `self` (spec 3ij, accepted as honest: distinct domain inputs).

## Sonar

| # | Finding | Why | Recorded in | Status |
| --- | --- | --- | --- | --- |
| 9 | `typescript:S4158` at `extension/omp.ts:472` (`TOOLS` always empty) | `TOOLS` is a placeholder filled at render time | spec 3al section 8 | proposed, owner pending |
| 10 | `typescript:S8786` at `extension/omp.ts:403` | bounded 2048-byte input | spec 3al section 8 | proposed, owner pending |
| 11 | `rust:S2629` at `src/store.rs:167` | was: `error` is an `anyhow::Error` inside an `Err` arm; `with_context` exists only on `Result` and `Option` | spec 3al section 8 | resolved by the 3it follow-up: `close` builds the join context with `Err(shutdown_error).with_context(\|\| ..)`, so the finding is fixed, not dismissed |
| 12 | `javascript:S7747`, `javascript:S9382` in `tests/omp_extension/harness.mjs` | splice-while-iterating loop, two bounded retry loops | spec 3al section 8 | already marked false positive on the owner's instruction (2026-10-16) |

## What the owner decides

For each CodeScene row: approve a rules-file entry (rule weight or threshold, per path glob such as `tests/**`),
or reject it and the finding is fixed. Rows 1 to 5b were re-checked by the architect on 2026-12-01 (see the Verified column); rows 1 to 3 hold,
rows 4, 5 and 5b were narrowed because the same files carry real findings the classification had lumped in.
