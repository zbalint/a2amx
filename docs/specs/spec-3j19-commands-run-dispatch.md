# Spec 3j19: `commands::run` dispatches in steps, one function per command group

## 0. Status

DRAFT (pre-lock consultant review pending). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j19-2026-12-07`. Developer plan file: `target/scratch/3j19/plan.md`.
Developer: junior (a restructuring of one dispatch function; no behaviour change; the CLI suites pin it).

**Scope (may be edited):** `src/commands.rs` only.
**Does not touch:** every `src/commands/*.rs` handler, `src/cli.rs`, `src/main.rs`, every test, `AGENTS.md` (the `commands` row already says "dispatch over the parsed CLI"; no responsibility moves), `docs/`, `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seam: the `a2amx` binary through the existing CLI suites; no function in `src/commands.rs` is public except `run`.

## 1. Why

Owner goal (standing): zero CodeScene findings. `commands::run` (`src/commands.rs:37`) is 186 lines with Complex Method (cc = 10) and Large Method: it answers the commands that need no a2amx home, loads the client settings, then dispatches 20 commands, three of them through a nested action match. A senior developer would read it as three steps and name them: the home-less commands, the nested action dispatchers (gateway, daemon, team), and the two commands with a body of their own (`confine suggest`, `config show`). The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `run` returns early with `ExitCode::SUCCESS` for `mcp`, `hook`, `statusline`, `omp-bridge`, `confine list` and `confine suggest` before `resolve_home` runs; every other command resolves the home and loads the client settings first. | `src/commands.rs:39-98` | read |
| Four handlers return `anyhow::Result<ExitCode>` themselves and are returned from `run` directly: `run_gateway_stop`, `run_gateway_status`, `run_daemon_status`, `run_team_status`. Every other handler returns `anyhow::Result<()>` and `run` ends with `result.map(\|_\| ExitCode::SUCCESS)`. | `src/commands.rs:102-103,144,154,221` | read |
| `src/commands/*.rs` handlers are `pub(super)` and are used only by `run`. `run_confine_show` is the one `confine` command that needs a home. | `src/commands/` | read |
| The architect's probe of the target shape (section 3, written to the scratchpad, nothing in the tree) scores 10.00 with no warn over `cs check --file-name commands.rs`. | stdin probe | probed |
| `tests/` covers `confine suggest`, `config show` (including the `A2AMX_OWNER_AWAY_SECS` errors), the gateway, daemon and team subcommands through the binary. | `tests/` | the developer lists the suites that exercise each of the 20 arms before editing and reports any arm no test reaches |

The architect re-checks every row at lock time.

## 3. Target shape

Add `use std::process::ExitCode;` and:

```rust
type Outcome = anyhow::Result<ExitCode>;

fn succeeded(result: anyhow::Result<()>) -> Outcome {
    result.map(|()| ExitCode::SUCCESS)
}

pub async fn run(cli: Cli) -> Outcome
```

1. `run` : first `if let Some(outcome) = run_without_home(&cli.command).await { return outcome; }`, then `resolve_home(cli.home)?`, the client overrides and the `load_client` on a blocking thread (the overrides cloned once for the load; the original is passed to `run_config_show`), the `AttachOptions`, then one `match cli.command` with one arm per command; the nested ones call `run_gateway_action`, `run_daemon_action`, `run_team_action`; every `()` handler is wrapped with `succeeded(...)`; the `unreachable!` arm for the commands `run_without_home` answered stays, with its text naming `run_without_home`.
2. `async fn run_without_home(command: &Command) -> Option<Outcome>`: `mcp`, `hook`, `statusline`, `omp-bridge`, `confine list` and `confine suggest` (calls `run_confine_suggest(dir.clone())`); `_ => return None`. Each arm yields the handler's `anyhow::Result<()>`; the function ends `Some(succeeded(result))`.
3. `async fn run_confine_suggest(dir: Option<PathBuf>) -> anyhow::Result<()>`: the body that is inline today (current dir default, `HOME`, the blocking metadata check with the two messages, `auto_grants_for`, `render`), unchanged.
4. `async fn run_config_show(home: PathBuf, client_overrides: ClientOverrides) -> anyhow::Result<()>`: the body that is inline today (the `A2AMX_OWNER_AWAY_SECS` parse with its two error messages, the three `show_*` calls on a blocking thread), unchanged. Its order relative to the client-settings load is unchanged: the load happens in `run` first.
5. `run_gateway_action(home, action) -> Outcome`, `run_daemon_action(home, action) -> Outcome`, `run_team_action(home, attach_options, action) -> Outcome`: the nested matches moved whole; the four `ExitCode` handlers are returned as they are, the others wrapped with `succeeded`. `run_daemon_action` keeps the foreground/background choice.
6. No handler, error message, check order or exit code changes. `type Outcome` and `succeeded` are the only new names besides the five functions; no other type, trait or parameter object.

## 4. Pins

No new pins: no behaviour changes and the CLI suites reach the arms. The developer reports which suite reaches each arm (section 2, last row); an arm no test reaches is named in the REPORT and the architect decides whether a pin is added.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j19-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Mutants, each to be killed by an existing test (run the focused suite named in the REPORT, then the killing suite): (1) `run_without_home` returns `None` for `confine suggest` (the command then needs a home); (2) `run_gateway_status` result wrapped with `succeeded` instead of returned (exit code lost) or the daemon status one; (3) two arms' arguments swapped in `run_team_action` (`dry_run` and `yes`); (4) `run_config_show` skips the `A2AMX_OWNER_AWAY_SECS` parse error context; (5) the client-settings load moved after the `match`; (6) `run_daemon_action` ignoring `foreground`. Also what the spec does not say: an arm no test reaches survives and is classified. Compare survivors with HEAD where unsure.

## 6. Order of work and acceptance

1. `cargo test --no-fail-fast` is the baseline the developer records for the focused CLI suites (`cargo test --test <names>`, as found in section 2). Then the edit.
2. Same focused suites, `cargo test --no-fail-fast` (alone), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands.rs`: expected 10.00, no warn.
4. `git status --short` shows only `src/commands.rs`; scratch deleted.

## 7. Out of scope

`commands/launch.rs` and `commands/daemon.rs` findings (their own specs), changing a handler's return type to avoid `succeeded` (a signature change across `src/commands/*.rs`; rejected here as wider than the finding), any rename.
