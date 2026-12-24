# Spec 3j186: pin that `explain` lists the default-hidden paths present in the home directory

## 0. Status

LOCKED. Scope: add one test to `tests/explain.rs`. Does not touch `src/`, other tests, or
`AGENTS.md`. Location: main checkout, branch `develop`. Seam: the `a2amx explain` command
output. Context: `a2amx-explain-home-pin-3j186-2026-12-24`.

## 1. Why

`run_explain` (`src/commands/sessions.rs`) decides which default-hidden `~/` paths exist from
the client's `HOME` and `grant::denial_help` prints them on the `hidden` line. The unit tests
of `denial_help` pass their own `exists` function, and no test reads that line from the command.
Probe 2026-12-24: making every `~/` path count as absent left the full suite green
(2375 passed). `docs/verification-debt.md` records the related gap in
`exited_confined_explain_reports_denial_help`: nothing asserts that the client used `HOME`.

## 2. `tests/explain.rs`

Add `#[test] fn confined_explain_lists_the_default_hidden_paths_present_in_home()`, a new test;
do not extend the existing one.

- Skip when bubblewrap is unavailable, as `exited_confined_explain_reports_denial_help` does.
- `start_process_daemon()`, keeping the returned daemon handle alive; a separate temp directory
  as the working directory of both calls, as in the existing test; write a file `.s3cfg` into the `user_home` directory before
  starting the session; do not create `.pgpass`.
- Start with `run_binary_with_context` and the same `HOME` / `XDG_RUNTIME_DIR` pairs as the
  existing test: `new --detach --name confined --confine -- sh -c "exec sleep 30"`; assert
  success.
- Run `explain confined` once with the same pairs; assert success. The session is running, so
  no polling.
- Take the line that starts with `hidden (present on this host): ` (fail with the whole output
  if there is none). Assert it contains `~/.s3cfg` and does not contain `~/.pgpass`.

## 3. Out of scope

Production code; the existing explain tests; the `~` (home itself) arm; which home the list
should follow when client and daemon homes differ (the test gives both the same one).

## 4. Acceptance

1. `cargo test --test explain`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check` pass. Full `cargo test` passes (architect).
2. Contract test: it passes on the current code.
3. Mutants of the `exists` closure in `run_explain`, each failing the new test on its assertion
   (the test compiles and runs; mutant only inside that closure, isolated): the `~/` arm returns
   `false` (`.s3cfg` missing; the failure is the missing name or, on a host without `/run/dbus`,
   the missing line); the `~/` arm returns `true` (`.pgpass` listed). No whole-line equality.
   A run that skips for lack of bubblewrap counts for neither mutants nor the repeated runs.
4. 20 repeated runs of the new test pass.
5. CodeScene: no added finding (architect).

At acceptance the architect narrows the debt row named in §1: the new test pins the behaviour, but
it does not notice a dropped environment in the old test.

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `explain` reads `HOME` in the client for `~/` paths | `src/commands/sessions.rs:205-224` | read |
| `~/.s3cfg` and `~/.pgpass` are default hides | `src/confine/hides.rs` `DEFAULT_HIDES`, `DEFAULT_HIDES_EXTRA` | read |
| the line format | `src/grant.rs:593-606` `hidden_line` | read |
| the client's `explain` does not read `XDG_RUNTIME_DIR` | `rg XDG_RUNTIME_DIR src`: `commands/team.rs`, `daemon/launch.rs` only | probed |
| the `~/`-absent mutant survives | full suite, 2375 passed | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the draft did not say the two calls need their own working directory, that a skipped run counts for nothing, or that the missing-file mutant can fail on either of two assertions | §2 and §4 amended before lock |
| draft review | consultant (GPT-6) | the draft would have removed the debt row, though the new test does not notice a dropped environment in the old one | row narrowed instead |

Checks: developer 2 mutants and 20 runs; tester 2 further mutants, repeated, loaded and no-`/run/dbus` runs; architect 2 mutants (both caught). Fresh `cargo fmt --check` and clippy clean, `cargo test` with `A2AMX_REQUIRE_NODE=1` 2376 passed, 0 failed, 3 ignored. CodeScene 203 to 203. Change tag: `engineering`.
