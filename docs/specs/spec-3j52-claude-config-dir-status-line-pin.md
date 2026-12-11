# Spec 3j52: a launch test pins where the Claude global status line is read from

## 0. Status

LOCKED (committed 58bfe74 before its consultant review; amended by this commit after it). Context id `a2amx-excess-args-3j51-2026-12-11` (continues spec 3j51, whose O1 survivor this closes).
Base: the commit that holds this spec. Scope (edit): `tests/attach_cli/attach_session.rs` only, one new test. Does not touch any
`src/` file, any other test, `docs/`, `AGENTS.md`, `Cargo.toml`. Test-only: no behaviour or seam changes.

## 1. Why

Spec 3j51's tester mutant O1 (`src/commands/launch.rs`, `wire_claude`: `config_dir: &wire_cwd` instead of
`&wire_config_dir`) survived the full suite. The launch path computes `wire_config_dir` from `CLAUDE_CONFIG_DIR`, else
`$HOME/.claude`, and `resolve_status_line` (`src/harness.rs:569`) reads `<config_dir>/settings.json` last, so no launch-path
test observes it; only the `harness_wiring.rs` unit test does, at the function level. Majel (m_12626) asked for a focused,
behaviour-preserving test that closes it without widening the refactor.

## 2. The test

Add one `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]` in `tests/attach_cli/attach_session.rs`, next to
`claude_new_wires_mcp_and_optional_peer_authorization`, named
`claude_new_chains_the_status_line_from_the_claude_config_dir`. Shape (same capture technique as that test):

1. `common::start_daemon()` for `dir`; create `dir/cfg` with a `settings.json` holding
   `{"statusLine":{"type":"command","command":"echo cfg-dir-status-line"}}`, and an empty `dir/work` directory.
2. Run the binary directly with `std::process::Command` (not `run_binary`, which cannot set a working directory), args
   `cli_args(dir.path(), ["new","--detach","--harness","claude","--no-channel","--","sh","-c", <the printf capture script>, "sh"])`,
   `current_dir(dir/work)`, `CLAUDE_CONFIG_DIR=dir/cfg`, `HOME=dir/home` (a directory the test creates empty, so the test reads
   nothing from the real home), `OUT` = the capture file, stdin null. Assert exit code 0. Use `Command` and `Stdio` as
   `main.rs` makes them visible to `attach_session.rs`, or their full paths; do not edit `main.rs`. The working directory is
   needed, not decoration: `resolve_status_line` reads `cwd/.claude/settings.local.json` and `settings.json` before
   `config_dir`, and a developer's untracked checkout `.claude/settings.local.json` could carry a status line.
3. `wait_for_file(.., 8)`; as in the neighbour test, line index 6 is `--settings` and line 7 parses as JSON;
   `settings["statusLine"]["command"]` (read as a string, not with `unwrap_or_default`) contains both `statusline --report`
   (the chain) and `cfg-dir-status-line` (the user's command from `config_dir`).

No helper, no change to `tests/attach_cli/main.rs`. The working directory and `HOME` make the test independent of the
checkout's `.claude/` and of the machine's real settings.

## 3. Order of effects

The test only starts the test daemon and one detached session in a temporary root; a failing assertion leaves the temporary
directory to the harness cleanup like its neighbours. No filesystem write outside `dir`.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `wire_claude` reads `CLAUDE_CONFIG_DIR` in the client process, so the env var set on the spawned `a2amx new` reaches it | read, `src/commands/launch.rs:291-294` |
| `Wiring.cwd` is `std::env::current_dir()` of the client | read, `src/commands/launch.rs:193,218` |
| with no user `--settings` and no project statusLine, `resolve_status_line` falls back to `<config_dir>/settings.json` | read, `src/harness.rs:569-591` |
| the capture script prints one argument per line, 8 lines with default `--authorize-peers`, `--no-channel` | read, `attach_session.rs:249-300` |

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass; `git diff --check` clean.
2. `git diff --stat` names only `tests/attach_cli/attach_session.rs`; existing test bodies unchanged.
3. Mutation pass M1 to M4b (tester, scratch snapshot, bounded as in AGENTS.md, narrow-then-full per spec 3j51 Amendment 1; the new test is the named killer; each mutant marked not isolated from `exe`/`current_exe` only if it touches them, none here):
   - M1 `wire_claude` passes `config_dir: &wire_cwd` (the 3j51 O1): must be KILLED by the new test.
   - M2 `wire_config_dir` ignores `CLAUDE_CONFIG_DIR` (always `$HOME/.claude`): KILLED.
   - M3 `wire_config_dir` is always empty: KILLED.
   - M4a delete `settings["statusLine"] = status_line;` (`src/harness.rs`, in `claude_argv`): KILLED (the string read fails on null).
   - M4b in `build_status_line` return `status_line.clone()` unchained instead of the `chained_command` object: KILLED by the
     `statusline --report` half of the assertion (also by `tests/statusline.rs:412` at function level).
   Also report whether the test passes when run alone and twice in a row.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer Antigravity CLI Gemini 4 Hydrogen (Medium); tester openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0 (one amendment after the consultant review, before implementation).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| process | architect | the spec was committed as locked before its consultant pre-lock review | review run at once, spec amended (ef522f0); recorded as an architect slip |
| draft review | consultant | M4 "delete the chaining" was ambiguous and one reading (`build_status_line` returns the user command unchained) would have survived because the command still contains the marker | split into M4a and M4b; the assertion also requires `statusline --report` |
| draft review | consultant | "the argument after `--settings`" was loose; the cwd isolation reason and the `HOME` directory creation were unstated | line indices 6 and 7 as in the neighbour test, reasons added |
| architect review | architect | fresh CodeScene compare: one added key, file-level Low Cohesion on `tests/attach_cli/attach_session.rs` (the new test tips the file over); against the 3j51 baseline the series total is 803 to 801 | not contorted (moving the test to another file only to clear it would not read better); recorded as candidate 18 in `docs/cs-false-positive-candidates.md`, owner pending (tag: the test itself is `engineering`; the finding is accepted debt pending the owner) |

Mutants M1 (the 3j51 O1), M2, M3, M4a, M4b: all KILLED by the new test; the tester's own mutant removing `current_dir(work)` was killed too, and the test passes with a status line in the checkout's `.claude/settings.local.json` and twice in a row. No survivors; the 3j51 O1 gap is closed. Developer's red check with O1 failed at `attach_session.rs:386`. Fresh checks: `cargo fmt --check`, `git diff --check`, clippy `-D warnings` clean; full `cargo test` 2,056 passed, 0 failed.
