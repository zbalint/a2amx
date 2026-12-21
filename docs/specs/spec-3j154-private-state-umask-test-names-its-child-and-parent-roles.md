# Spec 3j154: the private-state umask test names its child and its parent role

## 0. Status

LOCKED. Context `a2amx-daemon-lifecycle-3j154-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `52ded4d` (local; origin/develop is `b138183`). Scan baseline: `target/scratch/cand-3j153` (295 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/daemon/daemon_lifecycle.rs` only. Does not touch: any other file or test.

Public test seam, unchanged: the daemon started with `Daemon::start` in a state root under a process whose umask is `0o777`, and the modes of the state directories and files it creates. Behavior-preserving test refactor; a bug found goes to `docs/backlog.md`.

## 1. Why

`tests/daemon/daemon_lifecycle.rs:286` Large Method 74 lines (`newly_created_parents_are_private_even_with_a_restrictive_umask`, `cand-3j153/findings.tsv`). One function plays two roles in two processes. With the environment variable `A2AMX_TEST_PRIVATE_STATE` set it is the child: it starts a current-thread runtime and a daemon in the given root, checks that the root and its parent are `0700` and that `run/admin.token` and `run/addr` are `0600`, and shuts down (`:289-322`). Without it it is the parent: it spawns the test binary (`std::env::current_exe()`, the test harness, not the `a2amx` binary) with `--exact daemon_lifecycle::newly_created_parents_are_private_even_with_a_restrictive_umask`, the variable set to `<tempdir>/parent/state`, and a `pre_exec` that sets the umask to `0o777`; it waits at most 10 s on a thread, kills the child on timeout, and asserts the child succeeded (`:324-364`). The parent's only assertion is the child's exit status, so the child's name filter is load-bearing (spec 3fc recorded that a bare name matched no test and the child exited 0 with its checks never run).

Target shape (one file; the bodies move verbatim and in order, only `path` becomes `root`):
- `fn start_daemon_and_assert_state_is_private(root: &Path)`: the child body: the current-thread runtime built before `Daemon::start` (host name `None`, `env_path` `None`, `bwrap_path` `Some(root/bwrap-path)`), `create_dir_all` of the bwrap directory AFTER the start, the directory checks (`root` and `root.parent().unwrap()` are `0700`), the file checks (`run/admin.token` and `run/addr` are `0600`), shutdown.
- `fn run_child_with_umask_0777()`: the parent body, no argument: it owns the `TempDir` (it must outlive the child), sets `A2AMX_TEST_PRIVATE_STATE` to `<tmp>/parent/state`, spawns `current_exe()` with `--exact daemon_lifecycle::newly_created_parents_are_private_even_with_a_restrictive_umask`, the `pre_exec` umask (the function-local `use std::os::unix::process::CommandExt;` moves here with its `// SAFETY:` comment verbatim), the 10 s wait and kill, and the success assertion.
- `newly_created_parents_are_private_even_with_a_restrictive_umask` stays a sync `#[test]` (the child must not run inside a tokio runtime) and is the dispatcher: `if let Some(path) = std::env::var_os("A2AMX_TEST_PRIVATE_STATE") { start_daemon_and_assert_state_is_private(Path::new(&path)); return; }` then `run_child_with_umask_0777();`. The filter string and the variable name are unchanged and stay literals in two places (no constant). `use std::path::Path;` is added at file level (`main.rs` does not import it).

Why this is the design a senior would write: the test is a self-re-exec with two processes and two responsibilities (what runs under umask 0777 and what runs in the harness); one function per process, with a dispatcher on top, is the usual shape of such a test, it isolates the only `unsafe` block in a 40-line function, and the two functions mark a process boundary rather than a line count. The consultant's design read agrees and says it would not leave the row as a candidate. This split does not by itself make a stale filter fail: spec 3fc found that a filter matching no test exits 0 and the parent passes; that is backlog F95 and stays open here, because closing it (asserting the child reported one test run) is a behavior change, not part of this behavior-preserving spec. It is ledgered in `docs/verification-debt.md` in the accepting commit.

Tag: `engineering`.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Row `:286` 74 lines is the only function-level row in the file | `findings.tsv` | probed |
| Child at `:289-322`, parent at `:324-364`; the SAFETY comment is on the `pre_exec` block | `daemon_lifecycle.rs` | read |
| The filter string is `daemon_lifecycle::newly_created_parents_are_private_even_with_a_restrictive_umask` and the child runs the test binary, not `a2amx` | `daemon_lifecycle.rs:326-332` | read |
| The variable name occurs only in this test (and in spec 3fc text) | `rg` | probed |
| `main.rs` does not import `Path`; `status_reporting.rs:3` has a file-level `use std::path::Path;` | `rg` | read by the consultant |
| The child spans `:289-324`, the parent `:327-362`, the SAFETY comment sits at `:337-338` | `daemon_lifecycle.rs` | read by the consultant |
| The directories are created at `src/layout.rs:182-183` (one site for the root and its parent), the files through `write_state_file` at `src/daemon/lifecycle.rs:458-467` | source | read by the consultant |

## 3. Out of scope

Any other test; the umask, the 10 s deadline, the kill, the modes asserted, the filter string and the variable name stay exactly as they are; no change to how the child finds its root.

## 4. Acceptance

- `cargo test --test daemon -- --list | tail -1`: 83 (unchanged); the test name unchanged; `cargo test --test daemon newly_created_parents` shows 1 test run and passing, and the child really ran (shown as the last bullet below); `cargo test --test daemon` twice in a row; `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`; no added suppressions, the `// SAFETY:` comment kept.
- Whole-tree scan against `target/scratch/cand-3j153`: the `:286` row gone, no row added.
- Mutation pass (tester, scratch snapshot; no product site here re-executes the `a2amx` binary; the child is the test harness's own binary, the thing under test; run the test alone with `cargo test --test daemon -- --exact daemon_lifecycle::newly_created_parents_are_private_even_with_a_restrictive_umask`, since other tests also kill the same mutants): `src/layout.rs:183` `0o700` to `0o755` (killed; one site covers the root and its parent) and the `set_permissions` deleted (killed: the umask leaves the directory `0000`); `src/daemon/lifecycle.rs:466` `from_mode(0o600)` to `0o644` (killed) and the `set_permissions` deleted (killed only because of the umask: the file is `0000`; this is the purpose of the `pre_exec`); `:464` `.mode(0o600)` to `0o644` (equivalent: `:466` overwrites the mode). Predicted survivors, to be confirmed and classified: the child's filter string misspelled (the 3fc hole, backlog F95, a gap on a security path in `docs/verification-debt.md`), and the `pre_exec` removed (survives: both sites set modes explicitly, and the child never checks its own umask; unobservable beyond the delete-`:466` mutant). Test-side only.
- Showing the child really ran: the developer makes one child assertion wrong IN THE CHECKOUT, sees the test fail, and restores the file by sha256 (AGENTS.md scratch rule).
- Developer evidence: formatted non-blank line counts of the three functions before and after.
