# Spec 3j95: confined Codex socket tests, shared launch fixtures and four focused tests

## 0. Status

LOCKED. Context `a2amx-codex-confined-socket-tests-3j95-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `0af964b`.

Scope (may edit): `tests/codex/confined_socket.rs` only. Does not touch: any `src/` file, `tests/codex/main.rs` (its `FAKE_CODEX`, `BODY`, `complete`, `idle`, `Case`), `tests/codex/app_server_launch.rs` and `tests/codex/delivery.rs` (they write `FAKE_CODEX` the same way; a follow-up may share the helpers), `tests/common`, `docs/` (the architect adds the review record and ledger rows).

## 1. Why

CodeScene reports on `tests/codex/confined_socket.rs` (680 lines, 6 tests; `target/scratch/base-3j94/findings.tsv`, 485 findings): Low Cohesion at L1, Large Method at L4 (239 lines, cc 9, also a Complex Method), L304 (128), L434 (83), L519 (80) and L601 (80). Causes, each probed with `rg -c` on the base file:
- the confined-daemon gate (`let Some((state_dir, daemon)) = common::start_confined_daemon().await else { assert!(env A2AMX_REQUIRE_BWRAP unset); return; }`) is spelled 5 times, and the environment test has a sixth gate on `resolve_bwrap`;
- writing `FAKE_CODEX` to `<cwd>/codex` and `chmod 0755` is spelled 5 times (L25, L342, L455, L540, L627), the plan-failure test writes its own marker script;
- the `Request::Confine { confine: ConfineRequest::default(), request: Box::new(Request::NewSession(NewSession { .. })) }` literal (23 lines, the same `argv`, `cols` 40, `rows` 10, `cwd`, `ARGS_DIR` and `PATH` env and `harness: Codex`) is spelled 5 times (`rg -c 'NewSession \{'` gives 6: the sixth, in the plan-failure test, differs: `write: ["relative"]`, `deliver: Hold`, only `MARKER` in the env, and stays as is);
- the wait for the `sock/app.sock` symlink (`common::eventually(|| async { symlink_metadata(..).ok().filter(is_symlink).map(|_| ()) })`) is spelled 4 times (in the first test, the host-substituted test, the guest-mutation test and the environment test; `rg -n 'app.sock'`) and a fifth, scanning variant sits in the hostile-link test;
- the first test (239 lines) checks five unrelated things after one launch: stale links and the 0700 modes, the app-server arguments and confinement notice, the working directories and `--remote` arguments, the private pid namespace and its disappearance after a kill, and message delivery; the hostile-link test (128 lines) folds the overlong-link case (index 2: a fake listener, a directory scan, a connection count) into the loop of the three simple cases.

Alternatives rejected: moving the helpers to `main.rs` or `tests/common` (scope; `app_server_launch.rs` and `delivery.rs` repeat the script writing, a follow-up may move them); one table for all six tests (they assert different things; a failure should name its test); a builder with a `stale: bool` flag (the stale-link test sets its links before the request, so it stays on the plain helpers).

## 2. Target shape (the consultant attacks this)

File-local items (all private to `confined_socket.rs`):

- `fn skip_without_bwrap()`: the else-branch body, `assert!(std::env::var_os("A2AMX_REQUIRE_BWRAP").is_none(), "bubblewrap is required for this test")`. Called by `confined_daemon` and by the environment test.
- `async fn confined_daemon() -> Option<(TempDir, Daemon)>`: `common::start_confined_daemon().await`, calling `skip_without_bwrap()` on `None`. Replaces the 5 gates (callers write `let Some((state_dir, daemon)) = confined_daemon().await else { return; };`).
- `fn fake_codex(cwd: &Path) -> PathBuf`: writes `FAKE_CODEX` to `<cwd>/codex`, mode 0755, returns the path. Replaces the 5 spellings (the hostile loop calls it once per case directory).
- `fn codex_request(program: &Path, cwd: &Path, name: &str, extra_env: &[(&str, &str)]) -> Request`: the `Request::Confine` literal with `ConfineRequest::default()`, `NewSession { argv: [program], cols: 40, rows: 10, cwd, env: ARGS_DIR, PATH, then extra_env in the given order, name, harness: Codex, ..NewSession::default() }`. Replaces the 5 literals. `NewSession` derives `Default` (`src/wire.rs` L151); the base sets `reset`, `control_from`, `watch` empty and `activity`, `heartbeat`, `deliver`, `team`, `role`, `remote` to `None`, which is what `Default` yields.
- `async fn wait_for_app_link(socket_dir: &Path)`: the `eventually` wait for `socket_dir/app.sock` to be a symlink. Replaces the 4 identical waits (the base waits through a local `app_link` path in the first test and `socket_dir.join("app.sock")` elsewhere; the same check).
- `struct ConfinedCodex { fake: FakeCodex, _daemon: Daemon, state_dir: TempDir, cwd: PathBuf, _work: TempDir, sender_token: String, sender_addr: SocketAddr }` (this field order keeps the base drop order: fake, daemon, state directory) with `async fn start_with(name: &str, extra_env: &[(&str, &str)], configure: impl FnOnce(&FakeCodex)) -> Option<Self>`: the gate, the admin client, the `sender` agent (`new_agent`, Generic, Hold), the work and `workspace` directories, `fake_codex`, `codex_request`, the session directory `run/codex/s2` and its `sock` directory, the spawned request, `wait_for_app_link`, `FakeCodex::bind(sock/fake)`, `configure(&fake)`, the `Created` assertion. (The `configure` closure keeps `set_threads`/`auto_enter` before `created` is awaited, as in the base; `Case::start_with` in `main.rs` is the precedent.) Callers: the three split tests of the first test that need a running session (notice, pid namespace, delivery). The guest-mutation test stays on the plain helpers, because its `FAKE_SESSION_DIR` is `<state_dir>/run/codex/s2`, a path under the daemon's state directory that a caller cannot put in a static `extra_env`, and it asserts on `socket_dir`. The session id `s2` depends on the `sender` agent taking `s1` (`common::new_agent`); every test that names `s2` keeps the sender agent.
- Hostile links: `fn hostile_request(cwd: &Path, index: usize, link: (&str, String), exit: &str) -> Request` is NOT added; the two tests below call `codex_request` with the `FAKE_LINK`/`FAKE_HASH_LINK` pair and `FAKE_EXIT` in `extra_env`.

Test layout (names exactly; 6 base tests minus two split plus six new = 10):
- Unchanged names, bodies on the helpers: `confined_codex_plan_failure_does_not_start_app_server` (gate only), `confined_codex_rejects_host_substituted_socket_dir` (env order `A2AMX_NO_AUTHORIZE_PEERS`, then `FAKE_CONFINED`, as the base), `confined_codex_guest_cannot_replace_socket_directory` (plain helpers; env `FAKE_CONFINED`, `FAKE_GUEST_MUTATION`, `FAKE_SESSION_DIR` in the base order, the sender agent kept), `confined_app_server_does_not_inherit_daemon_environment` (own daemon process; `skip_without_bwrap`, `fake_codex`, `codex_request`, `wait_for_app_link`).
- `confined_codex_uses_private_socket_dir_and_delivers` becomes `confined_codex_replaces_stale_links_in_a_private_socket_dir` (plain helpers, the sender agent kept so Codex is `s2`: the stale `/tmp` symlinks in `s2` and `s2/sock`, then the link wait, the stale links gone, the two 0700 modes, fake bound, created), and on `ConfinedCodex::start_with("agent-impl", &[("FAKE_CONFINED","1"), ("A2AMX_NO_AUTHORIZE_PEERS","1")], thread-1 idle + auto_enter)`: `confined_codex_app_server_gets_the_confinement_notice_cwd_and_remote_args` (the single `developer_instructions=` argument, the notice prefix, no peer-authorization prompt, equality with `a2amx::confine::notice(plan(..))`, `server.cwd`, `tui.cwd`, `tui.args`), `confined_codex_runs_in_a_private_pid_namespace_that_ends_with_the_session` (`server.pidns` and `tui.pidns` differ from the host, the kill, the session list without Codex, no process left in either namespace) and `confined_codex_delivers_a_message_to_the_confined_app_server` (send from `sender`, `submitted`, the first turn start contains `BODY`).
- `confined_codex_rejects_hostile_socket_links` becomes `confined_codex_rejects_hostile_socket_links` (cases 0, 1 and 3 of the base table, names `hostile-0`, `hostile-1`, `hostile-3` and directories `case-0`, `case-1`, `case-3`, `FAKE_EXIT` `1`, the outside listener checked at the end; the sender agent kept) and `confined_codex_rejects_an_overlong_socket_link` (case 2: name `hostile-2`, directory `case-2`, `FAKE_LINK` with the 81-character name, `FAKE_EXIT` `5`, the sender agent kept, the new-directory scan, the `short` fake listener, zero connections after 100 ms).

Behaviour preserved: every assertion and literal. Declared changes: the extra_env order of each test is the base order; the permission and stale-link assertions of the first test run in their own test; the outside-listener `accept` check no longer runs in the overlong-link test (that case links under the guest prefix, not to the outside socket); the app-server `NewSession` literal uses `..NewSession::default()` (the same values); `unwrap` and `expect` texts of folded calls may change, assertion messages are kept. Each of the four split tests starts its own confined daemon: four launches instead of one, so the file's runtime grows (record the per-test times in the report).

## 3. Out of scope

`src/`, `tests/codex/main.rs`, the two sibling codex test files, `tests/common`; Low Cohesion if it remains (dispositioned on merit with numbers).

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test codex -- --list`: the base names minus the two split plus the six new (10 in `confined_socket`); `A2AMX_REQUIRE_BWRAP=1 cargo test --test codex confined_socket:: -- --nocapture` passes on this host (bubblewrap present; the variable makes a skip fail; the filter `confined_` would also match `app_server_launch::unconfined_app_server_does_not_inherit_daemon_environment`), repeated three times to show the split tests are not racy.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j94 CAND`: the five Large Methods and the Complex Method cleared; Low Cohesion dispositioned; any added finding dispositioned on merit with evidence.
- Full `cargo test` once. Tester mutation check (isolated, scratch snapshot, AGENTS.md bounds; no mutant touches a path that re-executes the binary: `foreground`, `current_exe`; inherited `ulimit -u`, `timeout`, `pgrep -c -x a2amx` guard, no inherited `CARGO_TARGET_DIR`): `src/codex` socket-link checks (the `unexpected socket link` rejections: `..`, hash link, overlong, elsewhere, host-substituted directory), the 0700 modes and stale-link removal, the guest-mutation denial, the environment scrub of the app-server, and the fixtures (`wait_for_app_link`, `codex_request` env order, `ConfinedCodex` `configure`). Security path: any surviving `src/` mutant is a gap that needs the owner's approval.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 6 tests, 5 `start_confined_daemon` gates (+1 `resolve_bwrap` gate), 5 `FAKE_CODEX` writes, 6 `NewSession {` literals (5 replaceable, 1 plan-failure), 4 `app.sock` waits plus 1 scanning variant | `tests/codex/confined_socket.rs` | probed `rg -c` and `rg -n`, re-probed by the consultant |
| `common::new_agent` creates the `sender` Generic session as `s1`, so Codex is `s2` | `tests/common/mod.rs` L412-434 | read by the consultant |
| `NewSession` derives `Default` | `src/wire.rs` L151 | read |
| `common::start_confined_daemon()` returns `Option<(TempDir, Daemon)>` | `tests/common/mod.rs` L79 | read |
| `Case::start_with(configure)` is the precedent for a `configure` closure | `tests/codex/main.rs` L82 | read |
| `FakeCodex::{bind, set_threads, auto_enter, connections}` public | `tests/common/fake_codex.rs` | read |
| `tests/codex/main.rs` imports `Client`, `Deliver`, `Harness`, `Daemon`, `NewSession`, `Request`, `Response`, `PathBuf`, `Duration`, `symlink`, `PermissionsExt`, `TempDir`, `SocketAddr`, `FakeCodex` | `tests/codex/main.rs` L6-20 | read |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/codex/confined_socket.rs` (6 tests to 10): CodeScene 485 to 478, none added. Cleared: five Large Methods, the Complex Method and Low Cohesion. The developer's advisory score is 10.00.

Time: developer about 12 min, no fix round; tester about 40 min (mutation runs on the full `codex` binary take 40 to 145 s each).

Mutants: developer 3 fixture mutants, all killed (`codex_request` drops `extra_env`, `wait_for_app_link` a no-op, `ConfinedCodex` skips `configure`). Tester 14 mutants: 11 killed (hash-link and host socket-directory `NOFOLLOW` removed, the elsewhere prefix, socket-directory mode 0700 to 0755, stale-link removal, guest read-only directory made writable, environment scrub removed, pid-namespace flag removed, delivery ticket removed, `wait_for_app_link` inverted, `configure` ignored), 3 survive. Two survivors are in `src/codex/rpc.rs` (security path, pre-existing, the base six-test file survives them too): the `!name.contains('/')` guard removed, and `name.len() <= 80` changed to `<= 81`. In both the rejection still happens downstream (`openat` of a name that does not exist), because the fixtures give the link no target to reach; a test that placed a real socket where a slash or an 81-character name would resolve would kill them. Recorded as gaps in `docs/verification-debt.md` for the owner's decision (AGENTS.md: a gap on a security path needs the owner's approval to stay open). The third survivor is `codex_request` with `extra_env` reversed: the keys are distinct and the shell script reads them by name, so the order is equivalent. Architect mutant: `src/codex/launch.rs` L221 socket-directory mode `0o700` to `0o755`, killed by `confined_codex_replaces_stale_links_in_a_private_socket_dir`, restored by sha256.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: `ConfinedCodex::start_with` cannot serve the guest-mutation test: its `FAKE_SESSION_DIR` is a path under the daemon's state directory that a static `extra_env` cannot carry, and it asserts on `socket_dir` | the guest-mutation test stays on the plain helpers (architect miss: fixture env assumption) |
| Draft review | consultant | MED: session id `s2` depends on the `sender` agent taking `s1`; the spec did not say the stale-link test keeps it | stated for every test that names `s2` |
| Draft review | consultant | MED: the spec called the host-substituted env order `FAKE_CONFINED` then `A2AMX_NO_AUTHORIZE_PEERS`, reversed from the base while claiming every literal preserved | base order per test stated (architect miss) |
| Draft review | consultant | MED: the filter `confined_` also matches `app_server_launch::unconfined_app_server_does_not_inherit_daemon_environment` | filter `confined_socket::` |
| Draft review | consultant | LOW: `NewSession {` count is 6 (the plan-failure literal differs); app.sock wait anchors wrong; field order changes drop order; hostile split names and the sender agent unstated | claims table corrected, fields reordered, names stated (architect misses in counts and anchors) |
| Tester pass | tester | two `src/codex/rpc.rs` survivors (slash guard, 80-byte bound), both also surviving on the base file | ledger rows; owner decides whether they may stay open |

Change tags: the six helpers and the `ConfinedCodex` fixture, and the splits: engineering (each removes text repeated 5 times or gives a long test one behaviour). No cs-driven change.
