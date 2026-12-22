# Spec 3j166: two long source functions

## 0. Status

LOCKED after the consultant pre-lock review. Context `a2amx-3j166-2026-12-22`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `2b886b6`. Scan baseline: 245 findings. `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `src/config/daemon_file.rs`, `src/session/spawn.rs`, `docs/codescene-triage.md`. No test file changes.

## 1. Why

The two Large Method rows left in group D of `docs/codescene-triage.md`. Behavior-preserving. A bug found is reported, not fixed. The other four group D rows are file-level or a public signature and are not in this spec.

## 2. Target shape

| File | Change |
| --- | --- |
| `src/config/daemon_file.rs` | `resolve_limits` binds two local closures over `path`, `counter(key, default, value)` for `resolve_counter` and `seconds(key, default, text)` for `resolve_seconds`, and uses them for the ten fields. Same keys, same defaults, same evaluation order (the first bad key in today's order is the one reported), same `Source` array order. |
| `src/session/spawn.rs` | `fn run_pty(opened: OpenedPty, shared: Arc<Shared>) -> RunningPty`, where `RunningPty { input, master, pid, drop_requested, child_done }`: the input channel (256) and the writer, reader and monitor threads, spawned in that order, with `run_pty` destructuring `opened` on entry. `Session::spawn` keeps validation, `open_pty`, `started`, `Shared::new` and builds `Self`. |

## 3. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `resolve_counter` takes `u32`, `resolve_seconds` `u64`, so one closure each type-checks | `src/config/daemon_file.rs` | read |
| Nothing between `open_pty` and the three thread starts returns an error. A panic there (thread creation) would drop the PTY parts in another order; that path is not preserved and not tested | `src/session/spawn.rs` | read |

## 4. Verification (tester)

Line by line comparison of the ten key, default and value triples and of the thread wiring (which clone goes to which thread), then mutants in a scratch snapshot: swap two keys, swap two `Source` entries, give the monitor a fresh `drop_requested` flag, pass the reader a disconnected reply sender. All are isolated: none touches a path that re-executes the binary. Survivors are classified.

## 5. Acceptance

- `cargo test` passes; clippy `--all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean.
- No test file changes; no new suppression.
- Architect: CodeScene scan of the staged tree: no row added. Group D in `docs/codescene-triage.md` is updated in the implementation commit.

## Amendment 1: `resolve_limits` stays as it is

The closure shape left `resolve_limits` at 79 lines, so it cleared nothing and was not clearly easier to read. The function is one flat mapping of ten config keys to ten fields; a split would hand a bag of values between helpers. The `daemon_file.rs` change is reverted and the Large Method row is recorded as a false-positive candidate in `docs/cs-false-positive-candidates.md`. Only the `spawn.rs` change remains, and the config key mutants of section 4 are not needed.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED cycles: 0; amendments: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The claim that moving the thread starts cannot change cleanup ignored a panic in thread creation | Claim narrowed to error returns |
| Architect review | architect (scan) | The closure shape left `resolve_limits` at 79 lines, so the drafted shape did not clear its row | Amendment 1: reverted, recorded as candidate row 30 |

Mutants: tester, both thread-wiring mutants killed. Flake seen again in the tester's run, already backlog I27 and I29: `agy_plugin` `descendant_pipe_holder_fails_with_pipe_error`.

CodeScene: 245 to 244, none added; `engineering`.
