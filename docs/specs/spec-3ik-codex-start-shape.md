# Spec 3ik: one readiness wait and one `Link` constructor for the Codex app-server start

## 0. Status

LOCKED after consultant review m_10274 (all findings applied; no second review: no rule changed). Context `a2amx-3ik-codex-start`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog classification batch C (consultant REPORT m_10166). A behaviour-preserving refactor of the start path in `src/codex.rs` and its one caller `src/daemon/launch.rs`.

Scope (may edit): `src/codex.rs` (the start path only, lines ~447-614), `src/daemon/launch.rs` (the one `codex::start` call, ~:360), `tests/codex/app_server_launch.rs` (the new pins), and by Amendment 1 `tests/codex/main.rs` (the fake Codex), `tests/codex/confined_socket.rs` and `docs/verification-debt.md`.
Does not touch: `Rpc`, `observe`, `find_message`, `run` (batch D), `server_config`, `wire_argv`, `Endpoint`, `reset_socket_dir`, any existing assertion, CHANGELOG (no user-visible change besides an error text, section 1), docs.

## 1. Why

`codex::start` (`src/codex.rs:454`) takes seven arguments and passes the same seven (minus one) down to `start_unconfined` (`:469`, six) and `start_confined` (`:541`, seven). Both functions then repeat the same tail: a 30 s loop that polls `child.try_wait()` and a connect until the socket answers, then an identical `Arc::new(Link { endpoint, child: Mutex::new(Some(child)), state: ... "app_server_down" })` (`:515-538` and `:591-613`). The two loops differ only in the connect call (`Rpc::connect(&socket)` against `Rpc::connect_endpoint(&endpoint)`; for `Endpoint::Path` the latter delegates to the former, and both already apply `CALL_TIMEOUT`, `:146` and `:166`) and in the exit message (the confined text adds `; last error: {last:#}`).

Target shape:
- `pub(crate) struct AppServerLaunch<'a> { pub(crate) program: &'a str, pub(crate) layout: &'a Layout, pub(crate) session_id: &'a str, pub(crate) cwd: Option<&'a Path>, pub(crate) env: &'a [(String, String)], pub(crate) config: Vec<String> }`, doc line: what both kinds of app-server start share. The plan stays out of the struct: `start(launch: AppServerLaunch<'_>, plan: Option<&Plan>)` matches on it once and passes the struct by value (the spawns consume `config`, as today): `spawn_unconfined(launch)` and `spawn_confined(launch, plan: &Plan)`, each only preparing the socket location and spawning, returning `(Endpoint, Child)` (the helpers are renamed because they no longer wait).
- `async fn wait_until_ready(child: &mut Child, endpoint: &Endpoint) -> anyhow::Result<()>`: the one loop, using `Rpc::connect_endpoint(endpoint)` for both kinds, the 30 s deadline and the 50 ms sleep unchanged, and the confined messages (`exited at startup ({status}); last error: {last:#}` and `did not become ready: {last:#}`).
- `Link::started(endpoint: Endpoint, child: Child) -> Arc<Link>`: the one constructor (`app_server_down` state, the child in its `Mutex`).
- `start` becomes: match on `launch.plan` to spawn, `wait_until_ready`, `Link::started`.

One intended difference, stated so it is not found as a regression: the unconfined exit-at-startup error gains the `; last error: ...` tail (the last connect error, `not started` when none was tried). The confined tail is load-bearing: `confined_codex_rejects_hostile_socket_links` reaches `unexpected socket link` only through it.

Rejected: a trait or closure for "how to spawn" (two call sites of a plain `match`); leaving the arguments loose and only extracting the loop (the seven-argument shape is the Excess Arguments finding and is the same seam problem as specs 3ig-3ij); touching `run` (its own spec, with the attempt-outcome work).

## 2. Pins and acceptance

Existing killers (read): the confined exit-at-startup path and its `last error` tail are killed by `tests/codex/confined_socket.rs::confined_codex_rejects_hostile_socket_links` (`FAKE_EXIT`, asserts `unexpected socket link`; needs bwrap, required in CI); the unconfined and confined `cwd` by `tests/codex/app_server_launch.rs` (unconfined cwd) and `confined_socket.rs` (`server.cwd`). New pin, written first: in `tests/codex/app_server_launch.rs`, `an_app_server_that_exits_at_startup_refuses_the_codex_session` (name may be refined): a fake Codex whose `app-server` exits at once without creating a socket (`FAKE_EXIT=0`, passed through the request environment like `ARGS_DIR`) makes `create_session` fail with an error containing `exited at startup`; shown PASSING on the old code for that substring, and a second assertion for the new `last error` tail shown FAILING on the old code. The 30 s timeout path has no test (no seam, 30 s): record it in `docs/verification-debt.md`.

