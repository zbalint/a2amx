# Spec 3j100: the gateway test files share one confined stack fixture

## 0. Status

LOCKED. Context `a2amx-shared-gateway-stack-3j100-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a44f32b`.

Scope (may edit): `tests/common/gateway_stack.rs` (new), `tests/common/mod.rs` (one `pub mod gateway_stack;` line), `tests/gateway.rs`, `tests/gateway_bots.rs`, `tests/gateway_away_tags.rs`. Does not touch: any `src/` file, `tests/gateway_bot_reply.rs` (spec 3j101 gives it the shared stack and splits its Large Method), `docs/` (the architect adds the review record).

## 1. Why

Specs 3j97, 3j98 and 3j99 each gave a gateway test file its own file-local `Stack { fixture, admin, daemon, dir }` with the same fields, the same `start` (the confined-daemon gate, the admin connection, the agent directory), the same `pair` (a gateway client, then `issue_and_redeem`, after the team's agents exist) and the same `shutdown`. Probed: `struct Stack` at `tests/gateway.rs:74`, `tests/gateway_bots.rs:55`, `tests/gateway_away_tags.rs:18`; `fn pair` has the same body in all three (`gateway_client(dir, addr)` then `issue_and_redeem`), `fn shutdown` the same body; `start` differs only in the limits argument. That is the same code written three times by us, and `tests/gateway_bot_reply.rs` (spec 3j101) would be the fourth. Coding Standards rule 16 (no copy-paste of logic that exists elsewhere) and the project engineering standard ("a refactor must leave the code easier to understand") say it belongs in one place; `tests/common/` is where the other shared test fixtures live (`create_confined_with_team`, `issue_and_redeem`, `start_confined_daemon_with_limits`, the fake Codex and Discord servers).

Alternatives rejected: keeping the copies (the 3j97 to 3j99 decision, taken so each spec stayed one file; with a fourth user the trade flips); a trait or builder over per-file differences: too much machinery, and the remaining differences (`Conversation`, the outbound helpers) stay file-local; folding `Conversation` and the outbound helpers (they differ per file).

## 2. Target shape (the consultant attacks this)

New `tests/common/gateway_stack.rs` (`pub mod gateway_stack;` in `tests/common/mod.rs`, the file header allows `dead_code` like the other common modules, because each test binary uses a subset):

- `pub struct Stack { pub fixture: TempDir, pub admin: Client, pub daemon: Daemon, pub dir: TempDir }` (field order drops the daemon before the state directory).
- `pub async fn start() -> Option<Stack>` (`start_with(Limits::default())`), `pub async fn start_with(limits: Limits) -> Option<Stack>` (as `tests/gateway.rs:86`), `pub async fn client(&self) -> Client` (`gateway_client(self.dir.path(), self.daemon.addrs()[0])`), `pub async fn pair(&mut self, team: &str) -> Client` (`client()` then `issue_and_redeem`; runs after the team's agents), `pub async fn agent(&mut self, name: &str, mode: RemoteMode, team: &str) -> (String, Client)` (as `tests/gateway_away_tags.rs:38`: `create_confined_with_token(.., Some(mode), Some(team_scope(team)), Harness::Generic, None)` then the sender client), `pub fn gateway(&self) -> Gateway` (`Gateway::new(dir/"gateway-seen.json", "UOWNER", "CCTRL")`, the same body in the bots and away-tags files), `pub async fn shutdown(self)`. `agent` creates the token file at a fixed path under `fixture`, so a second `agent` call on one stack can read the first agent's token: the doc comment says one `agent` call per stack (no caller makes a second).

Per file:
- `tests/gateway.rs`: `struct Stack` and its `impl` removed, `use common::gateway_stack::Stack;`; `start`, `start_with`, `pair`, `shutdown` calls unchanged. `outbound_agent(stack, name, team) -> Outbound` becomes `let (session, sender) = stack.agent(name, RemoteMode::Send, team).await; Outbound { session, sender }` (its `Some(Deliver::Hold)` is the Generic default, `src/harness.rs:72`, so the shared `agent` passes `None`; the `Deliver` import goes if nothing else uses it). The `create_confined_with_team` sites (no token; two agents in one stack at the lines near 423 and 431) stay on `stack.admin` and `stack.fixture`. `gateway.rs` has no `gateway()`: its `Conversation::new` takes an owner parameter and stays.
- `tests/gateway_bots.rs`: `struct Stack` and its `impl` removed (including its `gateway()`, now shared); `Stack::start(limits)` becomes `Stack::start_with(limits)` (and `Stack::start(Limits::default())` becomes `Stack::start()`); `stack.agent(name, team).await;` becomes `stack.agent(name, RemoteMode::Both, team).await;` with the result unused. Declared change: the shared `agent` makes a token (the session runs `sh -c 'printf %s "$A2AMX_TOKEN" > token; exec sleep 90'` instead of `sleep 30`), writes a token file under the fixture directory, waits for it with `eventually`, and connects a sender client that is dropped; no test depends on the old argv, a connection count or a notice (read: `Limits` has no connection cap, a client connect posts no notice). `gateway_state()` stays for the standalone tests.
- `tests/gateway_away_tags.rs`: `struct Stack` and its `impl` removed; `stack.gateway()` is the shared method, calls unchanged. Its `start()` called `start_confined_daemon()`, which is `start_confined_daemon_with_limits(Limits::default())` (`tests/common/mod.rs:79-81`).

Each file prunes the imports its removal leaves unused (`Daemon`, `TempDir`, the `start_confined_daemon*`, `create_confined_*`, `issue_and_redeem`, `team_scope`, `Harness`, `Deliver`, `Limits` as applicable); clippy `-D warnings` is the judge. Counts: `tests/gateway.rs` 17 `#[tokio::test]` + 2 `#[test]` + 1 common fake_discord test = 20; bots 6+1+1 = 8; away tags 6+0+1 = 7.

Behaviour preserved: every test, assertion and literal. Declared changes: the bots file's `agent` now runs the token-writing session described above; `outbound_agent` in `gateway.rs` goes through the shared `agent`; the three files no longer own a `Stack` or a `gateway()`.

## 3. Out of scope

`tests/gateway_bot_reply.rs`, `Conversation`, `AwayFixture`, `paired_conversation`, `send_to_human`, `expect_sent` (file-specific), `gateway_state()` in the bots file, `tests/common/mod.rs` functions other than the one `pub mod` line, any other test file that has a similar but different setup.

## 4. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (the new common module compiles into every test binary: no `unused` or `dead_code` warning).
- `cargo test --test gateway -- --list` 20 tests, `--test gateway_bots` 8, `--test gateway_away_tags` 7 (the same counts as before the change), each run passes.
- Full `cargo test --no-fail-fast` once (a timing flake in `attach_cli` or `codescene_count` is rerun standalone and recorded).
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j99 CAND` (remove the candidate output directory first; stage `tests/common/gateway_stack.rs` and the edited files): no added finding; findings on the three files unchanged or cleared; any added finding dispositioned on merit.
- `rg -n "^struct Stack" tests` finds only `tests/common/gateway_stack.rs`.
- Tester pass (no mutation of `src/` needed, the change is test-only): a read of the diff against the base, the three suites twice, a check that no test binary other than the three prints a new warning, and one mutant on the shared fixture (for example `pair` calling `issue_and_redeem` for the wrong team name) that must fail in all three files.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| three file-local `Stack` structs with the same fields | `tests/gateway.rs:74`, `tests/gateway_bots.rs:55`, `tests/gateway_away_tags.rs:18` | probed `rg -n` |
| `pair` and `shutdown` have the same bodies in all three | the three files | read |
| `tests/common/mod.rs` allows `dead_code` and declares `pub mod fake_codex; pub mod fake_discord; pub mod pty;` | `tests/common/mod.rs:4-8` | read |
| `tests/gateway.rs` uses `start`, `start_with`, `pair`, `shutdown` and the fields `fixture`, `admin`, `daemon`, `dir` (32 `stack.` field uses) | `tests/gateway.rs` | probed `rg -n` |
| the bots file's `agent` creates no token (`create_confined_with_team`); the shared one does | `tests/gateway_bots.rs:75-84`, `tests/common/mod.rs` | read |
| `outbound_agent` equals `agent(name, Send, team)` (Generic, `Deliver::Hold` is the default) | `tests/gateway.rs:135-149`, `src/harness.rs:72` | read |
| bots and away-tags `gateway()` have the same body | `tests/gateway_bots.rs:96-103`, `tests/gateway_away_tags.rs:60-67` | read |
| test counts 20, 8, 7 | the three files | probed (consultant) |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 0.

Result: one shared `Stack` in `tests/common/gateway_stack.rs` (80 lines) replaces three file-local copies: `tests/gateway.rs` 847 to 798 lines, `tests/gateway_bots.rs` 415 to 360, `tests/gateway_away_tags.rs` 322 to 259 (net 4 files, +20 / -186 lines in the tracked diff plus the new file). CodeScene 465 to 465 (no finding added or cleared; the change removes repeated fixture code and gives `tests/gateway_bot_reply.rs` a fixture to adopt in the next spec). Test counts unchanged: 20, 8, 7.

Time: developer about 25 min (including a full `cargo test --no-fail-fast`, 18 min, 2217 passed); tester about 20 min.

Mutants: developer 1 (`pair` with the wrong team: killed in all three files). Tester 6 on the shared fixture: M1 wrong team, M2 wrong owner, M4 mode forced to `Both` (killed by the away-tags send-only test only), M5 no team scope: killed; M3 state file name `gateway-seen.json` to another name and M6 empty `shutdown`: survived. Architect mutant: `start_with` ignoring its limits (`Limits::default()`), killed by `gateway_maps_the_rate_limit_refusal` and `gateway_maps_the_pending_queue_refusal`; restored by checksum.

Survivors: M3 is unobservable: every test reaches the state file through the same `Stack::gateway()` path, and none asserts the file name (the same literal was unpinned in each of the three copies before); M6 is unobservable: `Daemon::drop` still stops the daemon, so only the awaited cleanup is lost. Both in the ledger.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MED: `outbound_agent` in `gateway.rs` repeats the shared `agent` (the spec left a third copy) | spec folds it into `stack.agent(name, RemoteMode::Send, team)` (architect miss) |
| Draft review | consultant | MED: the spec said the bots and away-tags `gateway()` differ; they are identical | made a shared `Stack::gateway()` (architect miss) |
| Draft review | consultant | LOW: the bots `agent` creates no token; the declared change was misworded (new argv, token file, `eventually` wait); one-agent-per-stack caveat; start-limits claim; imports to prune | folded into the spec and a doc comment on `agent` |
| Draft review | architect | the acceptance grep `^struct Stack` cannot match the shared `pub struct Stack` | noted by the developer; the intended check is `rg -n "struct Stack" tests` finding only the new file (architect miss, no effect) |
| Implementation | developer | none against the spec | none |
| Tester pass | tester | none | none |

Change tags: the shared `Stack`, `agent`, `gateway()` and the `outbound_agent` fold are `engineering` (one copy of fixture code that four test files need). No cs-driven change.
