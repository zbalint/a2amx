# Spec 3ig: `Request::NewSession` carries one `NewSession` struct

## 0. Status

LOCKED after consultant reviews m_10142 and m_10145 (all findings applied; no second review: the fixes are acceptance wording and counts, no rule changed). Context `a2amx-3ig-new-session-struct`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: consultant read m_10142 (recommends doing this as one spec; the shrinking of test literals is a separate optional follow-up and is not part of this one). A behaviour-preserving refactor: the JSON on the wire stays byte-identical.

Scope (may edit): `src/wire.rs`, `src/client/requests.rs`, `src/client.rs`, `src/commands/launch.rs`, `src/daemon/launch.rs`, `src/daemon/session_request.rs`, `src/daemon/serve.rs`, `src/daemon/trust.rs`, and every test file that names `Request::NewSession` or `NewSessionRequest` (`rg -l "Request::NewSession|NewSessionRequest" tests`, 40 files at the time of the draft), for the mechanical wrap only. `docs/architecture.md` line 413 says "wraps exactly one `NewSession` request": keep it true, edit only if it becomes wrong.
Does not touch: the serde attributes, field names, field order or types of the 16 fields; `Request::Confine`; any test's expected value, expected JSON or assertion; test literals' field lists (no shrinking, no `..Default::default()` in existing literals); CHANGELOG (no user-visible change).

## 1. Why

The 16 session-creation fields exist three times and are copied between the copies: the wire variant (`wire.rs:158-187`), `NewSessionRequest` (`client/requests.rs:20-37`, taken apart field by field in `create_session`, `:150-185`, only to write the same 16 fields into the variant), and `NewSessionValidation` (`daemon/session_request.rs:14-29`, a borrowed view of 13 of them filled by a destructure at `:106-135`). Three functions check that a `Request` is a `NewSession` again after `admit` has already proved it: `into_session_spec` (`daemon/launch.rs:47-64`), `create_session` (`:247-258`) and `validate_new_session_request` (`session_request.rs:106-124`), because `Admitted.request` is typed `Request`. Adding a field means editing all three copies and every test literal; the shortcut at `daemon/launch.rs:352-356` ("a wire field is deferred ... would force edits to the 29 `Request::NewSession` literals in tests") exists because of that cost, and its count is stale (tests hold about 84 literals, 23 `if let Request::NewSession { x, .. } = &mut req` mutation blocks and 2 `let ... else` deserialise pins).

Target shape (the consultant attacked it):
- `wire.rs`: `pub struct NewSession { ...the 16 fields, attributes moved unchanged... }`, deriving `Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default`; the variant becomes `NewSession(NewSession)`. `Default` is needed by later cleanups and costs nothing (`Harness` has `#[default] Generic`, `harness.rs:18-27`). Under `#[serde(tag = "type")]` a newtype variant that holds a struct writes the struct's fields beside `type`; the JSON is identical.
- `client`: `NewSessionRequest` is deleted; `Client::create_session(session: NewSession, confine)` builds `Request::NewSession(session)`. The re-export in `client.rs:17` and the two users (`commands/launch.rs:5,453`, `tests/client_requests.rs:8,492`) use `wire::NewSession`.
- `daemon`: `Admitted.request` is a `NewSession`; `admit` matches the variant once (after `split_confine`) and keeps its answer `expected new_session` for any other request (pinned by `tests/daemon/confine.rs:~236-246`). `into_session_spec(NewSession, ...)` and `create_session` lose their `else bail` arms. `NewSessionValidation` is deleted: `validate_session_inputs(&NewSession)`, `validate_team_and_role(&NewSession)` and `validate_confinement_preconditions(&NewSession, confined: bool)` read `session.name.as_deref()` where they used the view; `validate_new_session_request` stays as the three-call sequence taking `(&NewSession, confined)`, in the same order (inputs, team and role, confinement), every text unchanged. `create_session` keeps taking `Request`; `admit` stays the only place that unwraps it (do not move the unwrap into `serve.rs`: `Confine` wrapping a non-`NewSession` request must still answer `expected new_session`, and a bare `List` never reaches `admit`, `serve.rs:136`).
- `serve.rs:141` and `trust.rs:31` change only to `Request::NewSession(_)`; `serve.rs` passes the request on unchanged.
- `#[allow(clippy::large_enum_variant)]` and its shortcut comment stay (boxing would put `Box::new` into about 84 literals for no measured gain); the comment at `daemon/launch.rs:352-356` is corrected (it names a field that would now be a one-place edit; say so, drop the stale count).

