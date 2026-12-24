# Spec 3j187: split three test files that hold two subjects each

## 0. Status

LOCKED. Scope: `tests/confine/` (`main.rs`, `wrap_and_sockets.rs`, new `wrapper_env.rs`,
`hides_and_finish_order.rs` replaced by new `hidden_paths.rs` and `finish_order.rs`) and
`tests/relay/` (`main.rs`, `config_loading.rs`, new `file_writes.rs`). Does not touch `src/`,
other tests, `AGENTS.md`. Location: main checkout, branch `develop`. Context:
`a2amx-test-module-split-3j187-2026-12-24`.

## 1. Why

CodeScene reports Low Cohesion on these three files. A read of their bodies found two subjects in
each, so a reader looking for one kind of test has to search past the other. `tests/daemon/attach_streams.rs`
was read too and stays whole: every test is about the attach stream.

## 2. Target shape (pure moves: no test renamed, no body changed)

### 2.1 `tests/confine/wrapper_env.rs` (new): which environment variables the wrapper unsets or keeps

From `wrap_and_sockets.rs`: the `CREDENTIAL_ENV` import, the helper `unsets`, and the tests
`wrap_unsets_base_and_container_environment`,
`docker_grant_keeps_docker_host_and_context_and_unsets_the_other_container_names`,
`wrap_unsets_every_credential_environment_variable_by_default`,
`wrap_keeps_requested_credentials_and_never_unsets_harness_environment`,
`plan_sorts_kept_credential_names`, `keep_env_validation_is_closed_and_bounded`,
`notice_lists_credential_environment_variables_and_kept_names`.

`wrap_and_sockets.rs` keeps the namespace, mount and socket tests (the Docker tmpfs test included). The helper `wrap_with_bwrap`,
used by both, moves unchanged to `tests/confine/main.rs` beside the other shared plan helpers.

### 2.2 `hides_and_finish_order.rs` becomes two files

- `hidden_paths.rs` (what is hidden or protected): `HIDE_NAMES_COMMON` and the tests from
  `unhide_removes_default_hidden_paths` through
  `omp_exposes_only_state_omp_on_top_of_mandatory_state_hide`, followed by
  `state_omp_cannot_be_operator_unhidden`, moved from `wrap_and_sockets.rs` (both pin the
  `state/omp` read-only binding; neither is about sockets).
- `finish_order.rs` (order of conflict errors and of plan outputs): `HiddenGitCwd`,
  `hidden_git_cwd` and the remaining tests.

The old file is removed; `main.rs` names the two new modules.

### 2.3 `tests/relay/file_writes.rs` (new): what `write_pairing` and `write_token` write and refuse

From `config_loading.rs`: `write_pairing_writes_workspace_id`,
`write_pairing_rejects_ids_the_provider_rejects`,
`write_token_refuses_wrong_prefix_by_kind_and_a_slack_token_for_discord`,
`write_token_writes_the_right_file_0600_per_provider_and_kind`,
`write_token_app_for_discord_is_an_error`. A test goes by its main assertion: one that writes and then
reloads to check the file, or that checks a load rule together with a write rule, stays in
`config_loading.rs`.

### 2.4 Rules

Attributes, comments and doc comments move with their item. Only `use`, `mod` and the visibility
needed by the move may differ. `cargo fmt` output is accepted.

## 3. Out of scope

Renaming tests; changing assertions or helpers; `attach_streams.rs`; other files; documentation
(the architect updates `docs/` rows that name the moved items).

## 4. Acceptance

1. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
2. `cargo test --test confine -- --list` and `cargo test --test relay -- --list`, before and after,
   hold the same test function names (module prefix removed) with the same counts.
3. Every moved item is byte-identical to its original (compare item text from `git show HEAD:<file>`
   with the new files); no item is lost or duplicated.
4. `cargo test --test confine` and `cargo test --test relay` pass, with no test newly ignored or
   skipped. Full `cargo test` passes (architect).
5. CodeScene: no added finding; record which of the three Low Cohesion findings clear (architect).
   A finding that stays is not a failure: no further change is made to clear it.

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `unsets` in this file has no user among the tests that stay | `rg "unsets\(" tests/confine`: uses at lines 35-132 only (`grants_links_and_env.rs` has its own) | probed |
| `wrap_with_bwrap` is used by tests on both sides | `wrap_and_sockets.rs:19-219` | probed |
| `HiddenGitCwd` and `hidden_git_cwd` are used only below line 320 | `rg`, lines 321-446 | probed |
| `HIDE_NAMES_COMMON` is used only by `default_hide_names_are_the_literal_list_for_each_harness` | `rg`, line 138 | probed |
| `state_omp_cannot_be_operator_unhidden` uses neither helper | `rg`, no use between lines 335 and 371 | probed |
| no script, workflow or config names these files | `rg` over `scripts`, `.semgrep`, `sonar-project.properties`; only `main.rs` `mod` lines and docs | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the new confine module was named for credentials but also holds display, bus and container variables | named `wrapper_env.rs` |
| draft review | consultant (GPT-6) | a `state/omp` binding test would have stayed with the socket tests | moved to `hidden_paths.rs` |
| draft review | consultant (GPT-6) | "everything about loading stays" did not say where a test that writes and reloads goes | rule by main assertion |

Checks: developer item and test-name comparison; tester independent comparison (67 items byte-identical, 287 and 89 tests). Fresh `cargo fmt --check` and clippy clean, `cargo test` with `A2AMX_REQUIRE_NODE=1` 2376 passed, 0 failed, 3 ignored. No mutation pass: test items moved unchanged. CodeScene 203 to 200 (three Low Cohesion findings cleared, none added). Change tag: `engineering`.
