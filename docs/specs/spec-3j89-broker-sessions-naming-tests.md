# Spec 3j89: broker session and naming tests, a NewSession builder, split long tests and shared probe fixtures

## 0. Status

LOCKED. Context `a2amx-broker-sessions-naming-tests-3j89-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `03363b8`.

Scope (may edit): `tests/broker/sessions_and_naming.rs`, `tests/common/mod.rs` (one new function, section 2.1), `tests/broker/main.rs` (`hold_session`, section 2.2). Does not touch: any `src/` file, other `tests/broker/*.rs` modules, other test crates (adopting `common::new_session` elsewhere is a follow-up), `docs/` other than this spec's review record and `docs/verification-debt.md` if the tester finds survivors.

Public seams: a real daemon (`common::start_daemon`, `start_daemon_in`, `start_confined_daemon`, `spawn_daemon_process_with_env`) and the client API. No production change.

## 1. Why

CodeScene reports 9 findings on `tests/broker/sessions_and_naming.rs` (738 lines, 10 tests): Large Method on `session_tokens_roles_permissions_and_child_identity` (170 lines), `naming_addresses_and_role_expires_after_exit` (175 lines, Complex Method cc 18) and `message_status_visibility_and_hold_reason` (80 lines); Excess Number of Function Arguments (5) on `spawn_env_probe`; Code Duplication on three `session_identity_env_*` tests; Low Cohesion on the file.

Causes: (a) every `Request::NewSession(NewSession { .. })` is written out with 16 fields, 19 lines under rustfmt, 10 times in the file, although only two or three fields differ; (b) the two long tests each hold three or four independent behaviors; (c) each `session(..)` call is 8 lines for the one shape this file always uses (generic harness, hold delivery); (d) the five env-probe tests repeat a 5-line wait for the probe output.

The owner's earlier design read (spec 3ig review) named the shared builder: `NewSession` derives `Default`, but `..NewSession::default()` is unsafe for `argv`, `cols`, `rows` and `deliver` (zero size, no delivery), so the builder returns a complete request and tests override fields with struct update.

Low Cohesion: left; a real topic split (identity-env tests into their own module) needs a `mod` line in `main.rs` and is optional; precedent `docs/cs-false-positive-candidates.md` row 6; the review record states the evidence.

Alternatives rejected:
- Splitting the file by topic into several modules to clear Low Cohesion: the module split would exist to satisfy the finding (see `docs/cs-false-positive-candidates.md` row 6, the same shape in `reset_diagnostics.rs`). The finding stays; the review record states why.
- A struct for env probes (`EnvProbe { name, role, env }`): the one function that builds the request, plus struct update at the call site, shows what varies without a new type.
- Changing every other test crate's `NewSession` literals to the builder: follow-up.

## 2. Target shape

### 2.1 `tests/common/mod.rs`

`pub fn new_session(name: Option<&str>, argv: &[&str]) -> NewSession`: the struct literal now inside `new_session_request_with_remote` (cols 40, rows 10, no cwd, env, reset, control_from, watch, activity, heartbeat; `name` mapped to `String`; Generic harness; `Some(Deliver::Hold)`; no team, role, remote). `new_session_request_with_remote` becomes `Request::NewSession(NewSession { remote, ..new_session(name, argv) })`, so every other caller is unchanged.

### 2.2 Fixtures in `tests/broker/sessions_and_naming.rs`

- In `tests/broker/main.rs`, next to `session`: `async fn hold_session(admin: &mut Client, dir: &Path, name: Option<&str>) -> (String, String, Client)`: `session(admin, dir, name, Harness::Generic, Deliver::Hold).await`. It names the one shape 44 of about 48 `session` calls in `tests/broker` use and takes 3 arguments instead of 5. This spec adopts it only in this file (8 callers: L11, L19, L183, L191, L400, L408, L416, L523); the other broker modules adopt it in a follow-up.
- `fn admin_token(dir: &Path) -> String`: reads `run/admin.token` and trims; 2 callers (the token-distinct and the status-leak tests); removes the 4-line prologue the two tests would otherwise share (Sonar CPD).
- `fn is_idle_generic(agent: &AgentSummary, address: &str) -> bool`: `agent.address == address && agent.state == "running" && !agent.attached && agent.harness == Harness::Generic && agent.cwd.is_none()`; used by both `any` checks of the listed test (CodeScene counts every `&&` in a closure toward the test: the base cc 18 reproduces from them, and cc 9 already fires).
- `async fn agents(client: &mut Client) -> Vec<AgentSummary>`: `Request::ListAgents` with the `Agents { agents, .. }` match and the `unexpected response: {response:?}` panic. Callers: L201, L320, L384 (the last is a let-else with a different panic text; the helper replaces it, text may differ). L289 (`named.request(Request::ListAgents).await`, an expected failure) stays raw.
- `fn env_probe(out_path: &Path) -> NewSession`: the probe's argv script (`printf '%s\n%s\n' "${A2AMX_SESSION-unset}" "${A2AMX_ROLE-unset}" > "$OUT"; sleep 30`), `env` with `OUT`, and the rest from `common::new_session`. Replaces `spawn_env_probe` (5 arguments, 4 callers: the named, unnamed, override and ambient-role tests). The script sits in a `const PROBE_SCRIPT` (a literal past 100 columns makes rustfmt skip the whole expression). Callers set `name` and `role` with struct update and send `Request::NewSession` themselves; the override test, which needs extra env, does `let mut probe = env_probe(out.path()); probe.env.extend([..])` (struct update would replace `env`, dropping `OUT`). Every call reads the id through `created_id(response) -> String` (the `Created { session }` match with the `unexpected response` panic), also used by `ready_recipient`, so a refused request panics there and not as a timeout in `probe_output`.
- `async fn probe_output(path: &Path) -> String`: `common::eventually` reading the file until it holds two newlines. 5 callers (the four env-probe tests and the confined one).

### 2.3 Tests

1. `session_tokens_roles_permissions_and_child_identity` (L4-177) becomes four tests, all assertions, literals and expected strings kept verbatim; each starts the same daemon:
   - `session_tokens_are_distinct_and_a_supplied_token_is_replaced`: the two sessions (`agent-plan` s1, `agent-review` s2), the seven checks of L27-33 (five token checks, the two ids), the override child (supplied token replaced; the child token differs from the three others).
   - `session_token_is_refused_for_admin_and_session_requests`: needs one session (`sender_id`, `sender_token`, the sender client) and `daemon.addrs()`; the unknown-token connect failure and the 11-request loop (L85-133), whose `NewSession` entry becomes `common::new_session(None, &["sh"])`.
   - `admin_token_is_refused_for_send_message_and_report_quota`: the two admin refusals; no session needed (`src/daemon/trust.rs` refuses on role before any recipient lookup).
   - `message_status_does_not_echo_any_token`: needs `admin_token`, both sessions (`agent-plan` sender, `agent-review` recipient so `deliver_hold` is the hold reason), `m_1` is the first id; send, status, the three `!contains` checks.
2. `naming_addresses_and_role_expires_after_exit` (L180-356) becomes four tests, same rule:
   - `named_and_unnamed_sessions_are_listed_with_their_addresses`: `agent-plan` then an unnamed session (s1, s2 as in the base), the two id checks and the two `is_idle_generic` checks.
   - `invalid_and_duplicate_names_are_refused`: needs a live `agent-plan`; the three bad names and the duplicate (`already in use`).
   - `killed_session_disappears_and_its_token_stops_working`: needs `agent-plan` (id, token, the client); kill, `wait_agents`, the connect failure with `daemon.addrs()[0]` and the failing request on the old client.
   - `exited_session_stays_listed_and_its_name_stays_taken`: needs `agent-plan` then an unnamed session (so the unnamed one is s2, the base order), the `natural` session, the role view of the exited row and `s2@host-a`, the duplicate after exit.
3. `message_status_visibility_and_hold_reason` over `hold_session`; under 70 lines.
4. The four env-probe tests over `env_probe`, `created_id`, `probe_output`. `session_identity_env_confined_session` keeps its own argv (it writes `probe.out` relative to its cwd inside the sandbox, no `OUT`, and that is the pin): `Request::Confine { confine: Default, request: Box::new(Request::NewSession(NewSession { cwd, name, role, ..common::new_session(None, &["sh", "-c", CONFINED_SCRIPT]) })) }`, with `probe_output` and `matches!(response, Created { .. })` kept. `ready_recipient` over `common::new_session` with struct update (`name`, `env`, `deliver`), its script in a `const`.
5. `list_agents_reports_harness_and_spawn_directory` and `observed_evidence_...`: only the literal-to-builder substitution and `hold_session`.

Consultant hand counts (rustfmt form): token-distinct about 53, refused-request about 48, admin refusals 30, status-leak 22, listed 12 to 25, invalid names 20, killed 31, exited 37, message status 49 with `hold_session`, `ready_recipient` 20, each env test 11 to 13. Long string literals sit in their own `const` so the counts hold.

## 3. Out of scope

`src/`; other crates' `NewSession` literals; module split of the file (Low Cohesion stays, section 1); changing sleeps or timeouts; the `wait_agents`/`wait_status` fixtures in `main.rs`.

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test broker -- --list`: the base list with the two split tests replaced by their eight (net +6); all pass. `cs check` Complex Method: the listed test must stay under cc 9. Every other test crate still builds (`cargo clippy --all-targets`).
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j88 CAND`: the findings cleared except Low Cohesion (expected to stay), none added; `cs check` on both edited files.
- Full `cargo test` once; mutation check (developer 4, tester 12+): token distinctness and length (daemon token minting), the `A2AMX_TOKEN` override, `not permitted for a session token` per request kind, the two admin refusals, token leak in status, name validation (`s12`, uppercase, 64 chars), duplicate name check (live and exited), kill removing the agent and its token, exited row kept, the identity env (`A2AMX_SESSION`, `A2AMX_ROLE`, request env cannot override, ambient role ignored), hold reason and explanation text, `submission_observed` evidence after restart.

## 5. Claims (to verify before locking)

| claim | where | how |
| --- | --- | --- |
| 738 lines, 10 tests, 9 findings | `tests/broker/sessions_and_naming.rs`, `target/scratch/base-3j88/findings.tsv` | read |
| `NewSession` literal appears 10 times | `rg -c 'NewSession \{'` | probed (10) |
| `hold_session` callers 8; the refused loop has 11 requests; L27-33 are 5 token checks and 2 id checks | the file | read (consultant) |
| CodeScene counts every `&&` in a closure toward the test (base cc 18 reproduces exactly; cc 9 fires) | `base-3j88/findings.tsv` | read (consultant, inferred) |
| `NewSession` derives `Default` | `src/wire.rs` L151-152 | read |
| `new_session_request_with_remote` holds the same 16-field literal | `tests/common/mod.rs` L28-51 | read |
| `common` has `dead_code` allowed, so an unused pub fn is no warning | `tests/common/mod.rs` L4 | read |
| none of the 10 test names is referenced outside the file | `rg` over tests, src, docs (non-spec) | probed (only `apply_session_identity_env` in src, unrelated) |
| `spawn_env_probe` has 4 callers (L615, L637, L652, L686); the confined test (L697) builds its own `Confine` request with a relative `probe.out` | file | read (consultant) |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/broker/sessions_and_naming.rs` (738 lines, 9 findings) became 591 lines with 16 tests (10 before: two long tests became 4 each) and 7 fixtures (`admin_token`, `is_idle_generic`, `agents`, `env_probe`, `created_id`, `probe_output`, plus the script consts); `tests/common/mod.rs` gained `new_session` (the old literal, `new_session_request_with_remote` wraps it); `tests/broker/main.rs` gained `hold_session`. Broker list 72 to 78. CodeScene 527 to 519 (architect's staged compare): Code Duplication 3, Complex Method 1, Excess Number of Function Arguments 1 and Large Method 3 cleared, none added. Full suite 2186 passed, 0 failed, 3 ignored (developer); the tester's own full run hit its 600 s limit after all tests up to the codex group passed, so the pre-push gate's run is the second full run.

Time: developer about 27 min; tester about 35 min (16 production and 8 fixture mutants plus base reruns).

Mutants: tester 24 credited kills across production and fixtures; developer 4 killed; architect 1 (`!agent.attached` inverted in `is_idle_generic`: killed by `named_and_unnamed_sessions_are_listed_with_their_addresses`). Survivors (`common::new_session` delivery, harness, cols and rows; the `probe_output` threshold) also survive against the base literals; a token-echo mutant cannot be written (no token field in `MessageInfo`). One ledger row in `docs/verification-debt.md`, no security or delivery path.

CodeScene finding left, Low Cohesion on `sessions_and_naming.rs` (file score 6.36 to 8.81): sixteen independent behaviour tests for session identity, naming and message status share no state, the known shape of `docs/cs-false-positive-candidates.md` row 6. A module split (identity-env tests into their own file) would be a real topic split but needs a `mod` line in `main.rs` and is optional; it is not done because it would exist to clear the finding. Owner review welcome.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the listed test would still be Complex Method (cc 9: every `&&` in a closure counts) | `is_idle_generic` shared predicate (architect miss) |
| Draft review | consultant | `spawn_env_probe` has 4 callers, not 5; the confined test builds its own `Confine` request with a relative `probe.out` | confined test keeps its script, cwd and `Confine` wrapper (architect miss) |
| Draft review | consultant | counts wrong (8 `hold_session` callers, 11 refused requests, seven checks at L27-33); split tests' dependencies unstated | corrected and spelled out per test (architect miss) |
| Draft review | consultant | struct update cannot append to `env`; a long script literal makes rustfmt skip the expression; the two token tests share a Sonar-CPD-sized prologue | `probe.env.extend`, `const` scripts, `admin_token` (architect miss) |
| Draft review | consultant | `hold_session` as a file-local pass-through | placed in `main.rs` beside `session`, adopted here only; others follow up |
| Tester pass | tester | first token mutant timed out (wrong target path); a `Version` and `Attach` refusal mutant was a no-op; scratch `launch.rs` was left unrestored once | discarded and rerun, not counted |
| Architect review | architect | tester's own full suite did not finish in 600 s | developer's full run and the pre-push gate cover it |

Change tags: `common::new_session`, `hold_session`, the split tests, `is_idle_generic`, `agents`, `env_probe`, `created_id`, `probe_output`, `admin_token`: engineering (each removes text repeated 3 to 10 times or isolates one behavior). No cs-driven change.
