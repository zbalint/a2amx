# Spec 3j112: confine test fixtures share one stub writer, one git-repo fixture and one wrap helper

## 0. Status

LOCKED. Context `a2amx-confine-fixtures-3j112-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `a876ead` (spec 3j111 committed).

Scope (may edit): `tests/confine/main.rs`, `tests/confine/paths_and_git_config.rs`, `tests/confine/wrap_and_sockets.rs`, `tests/confine/notices_and_preflight.rs`, `tests/confine/real_bwrap/refusals.rs`, `tests/confine/bwrap_probe_messages.rs` (its `write_probe_script` calls the shared writer), and `tests/confine/grants_links_and_env.rs` for one visibility keyword (item 4). Does not touch: any file under `src/`, `tests/common/`, `tests/confine/harnesses/wrap.rs`, `tests/grant/`, any other test directory, `docs/` (the architect adds the review record), `Cargo.toml`.

Public test seams: `confine::plan`, `Plan::with_bwrap` and `Plan::wrap`, `confine::notice`, `confine::preflight_env`, and the daemon through `common`, all unchanged. Behavior-preserving test refactor: every test keeps its name, its inputs and its asserted values; the one exception is the split of `wrap_unsets_base_and_container_environment_in_stable_order` (item 3), whose pieces get the names the spec gives. That test name claims an order that no assertion checks (every check is a per-name `windows(2).any`); the split does not add an order assertion and the review record notes it. A bug found on the way goes to `docs/backlog.md` and is not fixed here.

## 1. Why

`target/scratch/cand-3j111b/findings.tsv` (417 findings, tree `69ac1fd6`) lists 10 rows in the three files this spec owns: `tests/confine/main.rs` Code Duplication at L77, L88, L104; `paths_and_git_config.rs` Code Duplication at L220, L279, L300, L320 and Large Method at L341 (70 lines); `wrap_and_sockets.rs` Large Method at L4 (75 lines) and Code Duplication at L80 and L145.

What the code does today:
- `main.rs` has three functions, `stub_path_dir(exit_code)`, `probe_fail_stub_path_dir()` and `bwrap_probe_fail_stub_path_dir()`, each 11 to 15 lines (`main.rs:77-118`): make a temp dir, write an `sh` script named `bwrap`, set mode 0755. They differ only in the script and in their `expect` texts. `notices_and_preflight.rs:381-392` writes a fourth executable script (`env` recorder) the same way, and `bwrap_probe_messages.rs:3-12` `write_probe_script(dir, name, body)` does write plus chmod 0755 a fifth time (then canonicalizes).
- `paths_and_git_config.rs` has six tests (L173, L220, L244 (builds the repo twice), L279, L300, L320) that build `fixture.cwd/repo/.git/hooks`, set up `.git/config` (written, a FIFO or a directory), and assert `plan.protected.contains(&canonicalize(..))`. 13 `plan.protected` assertions exist; 10 have the four-line canonicalize form (L195, 199, 203, 234, 238, 273, 294, 310, 314, 335); L85 and L434 are negated and L86 is pre-canonicalized, and those three stay. The test at L341 (`write_rules_work_through_symlinked_home_root_and_runtime_dir`) runs the same `match confine::plan(..) { Ok(_) => panic!(..), Err(e) => e.to_string() }` three times.
- `wrap_and_sockets.rs` repeats `confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()).expect(..).with_bwrap(PathBuf::from("bwrap")).wrap(argv).expect(..)` at 5 sites in 4 tests (L6, L37, L82, L147, L294) and the `windows(2).any(|w| w == ["--unsetenv", name])` predicate 9 times (L33, 52, 57, 69, 125, 138, 191, 197, 207; L75 is a `--tmpfs` check). Four other tests keep the plan or differ and stay as they are: L324 (keeps the plan), L442 (`Harness::Omp`), L585 and L614 (assert `plan.hidden_paths()` before wrapping). Two tests carry the same 29-name credential list that `grants_links_and_env.rs:4` owns as `CREDENTIAL_ENV` (same set, same order; `wrap_and_sockets.rs` would import it as `super::grants_links_and_env::CREDENTIAL_ENV`).

Alternatives rejected: one table over the five git-config tests (each names a different layout and expected protected path); a second copy of the list in `main.rs` (the point is one list); touching `harnesses/wrap.rs` (its 42-name list also holds 13 socket names, a different truth).

## 2. Target shape

1. `main.rs`:
   - `fn write_executable(path: &Path, script: &str)` writes the script and sets mode 0755 (the one copy of the chmod code). `bwrap_probe_messages.rs::write_probe_script` calls it and keeps its own canonicalize; `notices_and_preflight.rs`'s `env` recorder block calls it too.
   - `fn bwrap_stub_dir(script: &str) -> TempDir` writes `<tmp>/bwrap` through `write_executable`.
   - `fn stub_path_dir(exit_code: i32) -> TempDir` stays (it formats the script) and calls `bwrap_stub_dir`. `probe_fail_stub_path_dir` and `bwrap_probe_fail_stub_path_dir` are deleted; their scripts become two consts in `real_bwrap/refusals.rs` (their only user) and its two call sites (L80, L97) call `bwrap_stub_dir(..)`.
2. `paths_and_git_config.rs`: `Fixture::git_repo(&self) -> PathBuf` (impl block in this file) creates `cwd/repo/.git/hooks` and returns the repo (callers use `repo.join(".git")`); a free `fn assert_protects(plan: &confine::Plan, path: &Path)` asserts `plan.protected` contains the canonical path and names the path in its message. The six tests and the 10 four-line assertions listed in section 1 use them; L85, L86 and L434 stay. `plan_with_timeout` stays. The L341 test gets a local `fn plan_rejection(request: ConfineRequest, cwd: &Path, host: &Host) -> String` for its three rejections (`plan_basics.rs:14` `plan_error` takes the fixture's own host and cwd, so it does not fit; the test needs a symlinked host).
3. `wrap_and_sockets.rs`: `fn wrapped(fixture: &Fixture, request: ConfineRequest, argv: &[&str]) -> Vec<String>` is plan, `with_bwrap(PathBuf::from("bwrap"))`, `wrap` (5 sites); `fn unsets(argv: &[String], name: &str) -> bool` is the `--unsetenv` predicate (9 sites). `wrap_unsets_base_and_container_environment_in_stable_order` splits into three tests: `wrap_unsets_base_and_container_environment`, `docker_grant_keeps_docker_host_and_context_and_unsets_the_other_container_names` and `docker_grant_masks_the_runtime_directory_with_tmpfs`; together they keep every assertion of the old test. The 29-name lists use `CREDENTIAL_ENV`; the kept-credentials test skips `GITHUB_TOKEN`.
4. `grants_links_and_env.rs`: `const CREDENTIAL_ENV` becomes `pub(super) const`. Nothing else changes.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | The 3 stub functions differ only in script and expect text | `main.rs:77-122` | read |
| 2 | Call sites of the stubs: `stub_path_dir` 4 (`notices_and_preflight.rs:373,380`, `refusals.rs:71,98`), `probe_fail_stub_path_dir` 1 (`refusals.rs:80`), `bwrap_probe_fail_stub_path_dir` 1 (`refusals.rs:97`) | `rg -n` over `tests` | probed |
| 3 | `Plan::wrap` returns `Result<Vec<String>>` | `src/confine/wrap.rs:211` | read |
| 4 | `wrap_and_sockets.rs` credential lists equal `grants_links_and_env.rs:4` as sets | python set compare of the two blocks | probed |
| 5 | `plan.protected` appears 13 times in `paths_and_git_config.rs`, 10 in the four-line form | consultant read, line list in section 1 | read |
| 6 | `with_bwrap` has 9 sites in 7 tests, 5 of them the plain chain | consultant `rg -c` and read | read |

## 4. Out of scope

`harnesses/wrap.rs` (42-name list), `notices_and_preflight.rs`'s Large Assertion Blocks and Large Method rows, `limits_and_hides.rs`, `git_dirs_and_roots.rs`, `plan_basics.rs`, `grants_runtime.rs`; other files' `Low Cohesion` rows.

## 5. Acceptance

- `cargo test --test confine` passes twice with 254 tests (252 today plus two from the split; `cargo test --test confine -- --list | tail -1`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn probe_fail_stub_path_dir|fn bwrap_probe_fail_stub_path_dir" tests` finds nothing, and `rg -n "set_mode\(0o755\)" tests/confine/main.rs tests/confine/bwrap_probe_messages.rs tests/confine/notices_and_preflight.rs` shows one hit (in `write_executable`); `plan_basics.rs:204` restores a directory and is out of scope.
- Whole-tree scan of the final tree via `scripts/codescene-count.sh` compared with `target/scratch/cand-3j111b`: the ten rows cleared, nothing added (architect runs it; the developer's `cs check` is not evidence).
- Tests are the deliverable: the tester runs a mutation pass in a scratch snapshot (stub script exit code, `write_executable` mode 0644, `unsets` predicate negated, `assert_protects` always true, `git_repo` without `hooks`).

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini Helium (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 1.

Result: seven test files, +138 / -304 lines; 252 tests became 254 (one split into three, none lost). Whole-tree CodeScene scan 417 to 406 (tests -11, src and other unchanged), nothing added; all 11 rows of the three files cleared (`main.rs` 3, `paths_and_git_config.rs` 5, `wrap_and_sockets.rs` 3). The spec said 10 rows while the rows it lists add up to 11 (3 + 5 + 3); the architect's total was off by one.

Time: consultant about 12 min; developer about 11 min (implementation) plus about 4 min (fix round); tester about 22 min.

Mutants (tester, scratch snapshot, one focused run each; architect reran two over the whole test binary in the checkout with a checksum restore): killed: `write_executable` mode 0644, `stub_path_dir` ignoring `exit_code`, `PROBE_FAIL_STUB_SCRIPT` exit after `--version` changed, `unsets` with `all` and with the first window only, `git_repo` without hooks, `assert_husky_hooks_protected` without writing the config. Survivors: `assert_protects` body `true`, the kept-credentials filter dropping a second name, `plan_rejection` returning an empty string on `Ok`, and the removed `DOCKER_CONTEXT` and `--tmpfs` assertions are mutants of the tests' own oracle (unobservable); `wrap_with_bwrap` using another bwrap path survives the whole binary (gap, same on the base, ledger row); the `*) exit 42` branch of `BWRAP_PROBE_FAIL_STUB_SCRIPT` changed to `exit 0` survives because the same test's env stub fails independently (gap, same on the base, ledger row). The tester's first batch ran in the checkout, not the scratch copy, and one probe had an invalid regex; both were rerun and excluded.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: `bwrap_probe_messages.rs::write_probe_script` already did write plus chmod 0755; the draft's `write_executable` would have been a fifth copy | `write_executable` shared, `write_probe_script` calls it, file added to scope |
| Draft review | consultant | MEDIUM: "8 tests" use the plain wrap chain; only 5 sites in 4 tests do (the others keep the plan, use Omp or assert hidden paths) | sites listed, the others stay |
| Draft review | consultant | MEDIUM: only 10 of 13 `plan.protected` assertions have the four-line form; a test (L173) and the double-repo test (L244) were missing; two negated | line list in the spec |
| Draft review | consultant | MEDIUM: the spec kept every test name yet split a test whose name ("stable order") claims an order no assertion checks | split names given, noted here; no order assertion added |
| Draft review | consultant | MEDIUM: a second `plan_error` next to `plan_basics.rs:14` | local `plan_rejection` with the reason (needs a symlinked host and a custom cwd) |
| Draft review | consultant | LOW: probe consts belong in `refusals.rs`; wrong line anchors; present-tense import claim; two returns of the same type | applied |
| Implementation | developer | `Fixture::git_repo` and `assert_protects` left two husky-test duplication rows (L272, L301) | fix round: `assert_husky_hooks_protected(config)`, 3 tests share it |
| Implementation | developer | `let wrapped = wrapped(..)` shadows the helper fn | renamed `wrap_with_bwrap` |
| Architect review | architect | the row total in section 1 said 10 where the scan lists 11 | recorded here |
| Tester pass | tester | first mutant batch ran in the checkout, one probe ran zero tests | rerun in scratch; both marked invalid |

Change tags: all `engineering`. `write_executable` removes four copies of chmod code; `git_repo`, `assert_protects` and `assert_husky_hooks_protected` name what the hooks tests share; `wrap_with_bwrap` and `unsets` name the wrap tests' two repeated steps. `plan_rejection` has a nested definition and a single panic text where each of the three sites had its own: it reads shorter but names the failing site less; accepted.

