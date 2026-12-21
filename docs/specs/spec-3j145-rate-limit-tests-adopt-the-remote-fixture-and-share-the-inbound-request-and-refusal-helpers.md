# Spec 3j145: the human rate-limit tests adopt `RemoteFixture` and share the inbound request, refusal and message-count helpers

## 0. Status

LOCKED. Context `a2amx-rate-limit-fixture-3j145-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `6a8f91b`. Scan baseline: `target/scratch/cand-3j144` (309 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/common/remote_fixture.rs`, `tests/human_inbound/main.rs` (helpers and imports), `tests/human_inbound/rate_limits.rs`. Does not touch: `src/`, `docs/` (the architect adds the review record), the other `tests/human_inbound` files and `tests/presence` (they keep compiling because the fixture changes are additions; `pair` keeps its signature and behavior).

Public test seams, unchanged: the confined daemon over `Client` (`HumanInbound`, `SendMessage` to `human:owner`, `ListMessages`, `CancelMessage`, lease codes). Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j144/findings.tsv`, `tests/human_inbound/rate_limits.rs`: `:1` Overall Function Size, `:46` Large Method (91 lines), `:193` Large Method (80), `:275` and `:399` Code Duplication. The eight tests repeat the same setup (confined daemon, admin client, temp directory, one session or two, gateway, `issue_and_redeem`), the same 11-line `HumanInbound` request and `failed_code` plus `failed_message` pair, and the same `ListMessages` unwrap. Spec 3j144 lifted that setup for the outbound side into `RemoteFixture`; the inbound side needs the same two small additions, and the rest is three named helpers local to the `human_inbound` binary.

**`tests/common/remote_fixture.rs` (one addition; `start`, `sender`, `pair`, `shutdown` and the free helpers unchanged):**
- `pub async fn target(&mut self, name: &str, mode: RemoteMode) -> String`: `create_confined_with_team(&mut self.admin, <new temp dir>.path(), name, Some(mode), Some(team_scope(&self.scope)))`, keeps the directory in `sender_dirs`, returns the session id. It is the inbound target's creation path: a `sleep 30` session with `Deliver::Hold` (`common/mod.rs:109`), no token file and no client. `sender` creates the same kind of held session but with a shell that writes the token, waits for it and opens a client the inbound target does not need; the two stay separate for that reason, not for any difference in delivery (both hold).
- No `gateway`/`redeem` methods (they would be one-line wrappers over public fields): the window test, which sends three refused requests through the gateway BEFORE the lease exists, calls the free functions on the fixture's fields: `let mut gateway = gateway(fx.dir.path(), fx.daemon.addrs()[0]).await;` and later `issue_and_redeem(&mut fx.admin, &mut gateway, &fx.scope).await;`.

**`tests/human_inbound/main.rs` (three helpers, reached by the sibling files through `use super::*`):**
- `async fn human_inbound(gateway: &mut Client, to: &str, body: &str) -> Response` (`Request::HumanInbound { to: to.into(), body: body.into() }`; 13 uses in `rate_limits.rs` and 19 more in `inbound_admission.rs`, `gateway_capability.rs` and `remote_mode.rs`, which later specs adopt: it lives in `main.rs` for them).
- `fn assert_refused(response: Response, code: &str, message: &str)`: `assert_eq!(failed_code(response.clone()), code); assert_eq!(failed_message(response), message);` (the pair appears 9 times in `rate_limits.rs`: the queue test has two).
- `async fn message_count(admin: &mut Client) -> usize`: `ListMessages { session: None, state: None }` unwrapped to `messages.len()` (3 uses in `rate_limits.rs`).
Where a test asserts only the code, it stays `failed_code(human_inbound(..).await)`: the three pre-lease refusals of the window test (unknown recipient, no lease, too large) assert no message today and gain none. The accept loops use `accepted_id(..)` (already imported) in place of the nine-line `matches!(.., Accepted { .. })` blocks, and `inbound_queue_full_does_not_consume_the_rate_window` takes `first_id` from `accepted_id(human_inbound(..).await)`; only the panic text of those assertions changes.

**`tests/human_inbound/rate_limits.rs`.** All eight tests adopt `RemoteFixture::start(limits, scope)`:
- The four inbound tests (the size test included) use `fx.target(name, RemoteMode::Both)`, `fx.pair()` (the window test: the free functions above), `human_inbound(..)` and `assert_refused(..)` / `message_count(..)`; `limits`, scope names, target names, every body text and expected message stay.
- The four outbound tests use `fx.sender(name, RemoteMode::Send)` (two calls with the same scope for the cross-agent test), `let _gateway = fx.pair().await;` (kept bound, as the old tests kept the gateway client open) and `send_to_owner(&mut sender, "Request", body)`; the two sleeps (55 s and 6 s) stay.

Tag: `engineering` (one setup instead of eight; the repeated request and refusal become named helpers with 13, 9 and 3 callers). If CodeScene still reports `:275` and `:399` (two tests that differ by one limit and their literals but pin distinct behaviors: the sender window alone, and its precedence over the total window), they are recorded as accepted debt, not merged into a parameterized helper.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows: `:1` Overall Function Size, `:46` 91, `:193` 80, `:275` and `:399` Code Duplication | `findings.tsv` | probed |
| `rate_limits.rs` has eight tests (four inbound including the size test, four outbound) | `#[tokio::test]` at `:3 :45 :138 :192 :274 :327 :398 :452` | probed by the consultant |
| Both creators set `Deliver::Hold`; they differ in argv and in the token wait | `common/mod.rs:109`, `:123-170` | read |
| `Request::HumanInbound` occurs 13 times in `rate_limits.rs`, 12 in `inbound_admission.rs`, 4 in `gateway_capability.rs`, 3 in `remote_mode.rs` | `rg -c` | probed |
| The lease snapshots members at redeem, so every session must exist before `redeem` | `src/daemon/remote.rs:194-204` | read (3j144) |
| `create_confined_with_token` returns only a 64-byte token with no newline, so `token == token.trim()` | `common/mod.rs:165-168` | read |
| The `failed_code` plus `failed_message` pair occurs 9 times in `rate_limits.rs` (`:37 :122 :176 :232 :269 :322 :390 :447 :500`); the window test's three pre-lease refusals assert the code only | `rg` | probed |
| `inbound_window_refuses_the_third_accepted_message` sends three refused requests before `issue_and_redeem` | `rate_limits.rs:46-100` | read |

