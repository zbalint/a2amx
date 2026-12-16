# Spec 3j85: statusline tests become a directory target with daemon_reports, composed_command and cli_modes modules, the wiring and run helpers get one shape each

## 0. Status

LOCKED. Context `a2amx-statusline-tests-3j85-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `1da4ffc`. Test-only, behaviour-preserving.

Scope (may be edited): delete `tests/statusline.rs`; create `tests/statusline/main.rs`, `daemon_reports.rs`, `composed_command.rs`, `cli_modes.rs`.
Does not touch: `src/`, other tests, `docs/` other than this spec.

## 1. Why

`tests/statusline.rs` is 662 lines with 9 CodeScene findings (base `target/scratch/base-3j84`): Primitive Obsession (file), Code Duplication at L79, L107, L126, L137, L174, L188, Excess Number of Function Arguments at L79 and L137 (5 each). The causes are real, not metric noise: the wire-and-extract-command block (`wire_claude_argv`, find `--settings`, parse, read `statusLine.command`) is written out 5 times with a 12-line options literal each; `run_statusline` and `run_agy_statusline` are the same function but for one argument and `env_clear`; `claude_case` and `agy_case` differ in two arguments; `run_statusline_file` repeats the process setup a third time. Three responsibilities share one file: tests that run the CLI against a real daemon, tests of the composed wrapper command, and the CLI output modes without a daemon.

Alternatives rejected: a parameter object for `run_statusline` (the fix is to remove the two bools, not to wrap them); folding the six mode tests into a table (they are named tests of distinct behaviours, AGENTS.md); one `Fixture` struct for the daemon cases (two callers differ in harness and name only).

## 2. Target shape

`tests/statusline.rs` becomes the directory target `tests/statusline/` (`git mv tests/statusline.rs tests/statusline/main.rs`, `#[path = "../common/mod.rs"] mod common;`, precedent `tests/confine/main.rs`). A top-level `tests/foo.rs` cannot hold `mod x;` children (the child would be a second Cargo target).

- `main.rs`: `#![allow(clippy::expect_used, clippy::unwrap_used)]`, `mod common`, `mod cli_modes; mod composed_command; mod daemon_reports;`, and the helpers used by two or more children: `now_unix`, `payload`, `sized_payload` (used by daemon_reports and cli_modes; `payload` is used by all three children and `now_unix` by all three), `recv_frame`, `send_frame`, `spawn_quota_report_server`, `read_first_stdout_byte` (used by composed_command and cli_modes). Imports: main imports only what main's own helpers use; each child adds its own `use` lines (precedent `tests/confine/main.rs` and its children); a child writes `use super::*;` only if it uses something from main (an unused glob fails `-D warnings`).
- `daemon_reports.rs` (the four `#[tokio::test]` functions: `statusline_renders_and_reports_quota`, `agy_statusline_renders_and_reports_quota`, `statusline_report_is_silent_and_works_with_only_session_environment`, `statusline_bounds_input_and_fails_open`) with `agy_payload`, `run_statusline`, `run_statusline_async`, `list_quota`, `wait_quota`, `daemon_case`.
- `composed_command.rs` (four tests: `composed_statusline_preserves_input_and_user_shell_behavior`, `claude_statusline_chain_contract_is_byte_exact`, `composed_statusline_reports_before_user_output_after_handshake`, `composed_statusline_reports_before_slow_user_command_even_when_daemon_hangs`) with `wired_statusline(settings: Value, exe: &Path) -> Value`.
- `cli_modes.rs` (the six `statusline_*` mode tests and `statusline_reports_quota_before_writing_the_line`) with `run_statusline_file` and `assert_statusline_modes`.

Fixture changes (each states what it removes):
1. `wired_statusline(settings: Value, exe: &Path) -> Value`: creates its own `cwd` and `config_dir` `TempDir`s, calls `wire_claude_argv` with `argv: ["claude", "--settings", settings.to_string()]`, `authorize_peers: false`, `role: None`, `channel: false`, finds `--settings`, returns the parsed settings. Call sites: 5 (the first test before and inside its loop, the chain test, the two ordering tests). Each caller then reads `["statusLine"]["command"]` itself (the first test also reads `padding` and `refreshInterval`). Removes five copies of the 12-line options literal. The command does not depend on the `TempDir`s: with inline settings `resolve_status_line` returns before it reads `cwd` and `config_dir` is not read (`src/harness.rs` L574-583, L599-603, L624), so the dirs may drop at return and the first test gets fresh dirs per call.
2. `run_statusline(address, token, input, args: &[&str]) -> Output`: always `common::keep_coverage_env(command.env_clear())` (`tests/common/mod.rs` L239; clearing the environment would otherwise drop `LLVM_PROFILE_FILE` and the `agy` branch of `src/statusline.rs` would leave the coverage report), then `A2AMX_ADDR`/`A2AMX_TOKEN`; `args` carries `--report` and `--harness agy`. It replaces `run_statusline` (5 args), `run_agy_statusline` and the `clear_environment` bool. `run_statusline_async(address, token: String, input: Vec<u8>, args: &'static [&'static str]) -> Output` replaces the two async wrappers. Behaviour change in a test helper to name: the tests that did not clear the environment now do; the command reads only those two variables (`mcp::configuration`, `src/mcp.rs` L149-164). `run_statusline_file` and the L648 test already clear the environment without `keep_coverage_env`; they stay as they are (out of scope, listed in section 6).
3. `daemon_case(harness, name) -> (TempDir, Daemon, Client, String, String, SocketAddr)` replaces `claude_case` and `agy_case` (call sites become `daemon_case(Harness::Claude, "agent-claude")`, `daemon_case(Harness::Agy, "agent-agy")`).
`run_statusline_file` stays (it takes a `File` stdin, `assert_statusline_modes` needs the unreadable case) and keeps its three arguments.

