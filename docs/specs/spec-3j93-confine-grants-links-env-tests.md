# Spec 3j93: confine grant, symlink and environment tests, shared plan, alias and argv fixtures

## 0. Status

LOCKED. Context `a2amx-confine-grants-links-env-tests-3j93-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `32835d6`.

Scope (may edit): `tests/confine/grants_links_and_env.rs` only. Does not touch: any `src/` file, `tests/confine/main.rs` and the sibling confine test files (they repeat the plan, wrap and `windows` patterns; a follow-up may move the new fixtures to `main.rs`), `tests/common`, docs other than this spec's review record and the verification ledger.

## 1. Why

CodeScene reports on `tests/confine/grants_links_and_env.rs` (761 lines, 14 tests; `target/scratch/base-3j92/findings.tsv`): Large Method at L272 (164 lines), L536 (74) and L683 (75), Complex Method at L612 (cc 10), Code Duplication at L136, L160 and L243, and Low Cohesion. Causes, read in the file:
- the `match confine::plan(..) { Ok(_) => panic!(..), Err(error) => error }` block (10 lines) appears 9 times (8 through `confine::plan`, one through `plan_with_path`), and in 7 of those the setup is the same: create `~/.config`, symlink `gh` to a target, ask for the `gh` grant (`Plan` has no `Debug`, `src/confine.rs` L171, so `expect_err` is unavailable);
- `plan.with_bwrap(PathBuf::from("bwrap")).wrap(vec!["true".into()])` appears 6 times, the `windows(2)` `--unsetenv` test 6 times and the `windows(3)` bind test 5 times (nested unhide 1, ssh loop 3, operator write 1);
- the 29-name credential list is spelled twice (matrix test and `gh` test, the `gh` test as 3 plus 26 names);
- the matrix test (164 lines) does four unrelated jobs per grant (writable paths, unrelated hides, aws hide, environment release);
- the ssh stand-in test (cc 10) mixes the plain plan with the loop over `no_default_hides`; the ssh operator test mixes two override checks with two hide checks.

Alternatives rejected: moving fixtures into `main.rs` now (scope); a table merge of the alias tests (each pins a distinct target class, and a failure should name it); a `Fixture` method for the alias (it would add a responsibility to the shared fixture for one file); helpers for the matrix's inner steps (single-caller; three tests instead).

## 2. Target shape (the consultant attacks this)

File-local imports and fixtures: the file adds `use a2amx::confine::Plan;` (`main.rs` imports only `confine::{self, ConfineRequest, Host}`). Fixtures and consts:

- `const CREDENTIAL_ENV: [&str; 29]`: the exact list from the base matrix test, moved to file level; the `gh` test's 26 names are the same list minus `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN` (the `gh` test binds `let released = ["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN"];` once and uses it for the not-unset loop, the skip while iterating `CREDENTIAL_ENV` (whose entries after the first three are exactly the 26), and the three `!names.contains(..)` assertions; the 26 count stays a literal).
- `const GRANT_CASES: [(&str, &[&str]); 19]`: the exact table from the matrix test.
- `fn grant_request(name: &str) -> ConfineRequest`: `ConfineRequest { grants: vec![name.into()], ..ConfineRequest::default() }`. Callers add fields by struct update (`no_default_hides: true, ..grant_request("gh")`, `unhide`, `hide`, `write`).
- `fn expect_plan(fixture: &Fixture, request: &ConfineRequest) -> Plan`: `confine::plan(request, Harness::Generic, &fixture.cwd, &fixture.host())`, failing with a panic naming the request and the error. Used by the tests that expect a plan against `fixture.host()`; `grant_symlinked_home_ancestor_is_accepted_after_home_canonicalization` plans against a modified host (`host.home` is a link) and keeps its inline `confine::plan(&grant_request("gh"), Harness::Generic, &fixture.cwd, &host)`. (`tests/confine/harnesses.rs` L8 has a private `plan_for` with another contract; the names differ on purpose, a follow-up that moves fixtures to `main.rs` reconciles them.)
- `fn plan_failure(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> String`: the same call, returns the error text, panics (naming the request) if the plan succeeds, via `.err().expect(..)` (no `Debug` needed on `Plan`). Used by the 8 failing-plan call sites (two each in the first and sixth tests, one each in the toolchain, home, state and whole-directory-hide tests); the `Harness::Claude` case passes its harness; the `plan_with_path` case in `grant_alias_to_path_directory_is_rejected_as_a_symlink` keeps its own `plan_with_path` call and reads `.err()` the same way.
- `const GH_ALIAS_ERROR: &str`: `confinement grant "gh" path ~/.config/gh passes through the symlink`, used by the first test's two cases (each also calls `assert_rejected_as_symlink` for the alias path).
- `fn gh_alias(fixture: &Fixture, target: &Path) -> PathBuf`: creates `<home>/.config`, symlinks `<home>/.config/gh` to `target` and returns the alias path (7 callers: the first and sixth tests twice each, the home, state and PATH alias tests once). Targets are still created by the caller.
- `fn assert_rejected_as_symlink(error: &str, alias: &Path)`: asserts the text contains `passes through the symlink` and the alias path, with the text in the failure message.
- `fn wrapped_argv(plan: Plan) -> Vec<String>`: `plan.with_bwrap(PathBuf::from("bwrap")).wrap(vec!["true".into()])`, expecting success.
- `fn unsets(argv: &[String], name: &str) -> bool`: contains the pair `--unsetenv`, `name`.
- `fn has_bind(argv: &[String], flag: &str, from: &str, to: &str) -> bool`: contains the triple `flag`, `from`, `to`.
- `fn host_ssh_config() -> Option<PathBuf>`: canonical path of `/etc/ssh/ssh_config` if it exists (`const SSH_HOST_CONFIG: &str`).
- `fn create_grant_paths(fixture: &Fixture, entries: &[&str]) -> Vec<PathBuf>`: the base loop body: files for the six file entries (`~/.npmrc`, `~/.pypirc`, `~/.netrc`, `~/.cargo/credentials`, `~/.cargo/credentials.toml`, `~/.cache/huggingface/token`) with parent directories, directories for the others; returns the canonical paths (only the paths test uses the result; the hides and environment tests discard it).

Test layout (names exactly):
- Unchanged names, body on the fixtures: `grant_alias_to_hidden_or_unhidden_path_is_rejected` (two cases keep their own fixtures and the grant-specific message assertion `confinement grant "gh" path ~/.config/gh passes through the symlink`), `grant_symlink_paths_are_rejected_for_toolchain_and_token_grants` (keeps its loop and per-entry message), `grant_symlinked_home_ancestor_is_accepted_after_home_canonicalization`, `grant_alias_to_home_is_rejected_as_a_symlink`, `grant_alias_into_state_is_rejected_as_a_symlink`, `grant_alias_into_install_or_harness_is_rejected_as_a_symlink`, `grant_alias_to_path_directory_is_rejected_as_a_symlink`, `team_file_cargo_token_grant_releases_environment`, `exact_unhide_of_grant_path_stays_writable`, `nested_unhide_inside_grant_stays_readonly_and_protected`, `gh_grant_releases_its_environment_and_notice_names`.
- `new_grants_open_only_existing_paths_and_release_only_their_environment` becomes three tests over `GRANT_CASES`, each creating the grant paths first with `create_grant_paths`: `grant_matrix_opens_only_the_granted_existing_paths` (baseline plan vs granted plan: the added writable paths equal the expected canonical paths, both sorted), `grant_matrix_keeps_unrelated_hides` (`~/.ssh` hidden under every grant; `~/.aws` hidden except under the `aws` grant), `grant_matrix_releases_only_the_granted_environment` (for each `CREDENTIAL_ENV` name: unset in the argv exactly when the grant row's `env` does not contain it, via `grant::lookup`).
- `ssh_grant_unhides_home_ssh_and_stands_in_host_config` becomes `plain_plan_hides_ssh_and_keeps_the_host_config_stand_in` (the plain plan: `~/.ssh` hidden, the stand-in not skipped, the host config not hidden when present) and `ssh_grant_unhides_home_ssh_and_stands_in_host_config` (the loop over `no_default_hides`).
- `ssh_grant_operator_visibility_wins_and_key_hides_remain_supported` becomes `ssh_grant_operator_unhide_and_write_override_the_host_config_hide` (the `unhide` and `write` plans) and `ssh_grant_conflicts_with_hiding_the_whole_directory_but_allows_per_key_hides` (the whole-directory conflict error and the per-key hide). Only the override test keeps the base's early return with `eprintln!("skipping SSH operator override assertions: host config is absent")` when `host_ssh_config()` is `None`: the conflict and per-key hide checks never read `/etc/ssh/ssh_config` (the conflict comes from `check_grant_unhide_conflicts`, `src/confine/builder.rs` L428-438, and the per-key hide is `~/.ssh/id_work`), so that test runs unconditionally. This adds coverage on a host without the file and changes nothing on a host with it. `host_ssh_config` has three callers (the stand-in loop, the plain-plan test and the override test).
- Total: 14 base tests minus three replaced plus seven new = 18.

Behaviour preserved: every assertion and literal (the one declared change: the whole-directory conflict and per-key hide checks also run on a host without `/etc/ssh/ssh_config`). Order of effects per test: fixture, filesystem setup, plan, assertions. The matrix split runs `create_grant_paths` three times, once per test (each test needs the paths to exist); no state is shared between tests.

## 3. Out of scope

`src/`, `tests/confine/main.rs`, sibling confine test files, `tests/common`; Low Cohesion or Code Duplication if any remains (dispositioned on merit with numbers).

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test confine -- --list`: the base names minus the three replaced plus the seven new; no other change; `cargo test --test confine grants_links_and_env` passes with `--nocapture` showing no `skipping` line on this host (the host config exists; a skip is not a pass).
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j92 CAND`: the three Large Methods, the Complex Method and the three Code Duplication findings cleared or named; Low Cohesion dispositioned; none added.
- Full `cargo test` once. Tester mutation check (isolated, scratch snapshot, AGENTS.md bounds; inherited `ulimit -u`, `timeout`, `pgrep -c -x a2amx` guard): `src/confine` (each symlink-rejection class in the alias tests removed one at a time, the `gh`/`ssh` grant env release, the `ssh` unhide bind mode, the stand-in bind, the unrelated-hide lift, `aws` hide, `unhide` of a nested grant path, the writable grant path set) and fixtures (`gh_alias` target, `assert_rejected_as_symlink` text, `unsets` name, `has_bind` flag, `create_grant_paths` file/dir split, `CREDENTIAL_ENV` entries, `GRANT_CASES` rows, `grant_request` name), plus what the spec does not say (the gate skips only the override test). Deleting an entry of `CREDENTIAL_ENV` or a row of `GRANT_CASES` only reduces coverage: classify as unobservable test-data deletion; renaming an entry is killable. A `create_grant_paths` mutant that makes a file entry a directory may survive if the planner accepts a directory there: classify it. The tester first runs `test -e /etc/ssh/ssh_config`: absence is a blocker, not a pass (the gate removal is equivalent on a host with the file). The security path is the confinement planner: a surviving mutant there is reported as a gap needing the owner's approval to stay open.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 761 lines, 14 tests; findings Low Cohesion L1, Code Duplication L136/L160/L243, Large Method L272 (164), L536 (74), L683 (75), Complex Method L612 (cc 10) | file, `base-3j92/findings.tsv` | read, probed |
| `Plan` has no `Debug`; `Host`, `ConfineRequest` do | `src/confine.rs` L88, L164, L171 | read |
| `confine::plan(request, harness, cwd, host)` and `plan_with_path(request, PlanTarget, Option<OsString>)` signatures | `src/confine/builder.rs` L52, L61 | read |
| `Plan::with_bwrap(self, PathBuf) -> Self`, `wrap(&self, Vec<String>) -> Result<Vec<String>>`, `hidden_paths() -> &[PathBuf]`, `skipped_paths()` | `src/confine/wrap.rs` L101, L211, L266, L270 | read |
| the failing-plan block appears 9 times (8 `confine::plan`, 1 `plan_with_path`), found with `rg -c 'Ok\(_\) => panic'`, 7 with the gh alias setup | file | read |
| every use of `with_bwrap` in the file consumes the plan last, after the other plan reads | file | read (matrix, gh, ssh, nested unhide, team) |
| `Fixture` fields `home state runtime cwd empty` and `host()` | `tests/confine/main.rs` L25-69 | read |
| the base tests are not named in docs except historical specs | `rg` | probed |
| `windows(3)` 5 sites, `windows(2)` 6, `with_bwrap` 6 | file | probed by the consultant |
| the conflict and per-key hide checks do not read `/etc/ssh/ssh_config` | `src/confine/builder.rs` L428-438, `src/grant.rs` L64 | read by the consultant |
| `tests/confine/harnesses.rs` L8 defines a private `plan_for` (sibling module, no clash) | file | read by the consultant |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 (the tester's BLOCKED on the "none added" CodeScene bar was adjudicated by the architect without a spec amendment; see the `has_bind` row).

Result: `tests/confine/grants_links_and_env.rs` (761 lines, 14 tests to 18 tests): CodeScene 497 to 490. Cleared: three Large Methods, Complex Method, three Code Duplication, Low Cohesion (8). Added: one `String Heavy Function Arguments` on `has_bind(argv, flag, from, to)` (see below).

Disposition of the added finding, decided on merit: `has_bind` is a three-line predicate over a `bwrap` argument window `[flag, from, to]` with six call sites; the three strings are three different domain values (bind flag, source path, target path), not a bag. Alternatives (a `Bind` struct built at each call, or a `[&str; 3]`) would add a type or noise at six sites to satisfy the rule. A senior would write it as is, so it is recorded for the owner's review, not cleared (same family as the 3j85 and 3j87 cases).

Time: developer about 25 min (spec read to REPORT); tester about 30 min including a full suite run of 840 s and about 776 s of mutation.

Mutants: developer 5 of 5 killed; tester 19 killed in the main pass plus the symlink-class, per-grant environment (all 19 grants) and SSH/AWS unrelated-hide passes, all killed; survivors: `gh_alias` symlink target (unobservable: no assertion reads the target, only the rejection; rerun on the base file also passes) and the first state-alias mutant, mis-targeted by the tester (`state_dir()`), rerun correctly and killed. Architect 1 (`--bind` to `--ro-bind` at `src/confine/wrap.rs` L70): killed by `ssh_grant_unhides_home_ssh_and_stands_in_host_config` and `ssh_grant_operator_unhide_and_write_override_the_host_config_hide`, restored by sha256. No `src/confine` mutant survived.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | `plan_for` called universal but the home-ancestor test plans against a modified host | that test keeps inline `confine::plan(.., &host)` (architect miss) |
| Draft review | consultant | `Plan` import missing from the spec | `use a2amx::confine::Plan;` added (architect miss) |
| Draft review | consultant | the whole-directory and per-key hide checks never read `/etc/ssh/ssh_config`, so only the override test needs the skip gate | split made unconditional for those checks, declared as a change (architect miss) |
| Draft review | consultant | counts wrong (`windows(3)` 5 sites not 7; failing-plan blocks 9 not 10; gh alias setup 7 sites; `plan_failure` 8 sites); `plan_for` name already used in `tests/confine/harnesses.rs`; `GH_ALIAS_ERROR` const; discarded `create_grant_paths` results | corrected, helper named `expect_plan` (architect miss) |
| Tester pass | tester | new `String Heavy Function Arguments` violates the locked "none added" wording | adjudicated on merit, recorded for the owner; no code change |
| Tester pass | tester | first `state` alias mutant targeted the wrong function and survived | tester error, rerun correctly and killed |

Change tags: consts, fixtures and splits: engineering (each removes text repeated 5 to 29 times or gives a long test one behaviour). No cs-driven change.
