# Spec 3j117: confine runtime-grant tests with a shared argv-sequence check and one test per concern

## 0. Status

LOCKED. Context `a2amx-confine-grants-runtime-3j117-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `f2e17ca` (spec 3j116 committed, not pushed).

Scope (may edit): `tests/confine/grants_runtime.rs` and `tests/confine/main.rs` (one added helper, section 2 item 1).

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, every other `tests/confine/` module, `tests/common/`.

Public test seams, unchanged: `confine::plan`, `confine::plan_with_path`, `confine::plan_with_preflight`, `Plan::wrap`, `Plan::with_bwrap`. Behavior-preserving test refactor: every scenario keeps its inputs and asserted values. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j116/findings.tsv` (390 findings) has, for `grants_runtime.rs`: Large Method at line 4 (`runtime_grants_select_sockets_and_environment`, 82 lines, threshold 70), Large Assertion Blocks at lines 88, 141, 211 and 498, and a file-level Low Cohesion row. Two causes, not one:

- The Large Method is four concerns on one fixture: a restricted plan unsets `DOCKER_HOST` and `CONTAINER_HOST`; the `docker` grant unhides the docker socket; podman's socket stays hidden or skipped (host-dependent branches); the granted wrapper keeps `DOCKER_HOST` and `DOCKER_CONTEXT` and still unsets `CONTAINER_HOST`.
- The file asserts on the bwrap argument vector with a hand-written `wrapped.windows(N).any(|window| window == [..])` closure at 14 sites (`rg -n "windows\(" tests/confine/grants_runtime.rs`), each four to six lines long, and writes the same `~/.config/gh/hosts.yml` fixture five times (lines 92, 146, 193, 503, 573). The three assertions "writable, not read-only, not protected" repeat in three tests (lines 114-116, 162-164, the loop at 601-604).

The Large Assertion Block rows at 88, 141, 211 and 498 are runs of four or more set assertions on one plan (114-117, 161-164, 236-239, 528-540); an earlier spec (3j70) showed the rule depends on more than the run length, so this spec promises no row beyond the Large Method; whichever of the four the scan leaves is recorded with its reason, not contorted.