Mutants (tester, scratch): `wait_until_ready` ignores `try_wait` (exit not detected); deadline loop never breaks on success; `Link::started` sets no `app_server_down` reason; `start` matches the plan arms swapped; the confined spawn drops `cwd`; the unconfined spawn drops `env_clear` (no killer is known: the tester classifies it, and a gap needs the owner's approval to stay open). Each must fail a named test or be classified.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `rg "fn start\b|fn spawn_unconfined|fn spawn_confined|fn wait_until_ready" src/codex.rs` shows signatures with at most two arguments each; whole-tree cs not above 815; `cs check src/codex.rs` lists no Excess Number of Function Arguments and no Large Method at the start functions (Low Cohesion and `run` findings stay: batch D). Design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| `codex::start` has one caller | `rg "codex::start" src tests` -> `src/daemon/launch.rs:360` | probed |
| The two loops and tails are identical except connect call and exit message | `src/codex.rs:515-538`, `:591-613` | read |
| `Rpc::connect` and `connect_endpoint(Path)` both apply `CALL_TIMEOUT` | `src/codex.rs:146`, `:154-166` | read (consultant) |
| The confined `last error` tail reaches `confined_codex_rejects_hostile_socket_links` | `tests/codex/confined_socket.rs:303-417`, `tests/codex/main.rs:58` | read (consultant) |
| No unconfined test starts a failing app-server | `rg FAKE_EXIT tests` (only `confined_socket.rs`) | probed (consultant) |
| `start_unconfined` has six and `start_confined` seven arguments, `start` seven | `src/codex.rs:454-476`, `:541-549` | read |

## 4. Out of scope

`run`, `observe`, `find_message`, the receipt logic, `reset_socket_dir`, the 30 s deadline value, any change of the spawned argv, environment or cwd, the `Link` accessors.

## 5. Amendments

1. (Tester pass m_10284: M6, M10, M8 survived; M3 and M5 classified.) Architect decision: M6 and M10 are gaps on an environment-isolation path (a dropped `env_clear` hands the daemon's whole environment, credentials included, to a Codex app-server; for the confined one, past the sandbox plan's `--unsetenv` list), and a security-path gap stays open only with the owner's approval, so they are closed here. New pins, shown PASSING on the current code (contract tests): (a) in `tests/codex/app_server_launch.rs`, an unconfined Codex session started by a daemon whose own environment holds a marker variable (a fictional name such as `A2AMX_TEST_AMBIENT_MARKER`; the developer finds the existing way to give the test daemon an environment, see `tests/common` `spawn_daemon_process`) shows an `app-server` that does not have the marker; the fake Codex (`tests/codex/main.rs`) records `env` per role like it records its arguments, written to a new file next to the existing ones; (b) the same for a confined session in `tests/codex/confined_socket.rs` (bwrap, as the other tests there). The pins assert the marker is absent, and also that a variable the request passes (`A2AMX_SESSION`, already recorded) is present, so an empty environment cannot pass. (c) M8: the exit-at-startup pin also asserts the text after `last error: ` is not empty (the exact content is racy against the first connect attempt). Scope grows to the files in section 0. Recorded, not closed: M3 (the initial `app_server_down` reason of `Link::started` is visible only before the first poll; no seam, row in `docs/verification-debt.md`); M5 (the explicit `current_dir` in `spawn_confined` is equivalent: `confine::wrap` always appends `--chdir`, `src/confine/wrap.rs:257`; the claim in section 2 that `server.cwd` kills it was false, architect miss, the line stays untouched). Mutants for the tester's confirmation: the unconfined and the confined `env_clear` dropped, the empty tail.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer (senior) Gemini 4 Hydrogen Medium for planning, working and advisor; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0; one architect amendment after the tester pass (amendment 1).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | intended difference (2) false: `Rpc::connect` already applies `CALL_TIMEOUT` (architect claim from a read of `connect_endpoint` only) | difference removed from the spec |
| draft review | consultant | "no test pins either text" false: the confined `last error` tail carries `unexpected socket link` to `confined_codex_rejects_hostile_socket_links` (architect's grep searched the phrase, not the behaviour) | claim corrected, test named as killer |
| draft review | consultant | no unconfined exit-at-startup pin existed; `config` ownership and `plan` inside the struct were awkward | new pin; struct by value without `plan`; helpers renamed `spawn_*` |
| tester pass | tester (deepseek) | M6, M10: dropping `env_clear` in either spawn survived all tests (isolation-path gaps) | amendment 1: two pins with a fictional marker variable in the daemon environment plus a positive control; both mutants then killed |
| tester pass | tester | spec claim false: `server.cwd` cannot kill the confined cwd mutant (bwrap `--chdir` makes the explicit `current_dir` redundant, M5 equivalent) | recorded in amendment 1 (architect miss: claim written without checking `confine::wrap`) |
| tester pass | tester | M8a (empty default of `last`) unobservable: the first iteration always records a connect error | row in `docs/verification-debt.md` (no seam); the non-empty-tail assertion kept |
| tester pass | tester | M3 (initial `app_server_down` reason of `Link::started`) survives: overwritten on the first poll | row in `docs/verification-debt.md` (no seam) |
| design read | consultant | optional: the two env tests share a nine-line preamble and the confined one keeps a copied `connections() >= 1` assertion; `.lines().all(..)` could be `contains`; doc line reads like spec prose | left, tagged `engineering`; follow-up candidate: a shared `spawn_marked_daemon` helper in `tests/codex/main.rs` |

Change tags: `AppServerLaunch`, `spawn_*`, `wait_until_ready`, `Link::started`, the three pins: engineering. No cs-driven change. Tester: 11 mutants plus the amendment confirmation (M6, M10, M8b killed; M8a, M3 classified; M5 equivalent). Whole-tree cs 815 -> 812; `src/codex.rs` 7.62 -> 8.19 (Excess Arguments and Large Method gone; Low Cohesion and `run` findings stay for batch D).
