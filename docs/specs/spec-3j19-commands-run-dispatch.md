# Spec 3j19: `commands::run` dispatches in steps, one function per command group

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendment 1; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j19-2026-12-07`. Developer plan file: `target/scratch/3j19/plan.md`.
Developer: junior (a restructuring of one dispatch function; no behaviour change; the CLI suites pin it).

**Scope (may be edited):** `src/commands.rs`, `src/commands/grants.rs` (receives `run_confine_suggest`), new `src/commands/config.rs` (`run_config_show`), `tests/daemon_cli/daemon_lifecycle.rs` (three pins, section 4), and the `commands` row of the module table in `AGENTS.md` (one clause: `config` holds `config show`).
**Does not touch:** every other `src/commands/*.rs`, `src/cli.rs`, `src/main.rs`, any other test, `docs/`, `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seam: the `a2amx` binary through the CLI suites (`tests/daemon_cli/`, `tests/suggest.rs`, `tests/team/` and the others in section 2); no function in `src/commands.rs` is public except `run`.

## 1. Why

Owner goal (standing): zero CodeScene findings. `commands::run` (`src/commands.rs:37`) is 186 lines with Complex Method (cc = 10) and Large Method: it answers the commands that need no a2amx home, loads the client settings, then dispatches 14 commands (three through a nested action match) after answering six before the home. A senior developer would read it as three steps and name them: the home-less commands, the nested action dispatchers (gateway, daemon, team), and the two commands with a body of their own (`confine suggest`, `config show`), which are handlers and belong in `src/commands/` with the others (the consultant's point: `commands.rs` is dispatch, one file per responsibility). The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `run` returns early with `ExitCode::SUCCESS` for `mcp`, `hook`, `statusline`, `omp-bridge`, `confine list` and `confine suggest` before `resolve_home` runs; every other command resolves the home and loads the client settings first. | `src/commands.rs:39-98` | read |
| Four handlers return `anyhow::Result<ExitCode>` themselves and are returned from `run` directly: `run_gateway_stop`, `run_gateway_status`, `run_daemon_status`, `run_team_status`. Every other handler returns `anyhow::Result<()>` and `run` ends with `result.map(\|_\| ExitCode::SUCCESS)`. | `src/commands.rs:102-103,144,154,221` | read |
| `src/commands/*.rs` handlers are `pub(super)` and are used only by `run`. `run_confine_show` is the one `confine` command that needs a home. | `src/commands/` | read |
| The architect's probe of the target shape (section 3, written to the scratchpad, nothing in the tree) scores 10.00 with no warn over `cs check --file-name commands.rs`. | stdin probe | probed |
| `tests/` reaches the six home-less commands and the 14 others through the binary (file-level grep by the consultant), and pins the `confine suggest` error (`tests/suggest.rs:319`). It does NOT pin the `A2AMX_OWNER_AWAY_SECS` errors of `config show` (no test contains "must be an integer" or "cannot read A2AMX_OWNER_AWAY_SECS"; only the success paths `config_show_is_read_only_on_fresh_root` and `config_show_reads_owner_away_environment` exist), nor the client overrides reaching `config show`. | `tests/`, Grep | probed (consultant); the developer lists the suite for each arm before editing and reports an arm no test reaches |
| `run_gateway_stop` always returns `ExitCode::SUCCESS`; the non-success exit code is in `run_gateway_status` (`gateway.rs`). | `src/commands/gateway.rs:100-120` | read (consultant) |

The architect re-checks every row at lock time.

## 3. Target shape

Add `use std::process::ExitCode;` and (no type alias: `anyhow::Result<ExitCode>` is short):

```rust
fn succeeded(result: anyhow::Result<()>) -> anyhow::Result<ExitCode> {
    result.map(|()| ExitCode::SUCCESS)
}

pub async fn run(cli: Cli) -> anyhow::Result<ExitCode>
```

Every `Outcome` below reads `anyhow::Result<ExitCode>`.

1. `run` : first `if let Some(outcome) = run_without_home(&cli.command).await { return outcome; }`, then `resolve_home(cli.home)?`, the client overrides and the `load_client` on a blocking thread (the overrides cloned once for the load; the original is passed to `run_config_show`), the `AttachOptions`, then one `match cli.command` with one arm per command; the nested ones call `run_gateway_action`, `run_daemon_action`, `run_team_action`; every `()` handler is wrapped with `succeeded(...)`; the `unreachable!` arm for the commands `run_without_home` answered stays, with its text naming `run_without_home`.
2. `async fn run_without_home(command: &Command) -> Option<Outcome>`: `mcp`, `hook`, `statusline`, `omp-bridge`, `confine list` and `confine suggest` (calls `run_confine_suggest(dir.clone())`); `_ => return None`. Each arm yields the handler's `anyhow::Result<()>`; the function ends `Some(succeeded(result))`.
3. `pub(super) async fn run_confine_suggest(dir: Option<PathBuf>) -> anyhow::Result<()>` in `src/commands/grants.rs` (beside `auto_grants_for`, which it calls; `commands.rs` imports it with the others): the body that is inline today (current dir default, `HOME`, the blocking metadata check with the two messages, `auto_grants_for`, `render`), unchanged.
4. `pub(super) async fn run_config_show(home: PathBuf, client_overrides: ClientOverrides) -> anyhow::Result<()>` in new `src/commands/config.rs` (`mod config;` beside the others): the body that is inline today (the `A2AMX_OWNER_AWAY_SECS` parse with its two error messages, the three `show_*` calls on a blocking thread), unchanged. Its order relative to the client-settings load is unchanged: the load happens in `run` first.
5. `run_gateway_action(home, action) -> Outcome`, `run_daemon_action(home, action) -> Outcome`, `run_team_action(home, attach_options, action) -> Outcome`: the nested matches moved whole; the four `ExitCode` handlers are returned as they are, the others wrapped with `succeeded`. `run_daemon_action` keeps the foreground/background choice.
6. No handler, error message, check order or exit code changes. `type Outcome` and `succeeded` are the only new names besides the five functions; no other type, trait or parameter object.

## 4. Pins

The refactor changes no behaviour, but two behaviours of the moved `config show` body have no test, so three pins are written first, in `tests/daemon_cli/daemon_lifecycle.rs` beside the two existing `config_show_*` tests, and shown PASSING at HEAD (they pin existing behaviour; the developer shows each failing under a one-line mutant of the message or the argument, restored by checksum): (1) `config show` with `A2AMX_OWNER_AWAY_SECS=abc` exits non-zero and stderr names `A2AMX_OWNER_AWAY_SECS must be an integer`; (2) with a non-UTF-8 value (`OsStr::from_bytes(b"\xff")`) it exits non-zero and stderr contains `cannot read A2AMX_OWNER_AWAY_SECS`; (3) `a2amx --prefix <value> config show` shows the line `prefix = "<value>"  (override)` (amendment 1: the source label for a command-line override is `override`, from `source_label`, not `flag`). The developer also lists the suite for each of the 20 arms (section 2) and reports an arm no test reaches.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j19-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Mutants, each to be killed by an existing test (run the focused suite named in the REPORT, then the killing suite): (1) `run_without_home` returns `None` for `confine suggest` (the command then needs a home); (1b) `run_without_home` widened so `confine show` is answered without a home; (2) `run_gateway_status` result wrapped with `succeeded` instead of returned (exit code lost), or the daemon or team status one (not `run_gateway_stop`: it always returns success, so that mutant is equivalent); (3) two arms' arguments swapped in `run_team_action` (`dry_run` and `yes`); (4) `run_config_show` skips the `A2AMX_OWNER_AWAY_SECS` parse error context (killed only by the new pin); (4b) `run_config_show` gets default client overrides instead of the real ones (killed only by the new pin 3); (5) the client-settings load moved after the `match`; (6) `run_daemon_action` ignoring `foreground`. Also what the spec does not say: an arm no test reaches survives and is classified. Compare survivors with HEAD where unsure.

## 6. Order of work and acceptance

1. `cargo test --no-fail-fast` is the baseline the developer records for the focused CLI suites (`cargo test --test <names>`, as found in section 2). Then the edit.
2. Same focused suites, `cargo test --no-fail-fast` (alone), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands.rs`: expected 10.00, no warn.
4. `git status --short` shows only the five paths of section 0 (`AGENTS.md`, `src/commands.rs`, `src/commands/grants.rs`, new `src/commands/config.rs`, `tests/daemon_cli/daemon_lifecycle.rs`); scratch deleted.

The unreachable-arm message text is unobservable (equivalent) and is not mutated.

## 7. Out of scope

`commands/launch.rs` and `commands/daemon.rs` findings (their own specs), changing a handler's return type to avoid `succeeded` (a signature change across `src/commands/*.rs`; rejected here as wider than the finding; the alternative of wrapping once at the end, keeping early returns inside the match, scores 10.00 too but keeps two exit paths), any rename.

## 8. Review record (pre-lock)

Consultant findings: F1 drop `type Outcome` (accepted); F2 the two inline handler bodies belong in `src/commands/` (accepted: `grants.rs`, new `config.rs`, AGENTS.md row); F3 the five functions are real responsibilities, `succeeded` acceptable; F4 (high, a false claim) the `config show` error messages have no test (accepted: three pins, section 4); the stop-is-equivalent fact, the nit on "20 commands" (14 after the load, 6 before), mutants (1b) and (4b) added. The borrow of `cli.command` before the partial move compiles by the consultant's reading; the developer's build is the proof.

Amendment 1 (architect, after the developer's BLOCKED): section 4 pin 3 named the label `(flag)`; `source_label` prints `(override)` for a command-line override. The label is corrected; nothing else changes. The same mistake in the spec text (naming a literal I had told the developer to read) is recorded in the review record.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 (amendment 1).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | F4 (high): the draft claimed the `A2AMX_OWNER_AWAY_SECS` errors of `config show` are tested; they are not | three pins added first; the claim row corrected | engineering |
| Draft review | consultant | F2: the two inline handler bodies belong in `src/commands/`, not in the dispatch file | moved to `grants.rs` and new `config.rs`; AGENTS.md row | engineering |
| Draft review | consultant | `type Outcome` hides nothing; stop-wrapped mutant is equivalent; "20 commands" is 14 plus 6 | alias dropped, mutant replaced, wording fixed | engineering |
| Implementation | developer | BLOCKED: pin 3 named the label `(flag)`, the real label is `(override)` (architect's spec error: a literal the spec told the developer to read) | amendment 1 | engineering |
| Implementation | developer | Missing blank lines between the new functions and in the test file (rustfmt does not add them), two now-redundant clones in `config.rs` | architect fixed directly before the tester pass | engineering |
| Tester pass | tester | Section 6.4 said only `src/commands.rs` changes; contradicts section 0 | corrected to the five paths | engineering |
| Tester pass | tester | Mutants 2 and 5 of section 5 do not compile as written; the observable forms were killed (5 only by the attach-prefix test, not the invalid-client test) | recorded here | engineering |
| Tester pass | tester | M6 (`foreground` ignored) is not isolated: the re-exec recursion leaked about 1,750 processes and removed the target binary; the tester cleaned up and rebuilt | gap row in `docs/verification-debt.md`; the tester stored a hazard memory | engineering |
| Tester pass | tester | `confine suggest` body drops `dir.clone()` (the function owns the path), not declared "unchanged" | accepted: a redundant clone on an owned value, the same change as the two in `config.rs` | engineering |

Result: text pass clean (20 top-level and all nested arms exactly once, handler calls identical in arguments and order, load order preserved); nine mutants, no reachable-arm survivor besides the M6 gap. cs: `commands.rs` 8.99 to 10.00, `config.rs` 10.00; `grants.rs` 9.68 unchanged (its Excess Number of Function Arguments at `:77` is older and is the next target); the test file is unchanged at 9.38. The change is `engineering`: the dispatch file only dispatches and each handler lives in its file. Fresh checks by the architect: `cargo test --no-fail-fast` 1955 passed, 3 ignored, clippy and fmt clean; whole tree 806 to 804.