Alternatives rejected: splitting the three credential tests into a plan test and a wrapper test (each pair would repeat its fixture and plan setup, adds three tests that pin nothing new, and would not shorten the runs that form the rows: the consultant's finding F5; the plan check and the argv check are one behavior at two layers); a macro or table of (argv, expected) rows (each site asserts a different sequence, present or absent); a helper taking the plan and doing the wrap (the sites differ in `with_bwrap` and the harness); moving the other modules' `.windows` sites now (a follow-up, together with folding the private `unsets` of `wrap_and_sockets.rs:12` into `argv_has`); a second module for the file (adds a Low Cohesion row, ledger rows 6, 7, 23).

## 2. Target shape

1. `tests/confine/main.rs`, next to `plan_ok` and `plan_error`: `fn argv_has(argv: &[String], sequence: &[&str]) -> bool` returning `argv.windows(sequence.len()).any(|window| window == sequence)`. Private fn, visible to child modules like its neighbours. Not "the one place": `wrap_and_sockets.rs:12` has a private `unsets(argv, name)`, `harness_config.rs:58/64` has `bind_position` / `tmpfs_position` (positions, a different question); this spec leaves them and the follow-up folds `unsets` into `argv_has`. The 14 sites in `grants_runtime.rs` use it: `!argv_has(&restricted_wrapped, &["--unsetenv", "DOCKER_HOST"])` and so on, every negation kept (lines 71, 76, 129, 134, 182, 357, 621 are negations). `window == sequence` compares `&[String]` with `&[&str]` and compiles (`String: PartialEq<&str>`, as `wrap_and_sockets.rs:13` does). In `git_credentials_grant_lifts_both_files_only` the closure compares `window[1] == path` with `path: Cow<str>`; write `&["--bind", &path, &path]` and, if the compiler rejects the coercion, `let path = path.as_ref();` first.
2. `fn assert_lifted_writable(plan: &confine::Plan, path: &Path)` in `grants_runtime.rs`: asserts `plan.writable.contains(path)`, `!plan.readonly.contains(path)`, `!plan.protected.contains(path)`, each with a message naming the path. Used at the three places that assert exactly those three: lines 114-116 (`granted`, `gh`), 162-164 (`granted`, `gh`, plus the separate `config` writable assertion stays), and the loop at 601-604 (`plan`, both credential files). `exact_write_lifts_a_granted_credential_path` (206-207: writable and not read-only only) and the cargo/cache/huggingface tests keep their own assertions: their sets differ.
3. `fn gh_config_dir(fixture: &Fixture) -> PathBuf` in `grants_runtime.rs`, above the first test that uses it: creates `~/.config/gh` with `hosts.yml` (`"github.com:\n"`) and returns the canonical directory. Used by the five tests that write it. The tests that also need the canonical `~/.config` (141, 498) canonicalize `fixture.home.join(".config")` after calling it; `gh_grant_opens_only_its_paths_and_conflicts_with_exact_hides` and `git_credentials_grant_lifts_both_files_only` keep the `.git-credentials` and `.config/git/credentials` writes inline (two uses, different shapes), and the latter still creates `gh` through the helper (the old test had it).
4. `plan_ok` / `plan_error` apply to the whole file: the sites that plan `Harness::Generic` in `fixture.cwd` with `fixture.host()` and `.expect(..)` use `plan_ok(&fixture, request, what)` (lines 9, 29, 95, 104, 150, 195, 256, 270, 291, 315, 339, 364, 395, 518, 591, 632), and the `Ok(_) => panic!` match at 555 uses `plan_error` (inside the loop; the request moves by value). Unchanged: 423 and 429 (custom host), 220 (`plan_with_path`), 457 and 483 (`plan_with_preflight`).
5. `runtime_grants_select_sockets_and_environment` is replaced by four tests, each its own `Fixture`; the state each needs (the old test planned everything with `~/.docker/run/docker.sock` present; two of the new tests drop that file, which does not change what they assert because `src/grant.rs:41/43` select `DOCKER_ENV` and `PODMAN_ENV` by grant name, and podman involves only `/run` paths):
   - `restricted_plan_unsets_the_docker_and_container_host_variables`: no socket file; default plan, `wrap` (no `with_bwrap`, as the old code had it), the two `--unsetenv` assertions;
   - `docker_grant_unhides_the_docker_socket_and_the_host_socket_path`: the `~/.docker/run/docker.sock` file, the `docker` plan, `!hidden_paths().contains(&docker_socket)` and the `/run/docker.sock` hidden and skipped assertions;
   - `docker_grant_keeps_the_podman_socket_hidden_or_skipped`: the `docker` plan only; the `if let (Some, Some) .. else ..` block and its two messages `"podman socket must stay hidden or skipped"`, unchanged;
   - `docker_grant_keeps_docker_variables_and_still_unsets_container_host`: the `docker` plan, `wrap` (no `with_bwrap`), the three assertions.
   The other credential tests are not split.
6. Tests and helpers keep their positions. The count in this file goes 15 to 18 (socket test 1 to 4). No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at 4 (82 lines), Large Assertion Blocks at 88, 141, 211, 498 | `findings.tsv` | probed |
| 2 | 15 tests, 644 lines, 14 `.windows(` sites | `rg -c '^#\[test\]'`, `wc -l`, `rg -n "windows\("` | probed |
| 3 | `plan_ok(fixture, request, what)` and `plan_error(fixture, request, what)` exist and plan `Harness::Generic` in `fixture.cwd` | `tests/confine/main.rs:192`, `:196` | read |
| 4 | `hosts.yml` written at lines 92, 146, 193, 503, 573 | `rg -n hosts.yml` | probed |
| 5 | `a2amx::confine::Plan::wrap` takes `Vec<String>` and returns `Vec<String>` (the `wrapped` value) | used at `grants_runtime.rs:16-18` | read |
| 5b | sibling helpers: `unsets` (`wrap_and_sockets.rs:12`), `bind_position`/`tmpfs_position` (`harness_config.rs:58`, `:64`) | `rg -n "fn .*argv: &\[String\]" tests/confine` | probed |
| 6 | no other test or doc names the four replaced tests | `rg -n` over `tests docs` | probed: only the old tests and, if any, this spec |

## 4. Out of scope

Other modules' `.windows` sites; `grant_writes_and_create.rs:52`; `grants_links_and_env.rs`; Low Cohesion rows; anything in `src/`.

## 5. Acceptance

- `cargo test --test confine` passes twice (283 to 286 tests; the developer states the base from `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "\.windows\(" tests/confine/grants_runtime.rs` finds nothing; `rg -n "fn runtime_grants_select_sockets_and_environment" tests` finds nothing.
- Every expected value of the old tests is present in the new tests (architect compares from `git diff -U0`).
- Whole-tree scan against `target/scratch/cand-3j116`: the Large Method row cleared, nothing added; each Large Assertion Block row that stays (88, 141, 211, 498) recorded with its reason (the architect runs it).
- Tester mutation pass in a scratch snapshot: `src/grant.rs` and `src/confine/` grant handling mutated (the docker grant stops unhiding the socket, podman stays visible, the restricted plan stops unsetting `DOCKER_HOST` or `CONTAINER_HOST`, `DOCKER_HOST` unset under the grant, `CONTAINER_HOST` not unset, `gh` directory read-only or protected, `cargo-token` lifts the whole cargo directory, `huggingface-token` lifts the cache, `git-credentials` lifts only one file, a cache grant stops hiding its default hides, missing granted path becomes unresolved), plus mutants the spec does not name.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0. Fix rounds after the first implementation: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | per-test state paragraph contradicted itself (which tests need the socket file and the docker plan) | rewritten as one rule per test; the two inputs that changed against the old test justified from `src/grant.rs` |
| draft review | consultant | claim that `argv_has` is "the one place" was false (`unsets` in `wrap_and_sockets.rs`, `bind_position`/`tmpfs_position`) | claim corrected, follow-up recorded, claims row added |
| draft review | consultant | the three plan/wrapper splits of the credential tests would duplicate fixtures, add tests that pin nothing new and not clear the rows (metric gaming), and section 1's one-cause diagnosis was wrong | splits dropped; spec promises only the Large Method; `assert_lifted_writable` and `gh_config_dir` added for the repeated domain shapes |
| draft review | consultant | `plan_ok` / `plan_error` scope ambiguous | sites listed by line |
| implementation | developer | `Plan` sets are `Vec<PathBuf>`, so `contains(&Path)` does not compile | `iter().any(|entry| entry.as_path() == path)`, same meaning |
| tester pass | tester | `/run/docker.sock` removed from `DOCKER_SOCKETS` survives; skipped-path insertion removal survives (masked by default hides) | both pre-existing (assertions and test unchanged in meaning), ledgered in `docs/verification-debt.md`; a security-path gap is not involved (test-only, plan hide lists) |
| tester pass | tester | dropping any one check of `assert_lifted_writable` in the test code survives | classified equivalent: a deleted test assertion always survives; the checks are pinned together by the killed production mutants (writable replaced by read-only, protected derivation) |

Times: consultant about 6 min, developer about 12 min over 1 round, tester about 25 min. Scan 390 to 385: Large Method -1 and Large Assertion Blocks -4 in `grants_runtime.rs`, nothing added (the spec promised only the Large Method; the four assertion-block rows cleared as well). Confine tests 283 to 286. Tester: about 25 valid production mutants killed, two survivors (ledgered), the `argv_has` always-true and always-false probes each fail 5 tests. Architect fresh checks: `cargo test --test confine` 286 passed, clippy `-D warnings`, `cargo fmt --check`, `git diff --check` clean, zero suppressions added, every removed string literal still present. Change tags: all `engineering` (one place for "this argument sequence appears", one for "writable, not read-only, not protected", one for the gh fixture; the socket test split by concern).
