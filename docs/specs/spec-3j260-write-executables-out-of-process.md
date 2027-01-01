# Spec 3j260: tests write their executables out of process

## 0. Status

LOCKED.

**Scope.** Test code only: add `tests/common/exec.rs`; edit `tests/common/mod.rs` and, under
`tests/`, the files that write a file and then run it (list in section 3), plus the import lines
anywhere under `tests/` that `-D warnings` forces. Does not touch: `src/`,
`docs/`, `CHANGELOG.md`, `AGENTS.md`, any assertion, any test name. Main checkout, branch
`develop`, context `a2amx-i35-etxtbsy`. Public test seam: none (test support code).

## 1. Why

`preflight_env_refuses_an_env_without_the_flags` failed once in a full run, at the line that probes
a freshly written `exit 0` script, in a run that took 3.6 s (so not the 5 s probe timeout). Linux
refuses to execute a file that any process holds open for writing (`ETXTBSY`). A test that writes a
script with `std::fs::write` holds such a descriptor for a moment; a fork on another test thread
copies it, and the copy lives until that child execs. A throwaway probe with 16 writing threads and
16 forking threads got `ETXTBSY` on 953 of 4,000 runs when the writer was in process and 0 of 4,000
when a child process wrote the file.

Rejected: retrying the spawn (`retry_on_cannot_run` does this for three tests; it hides the cause,
needs a retry at every call, and cannot reach spawns made inside the daemon) and serialising the
tests (slower, and any new test can miss the lock).

## 2. `tests/common/exec.rs` (new)

```rust
/// Writes a file that a test will execute, without this process ever holding a writable
/// descriptor for it: a fork on another test thread would copy the descriptor, and running the
/// file would then fail with "text file busy".
pub fn write_executable(path: &Path, contents: impl AsRef<[u8]>, mode: u32)
```

It runs `/bin/sh -c 'exec /bin/cat > "$1"' sh PATH` with piped stdin (absolute paths: some tests
change `PATH`; the path is a separate argument), writes `contents`, closes the pipe, waits for the
child even when the write failed, panics with the path on any failure, then sets `mode` with `std::fs::set_permissions`
(changing the mode opens nothing for writing). It truncates an existing file, as `std::fs::write`
does, keeping the file in place (some `agy_plugin.rs` sites rewrite an existing binary).
`tests/common/mod.rs` declares `pub mod exec;`. A test target without `mod common` includes
the file with `#[path = "common/exec.rs"] mod exec;` (or `"../common/exec.rs"`).

## 3. Call sites

Every place under `tests/` that creates file content and makes it executable uses the helper, with
the same content and the same mode as today:

- `agy_plugin.rs` (every stub and fake binary)
- `codescene_count/main.rs` (the copied script, whose content it reads first, and `write_fake_cs`)
- `codex/main.rs`, `codex/app_server_launch.rs`, `codex/confined_socket.rs`
- `confine/main.rs`: its local `write_executable` is replaced (mode 0o755), and its callers pass
  the mode or keep a local two-argument wrapper that does (`confine/notices_and_preflight.rs`,
  `confine/bwrap_probe_messages.rs`)
- `daemon/session_creation/launch.rs`, `daemon_cli/screen.rs`, `daemon_cli/kill_and_down.rs`
- `explain/cli.rs`, `omp_wiring.rs`, `team/lifecycle/up.rs`, `quota/omp_usage_daemon.rs` (and the
  import in `quota/main.rs` that then has no user)
- any other such site the developer finds; report it

Directory permission changes, and mode changes on files that are never executed, stay as they are (`confine/plan_basics.rs`, `confine/harnesses/setup.rs`, `layout.rs` and
`relay/startup_failures.rs` change only directory modes).
`confine/bwrap_probe_messages.rs` loses `retry_on_cannot_run` and its comment; its three callers
call the probe directly and unwrap the error as the helper did (`expect_err`).

## 4. Out of scope

`src/` (its tests write no executables), splitting or renaming tests, any other flaky-test cause,
`tests/common` refactors.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass, with the
   same test count as before (developer reports both).
2. `rg -n 'set_mode\(0o7|from_mode\(0o7' tests` lists only directory permissions and files that
   are never executed; the report says which is which.
3. `rg -n 'retry_on_cannot_run' tests` matches nothing.
4. Architect, after staging: `scripts/codescene-count.sh scan` of `HEAD` and `--index`, then
   `compare`: nothing added.
5. Tester: for each converted site, content and mode are unchanged against `HEAD`; no assertion
   changed; a repeat of the race probe in Rust using the new helper and `std::fs::write` side by
   side in a scratch crate or scratch test, with counts.

## 6. Claims about existing code

| claim | file:line | how |
| --- | --- | --- |
| The failing assertion probes a script written by `std::fs::write` | `tests/confine/notices_and_preflight.rs:401-402`, `tests/confine/main.rs:77-94` | read |
| The sibling tests already name this cause | `tests/confine/bwrap_probe_messages.rs:9-21` | read |
| `codescene_count`, `agy_plugin` and `layout` do not include `tests/common` | their crate roots | grep |
| `layout.rs` changes only a directory's mode | `tests/layout.rs:80` | read |
| `tests/common/mod.rs` already allows dead code | `tests/common/mod.rs:3-4` | read |
| That the observed failure was `ETXTBSY` | the error text was not captured | inferred |
| The in-process write races with forks and the child write does not | throwaway Python probe | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash, with an advisor model not shown to the tester.

BLOCKED/amend cycles: 0. All changes are tagged `engineering`.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | `tests/quota/main.rs` would keep an unused import and fail `-D warnings`; not in scope | added to scope before lock |
| draft review | consultant | two `confine` files listed for conversion only change directory modes | removed from the list |
| draft review | consultant | the helper needed fixed tool paths (some tests change `PATH`) and a wait even when the stdin write fails | specified |

Tester and architect found no defect. The tester reproduced the race in Rust: 269 of 4,000 runs
failed with an in-process write, 0 of 4,000 with the helper. That the one observed failure was this
race remains inferred: its error text was not captured. The developer's count of 2,444 tests missed
the two lines the `statusline_order` harness prints in another format; the count is 2,446, unchanged.
Helper mutants: wrong bytes, dropped contents, stripped execute bits and no chmod were caught;
append instead of truncate was caught by one test. No production code changed.