Alternatives rejected: boxing the struct (no measurement); keeping `NewSessionRequest` as a second type (the copy this spec removes); shrinking the test literals with `..NewSession::default()` in the same spec (not mechanical: `Default` differs from `tests/common::new_session_request` in `deliver`, `cols` and `rows`, and `argv = []` or `cols = 0` is rejected by `validate_session_inputs`, so a literal shrunk too far becomes a rejection test; a separate, per-file, reviewed step); landing src and tests separately (the tests stop compiling at the first step).

## 2. Migration of the tests

Mechanical, one rewrite per form, with `ast-grep --rewrite` (Coding Standards 23): a literal `Request::NewSession { f: v, ... }` becomes `Request::NewSession(NewSession { f: v, ... })`; a pattern `Request::NewSession { team, .. }` becomes `Request::NewSession(NewSession { team, .. })` (a mutation block `if let Request::NewSession { team, .. } = &mut req { *team = x }` may stay in that wrapped form; replacing it by `req.team = x` is not possible on an enum and is out of scope); `NewSessionRequest` becomes `NewSession`. Each test crate or module that uses `NewSession` gets it through its existing `a2amx::wire::{...}` import (directory targets use `use super::*`, so the import goes in the target's `main.rs` or `common/mod.rs`, not in each module file). `rustfmt` may reflow a line the wrap pushes past 100 columns: `tests/wire/visibility.rs:387` is the only one (92 columns before). No expected value changes. A test that needs a changed expected JSON means the premise is wrong: stop and report BLOCKED.

## 3. Pins (all existing)

Behaviour pins that must stay green and untouched in their expectations: `tests/wire/requests.rs` (`:~26` exact string and round trip, `:~158-184`), `tests/wire/visibility.rs:~387` and `tests/human_inbound/remote_mode.rs:~218` (old JSON still deserialises), `tests/daemon/confine.rs:~236` (`expected new_session`), `tests/daemon/own_name_precedence.rs`, `tests/daemon/session_creation.rs` (the validation order and texts), `tests/client_requests.rs`. The developer lists, in the report, which of them fail if the `NewSession` struct loses a `skip_serializing_if` or `default` attribute (mutation check, scratch copy).

Mutants (tester): drop `skip_serializing_if` on one optional field of the struct (a wire pin fails); drop `#[serde(default)]` on `reset` (the old-JSON deserialise pin fails); make `admit` map a non-`NewSession` request to `NewSession::default()` instead of answering `expected new_session` (the confine pin fails: the answer becomes the dimensions error); validate `cols` and `rows` with `||` swapped for `&&` (`session_creation.rs` fails); drop the `team` validation call.

## 4. Claims (verified before locking)

| Claim | Where | How |
| --- | --- | --- |
| The variant has 16 fields; `NewSessionRequest` has the same 16 | `wire.rs:158-187`, `requests.rs:20-37` | read |
| Three `else` re-checks exist | `launch.rs:47,247`, `session_request.rs:106` | read |
| `Admitted.request` is a `Request` | `session_request.rs:10` | read |
| `src/main.rs` builds no `Request::NewSession` | `rg "Request::NewSession" src` shows only the files above | probed |
| `Harness` implements `Default` | `harness.rs:18-27` | read (consultant) |
| An internally tagged enum accepts a newtype variant that holds a struct, JSON unchanged | serde documentation | read; the wire pins are the probe; the developer shows them green before touching anything else |
| `expected new_session` is pinned | `tests/daemon/confine.rs:244` | read |
| Test sites: 109 `Request::NewSession {` occurrences in 40 files: about 84 literals, 23 `if let` mutation blocks, 2 `let ... else` pins; no `matches!`, guards or macros | `rg -c "Request::NewSession" tests` | probed (consultant, twice) |
| The only test line that rustfmt reflows after the wrap | `tests/wire/visibility.rs:387` (92 columns, `rustfmt.toml` max_width 100) | probed (awk over all sites) |
| `admit` answers `nested confinement requests are not allowed` before `expected new_session`; a bare `List` is routed by `serve.rs:136`, only `Confine` and `NewSession` reach `create_session` | `session_request.rs:~32-45`, `serve.rs:136-141` | read |
| `NewSessionRequest` is used outside the client | `commands/launch.rs`, `tests/client_requests.rs` | probed (`rg NewSessionRequest`) |

## 5. Out of scope

Shrinking test literals; renaming fields; a field for `--no-authorize-peers` (the shortcut stays, its comment is corrected); boxing; the `Confine` wrapper; the CLI; docs other than the one line check (`docs/backlog.md:121` names `NewSessionRequest` in a history entry and stays).

## 6. Acceptance

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; whole-tree cs (the list-file method: `(git ls-files '*.rs'; git ls-files -o --exclude-standard '*.rs') | cs check --file-list -`, count of `warn:` lines) not above 821, lower is better, and the touched files' scores not below their current ones; `rg "NewSessionRequest|NewSessionValidation" src tests` finds nothing; `rg "expected new_session" src` finds exactly one production site (`admit`); the git diff of tests shows only wrapping: `git diff --word-diff=porcelain -U0 -- tests` contains no removed token except the reflowed line of `tests/wire/visibility.rs`, and the only added tokens are `(NewSession`, `)` and the `NewSession` import names (the tester runs this and lists anything else). Tester pass with the mutants above. Design read by the consultant.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (read-only); developer a2amx-senior-developer (agy, Gemini 4 Hydrogen Medium, no advisor); tester a2amx-tester (omp, opencode-go/deepseek-v4.1-flash, advisor attached). BLOCKED/amend cycles: 0. Design read: consultant, verdict accept.

| Found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Design question (m_10142) | consultant | The brief said 17 fields; there are 16 | Spec uses 16 |
| Draft review (m_10145) | consultant | The "tests only wrapped" acceptance could not pass: rustfmt reflows `tests/wire/visibility.rs:387`; the import of `NewSession` was named only for one file; the check regex was not named; the counts were 87 literals and 39 files (it is about 84 and 40); the `validate_*` signature line was ambiguous; the unwrap must stay in `admit` | Applied before locking (word-diff check, import rule, counts, signatures, explicit `admit` rule) |
| Draft | architect | Miss: the draft's acceptance wording and counts came from recall, not from a probe of line lengths and file counts | Fixed in the locked text |
| Implementation | developer | 3 literals in `tests/daemon/session_creation.rs` sit inside a macro and had to be wrapped by hand | Read by the tester and the consultant; wrapping only |
| Tester pass (m_10155) | tester | The new comment in `daemon/launch.rs` said a field is "a one-place edit"; false (the CLI builder and the test literals still list every field) | `engineering`: comment reworded twice (tester wording, then the consultant's) |
| Tester pass | tester | The acceptance sentence "only added tokens are `(NewSession`, `)` and import names" is literally exceeded by rustfmt reflow of four import lines | Accepted: formatting only, no value changed |
| Design read | consultant | `Admitted.request` is a leftover name for a `NewSession` | `engineering`: renamed `session` |
| Design read | consultant | `validate_new_session_request` is a single-caller three-call forwarder; inlining it into `admit` would be clearer | Not done here (the locked spec says it stays); follow-up with the optional shrink spec |
| Design read | consultant | The test literals can shrink; `tests/common::new_session_request` could return `NewSession`; top files: `daemon/session_creation.rs`, `broker/sessions_and_naming.rs`, `broker/main.rs`, `explain.rs` | Follow-up spec (not started); `..NewSession::default()` is unsafe for `argv`, `cols`, `rows` and `deliver` |

Tags: all `engineering`; none `cs-driven`. Mutants: 10 of 10 killed (tester), the developer's 5 killed. Whole-tree cs unchanged at 821; no touched file's score changed.
