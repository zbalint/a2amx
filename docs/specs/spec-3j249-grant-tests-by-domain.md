# Spec 3j249: split the runtime grant tests by domain

## 0. Status

LOCKED. Scope: `tests/confine/grants_runtime.rs` (removed), `tests/confine/main.rs` (its `mod`
lines), and the new files `tests/confine/grants_docker.rs`, `tests/confine/grants_credentials.rs`,
`tests/confine/grants_caches.rs`; and, edited by the architect only, the two rows of
`docs/verification-debt.md` that name the old file. Does not touch: production code, other test files, other `docs/`,
`AGENTS.md`. Main checkout, branch `develop`. Context `a2amx-cs-e155-3j249`. Public test seam:
the tests themselves; no test changes behavior.

## 1. Why

`grants_runtime.rs` (604 lines) holds three independent families, told apart only by test name:
the Docker grant, the GitHub and Git credential grants, and the build-tool and model caches
(a cache family's token grant stays with it: each test compares broad and token-only access). A reader looking
for one of them has to read past the others.

## 2. The move

Move every item, byte for byte, to the file of its family; each file starts with `use super::*;`
and holds nothing else new. `main.rs` replaces `mod grants_runtime;` with the three `mod` lines in
alphabetical order among the existing ones (all three sort before `grants_links_and_env`). Test order inside a file follows the old file.

| File | Items |
| --- | --- |
| `grants_docker.rs` | `restricted_plan_unsets_the_docker_and_container_host_variables`, the three `docker_grant_*` tests |
| `grants_credentials.rs` | `assert_lifted_writable`, `gh_config_dir`, the two `credential_grant*` tests, `exact_write_lifts_a_granted_credential_path`, `gh_grant_opens_only_its_paths_and_conflicts_with_exact_hides`, `git_credentials_grant_lifts_both_files_only`, `granted_paths_may_be_missing_without_becoming_unresolved` |
| `grants_caches.rs` | the two `cargo*` tests, the four `cache_grant_*` tests, `huggingface_token_grant_opens_only_the_token`, `missing_node_grant_path_is_skipped_after_preflight_without_creation` |

A `use` that the old file relied on through `super::*` needs no change. If an item does not fit
its file without an edit, report it.

## 3. Out of scope

Editing, renaming or merging any test; helpers in `main.rs`. In `docs/verification-debt.md` the
architect changes only the file names: the Docker row to `grants_docker.rs`, the skipped-path row
to `grants_credentials.rs`.

## 4. Acceptance

1. `cargo test --test confine -- --list`, captured before any edit and after: with the module
   prefix `grants_runtime::` and the three new ones removed and the lines sorted, the two lists are
   equal (18 tests in the moved files).
2. `cargo test --test confine`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`
   pass. The architect's full suite runs in the pre-push gate.
3. Bodies are compared in order against `HEAD:tests/confine/grants_runtime.rs`: lines 3-99 are
   `grants_docker.rs`; lines 100-209 followed by 481-604 are `grants_credentials.rs`; lines 210-480
   are `grants_caches.rs`. Only the `use super::*;` line and blank lines at the joins differ.
4. Architect: `scripts/codescene-count.sh scan --out A HEAD` and `scan --out B --index`, then
   `compare A B`. If a new file has a finding, record it and keep the split only if the files are
   still easier to read; do not rearrange to clear it.

## 5. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| `assert_lifted_writable` and `gh_config_dir` are used only by credential and git tests | search of `tests/` | read |
| Among code, scripts and workflows only `tests/confine/main.rs` names the module; `docs/verification-debt.md` names the file twice | search | read |
| 18 tests (4 Docker, 6 credential, 8 cache) and two helpers used only by credential tests | `grants_runtime.rs` | read (consultant) |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium), one model slot; tester OMP, openai-codex/gpt-6.1-terra.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the debt ledger names `grants_runtime.rs`; the draft said it named an older file (the architect's search had replaced the match in its output) | rows added to scope and retargeted |
| Draft review | consultant | sorted-line comparison would pass swapped bodies or a misplaced item | §4.3 compares ordered line ranges |

Implementation, tester pass and architect review: no problems found. 288 confine tests pass with bubblewrap
required; CodeScene 99 to 98, no new finding (E155 is gone).

## Amendment 1 (2026-12-31): §4.4 wording

The sentence in §4.4 that allowed keeping the split with a finding on a new file is withdrawn: a change may
introduce no CodeScene finding. A split that introduces one is redesigned or not done. The implemented split
introduced none.