No assertion changes; the 60 `assert*` macros are kept.

## 3. Expected stays and cs check

Expected to clear: the Code Duplication and the two Excess Arguments findings. Primitive Obsession (file level) and any finding still on a fixture shared by exactly two callers stay unless the split clears them; the record says so rather than adding a wrapper. The helper `spawn_quota_report_server` returns a three-tuple (existing, unchanged).

## 4. Acceptance

fmt, clippy `-D warnings`, `git diff --cached --check`, `cargo test --test statusline` (16 listed: 15 own plus the `common` one, name list identical to base apart from the module prefix), full suite, `cs check` on each new file, the staged `codescene-count.sh` scan against `target/scratch/base-3j84` (no finding added). Mutation: break each behaviour the tests pin in `src/statusline.rs` and the wiring in `src/harness.rs` (statusline command, `--report`, 256 KiB limit, quota fields), name the failing test per mutant, in a scratch snapshot, none touching a re-exec path.

## 5. Claims

| Claim | Where | How |
| --- | --- | --- |
| 15 test attributes, 16 listed, 60 `assert` occurrences | `tests/statusline.rs` | probed (`rg -c`, `--list`, `rg \| wc -l`) |
| the wrap-and-extract block appears at L337, L372, L395, L464, L506 | `tests/statusline.rs` | read |
| `wire_claude_argv` writes no file the returned command names; inline settings never read `cwd` or `config_dir` | `src/harness.rs` L574-583, L599-603, L624 | read (consultant) |
| `a2amx statusline` needs only `A2AMX_ADDR` and `A2AMX_TOKEN` | `src/statusline.rs` has no env read; `mcp::configuration` `src/mcp.rs` L149-164 | read, probed |
| `common::keep_coverage_env` exists and takes `&mut Command` | `tests/common/mod.rs` L239, used `tests/hook.rs` L192 | read |
| no other test file uses these helpers | `rg` over `tests/` excluding `statusline.rs`: nothing | probed (architect, consultant) |

## 6. Out of scope

`src/`; `run_statusline_file` and the L648 test keep their `env_clear` without `keep_coverage_env` (a coverage loss that already exists, follow-up); sharing `tests/messaging/harness_wiring.rs` `wire_plain` with these tests (a `common` move).

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/statusline.rs` (662 lines, 9 findings) became `tests/statusline/main.rs` (104 lines), `daemon_reports.rs` (224), `composed_command.rs` (141), `cli_modes.rs` (130); 15 own tests, 16 listed, names identical after the module prefix; 60 `assert` macros before and after. CodeScene 558 to 550: the file's 9 findings cleared, one added (String Heavy Function Arguments on `run_statusline` in `daemon_reports.rs`). Full suite 2162 passed, 0 failed, 3 ignored.

Accepted finding: `run_statusline(address, token, input, args)` takes a token, a byte slice and an argument slice; the strings are the data a subprocess call is made of, and a wrapper type would only move them. Tagged `engineering`; recorded rather than contorted.

Time: developer about 26 min; tester about 10 min of mutation wall (round 1: 609 s with 19 mutants; per-mutant build 5 to 17 s warm, one cold 92 s; the `--wrong` report-flag mutant H1 ran into its 240 s timeout because one test of the target waits on a hung daemon; it was killed by assertion failures before that).

Mutants: tester 19 (S1 to S14, H1 to H5, S9 and S10 corrected after no-op regexes), all killed, no survivor, no base rerun; developer 4 killed; architect 2 killed (`7d` and `5h` label text).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | `env_clear` in the shared runner would drop `LLVM_PROFILE_FILE`, so the `agy` branch would leave the coverage report while every test passes | `keep_coverage_env` named in section 2.2 (architect miss: the draft called it a harmless behaviour change) |
| Draft review | consultant | unstated import rule; "three `without_*` tests" (six mode tests); wrong users of `payload`; the TempDir lifetime claim marked as a probe although a read settles it | folded into the lock |
| Tester pass | tester | first regexes for two mutants were no-ops | rerun with exact mutants, both killed |
| Architect review | architect | `run_statusline` adds one String Heavy Arguments finding | accepted, above |

Change tags: all `engineering`; no `cs-driven` change.