## 3. Out of scope

The other six `tests/human_inbound` files and their rows; `tests/presence`; changing any limit, scope or text; a `RemoteFixture` method for the bot or both-mode sessions in other files.

## 4. Acceptance

- `cargo test --test human_inbound -- --list | tail -1`: 53 before and after (52 attribute tests plus the `fake_discord` test); `cargo test --test presence -- --list | tail -1`: 32.
- `cargo test --test human_inbound` and `cargo test --test presence`: all pass, twice in a row.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppressions; no new unused-import warning.
- Whole-tree scan: the two Large Method rows and the two Code Duplication rows in `rate_limits.rs` gone, the `:1` row gone or recorded; no row added anywhere.
- Mutation pass (tester, scratch snapshot; classify every survivor, do not expect all killed): limits `human_inbound_per_minute`, `max_pending_per_recipient`, `rate_per_minute`, `human_outbound_per_minute` changed by one in each test that sets them (each is expected to change an asserted outcome; slack limits such as `human_outbound_per_minute: 30`, `max_pending 3` and `rate_per_minute 3` may be equivalent: say which); the 8000 and 8001 byte sizes (8001 to 8002 equivalent); the asserted refusal texts (killed); unasserted names and bodies (unobservable); `redeem` moved before the three pre-lease sends in the window test (killed by the NOT_PERMITTED assertion); `message_count` returning `len() + 1` (killed); a weakened `assert_refused` (code only, message only) needs a paired product mutant: change one refusal text or code in `src/daemon` (killed by the test asserting it). Product side, named sites: the inbound rate window checked before recipient validation and eligibility in `remote_inbound` (`src/daemon/admission.rs:279-297`; killed by the window test's pre-lease refusals); the queue-full path pushing a rate timestamp (killed by `inbound_queue_full_does_not_consume_the_rate_window`); an outbound refusal pushing a timestamp (`:226-227`; killed by `outbound_rate_refusal_does_not_push_a_timestamp`, 55 s/6 s); the total window checked before the sender window (killed by `outbound_refusal_prefers_sender_when_both_windows_are_full`).
- Developer evidence: formatted non-blank line counts of each test before and after, and the `--list` counts.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium, no advisor); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Claims false: the file has eight tests, not nine; `create_confined_with_team` also sets `Deliver::Hold`, so the draft's "held versus delivering" rationale for a separate `target` was wrong (they differ in argv and the token wait only) | Counts and rationale corrected; the architect had recalled both without probing |
| Draft review | consultant | `fx.gateway()` / `fx.redeem()` would be one-line pass-throughs over public fields | Dropped; the window test calls the free functions on the fixture fields |
| Draft review | consultant | The window test's pre-lease refusals assert the code only, so `assert_refused` did not fit them; assert-pair count was 9 not 8; the mutation list predicted kills for equivalent and unobservable mutants and for a weakened helper | Spec states the code-only rule, the count, and a mutation list that asks for classification with named product sites |
| Tester pass | tester (gpt-5.6-luna) | Two initial probes had no real delta or targeted the wrong branch (corrected and rerun, not credited); one invalid size regex | Disclosed by the tester; corrected |

Times: not measured for this spec.

Mutants (tester, 49, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, checksum unchanged): kills include each limit that matters, each asserted refusal code and text (nine call sites, code and text separately), both sleeps, the target mode and scope, the redeem order, `message_count`, and four product mutants (rate check before eligibility, queue-full consuming the window, outbound refusal pushing a timestamp, total window before sender window). Equivalent: slack limits (`max_pending 3` in the window and expiry tests, `human_outbound_per_minute` 30, `rate_per_minute 3` in two tests, the precedence `max_pending`), 8001 to 8002. Unobservable: target names, dropping `_gateway` early, a weakened `assert_refused` paired with a product text or code change (each call site is killed on its own). Gap: the cross-agent test passes when the second sender uses the first sender's client; entered in `docs/verification-debt.md`.

CodeScene: 309 to 306; the two Large Method rows and the `:1` Overall Function Size row on `rate_limits.rs` cleared, none added. The two Code Duplication rows remain (now `:125` and `:170`: the single-agent and the precedence outbound test, which differ by one limit and their literals and pin distinct behaviors) and are recorded as false-positive candidate row 26, as the spec said, rather than merged into a parameterized helper. `engineering`: eight tests share one setup (the longest is 50 non-blank lines, from 91; the others 15 to 32), the repeated request, refusal and listing became named helpers with 13, 9 and 3 callers, and `target` adds one fixture method. Design read: the three `main.rs` helpers are for the later `human_inbound` adoptions (19 more `HumanInbound` sites).

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
