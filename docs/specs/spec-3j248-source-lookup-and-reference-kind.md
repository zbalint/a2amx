# Spec 3j248: config sources looked up by key, and a typed reference kind

## 0. Status

LOCKED. Scope: `src/config/daemon_file.rs`, `src/team/resolve.rs`, `tests/config/daemon_file.rs`.
Does not touch: `docs/`, `AGENTS.md`, `LoadedDaemon`'s public fields, the other config files.
Main checkout, branch `develop`. Context `a2amx-cs-e56-e127-3j248`. Public test seams:
`config::show_daemon` and the team-file tests (`tests/team/`).

## 1. Why

`load_daemon` returns every source with its key name, but `show_daemon` pairs `KEYS` with
`loaded.sources` by position and ignores the name, so a reordering of either would print a wrong
source without any error. In `src/team/resolve.rs` the `kind: &str` argument has exactly two
meanings, the `watch` list and the `control_from` list, and any string is accepted.

## 2. `src/config/daemon_file.rs`, `show_daemon`

For each entry of `KEYS`, in that order, take the source from the `loaded.sources` entry whose
name equals `key.name`. A key with no source is an error from `show_daemon` naming the key (no
`unwrap`, no silent default). Output text and order do not change. No other function changes.

## 3. `src/team/resolve.rs`

A private enum with the two variants `Watch` and `ControlFrom` replaces `kind: &str` in
`resolve_explicit_reference`, `resolve_reference` and `resolve_references`. It implements
`Display`, writing `watch` and `control_from`, and derives `Clone, Copy` (it is passed through a
loop and into several diagnostics), so every error message stays byte for byte.

## 4. Tests

A new test in `tests/config/daemon_file.rs`,
`show_daemon_marks_only_the_key_set_in_the_file`: for each of the thirteen keys (`listen`,
`host_name`, `owner_away` and the ten under `limits`), a fresh home whose `daemon.toml` sets only
that key (`listen = ["127.0.0.1:9000"]`, `host_name = "host-a"`, `owner_away = "2m"`, and under
`[limits]`, in `KEYS` order, 51, 21, 22, 31, 7, 70, 10001, `"3d"`, `"2d"`, `"11m"`); assert that the shown line of that key ends in `(file)` and each of
the other twelve ends in `(default)`. It passes on the old code (a contract test). Existing
tests are not edited.

## 5. Out of scope

`resolve_limits` and its array of ten sources; other String Heavy findings in `resolve.rs`;
`show_gateway` and `show_client`.

## 6. Acceptance

1. `cargo test --test config --test team --test daemon`, `cargo clippy --all-targets -- -D
   warnings`, `cargo fmt --check` pass.
2. Tester, scratch copy, one mutant at a time: (a) swapping the `listen` and `host_name` tuples in
   the `sources` list of `load_daemon` leaves the new code's output unchanged, and the same swap
   on the old code fails the new test; (b) changing the key name `"limits.rate_per_minute"` in
   `resolve_limits` to `"limits.typo"` makes `show_daemon` return an error that names
   `limits.rate_per_minute`, and the new test fails; (c) swapping the two `Display` strings fails
   a test.
3. Architect: CodeScene scan of `HEAD` and of the index, `compare`, adds no finding. A finding
   that remains on these two files stays as it is and is reassessed afterwards.

## 7. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| `show_daemon` zips by position and ignores the name | `daemon_file.rs`, `show_daemon` | read |
| `KEYS` and `sources` are both `listen`, `host_name`, `owner_away`, then the ten limits | `daemon_file.rs` | read (consultant) |
| `kind` is only ever `"watch"` or `"control_from"` | `resolve.rs` `resolve_team_sessions` | read |
| The unknown-local-name text is pinned for both kinds (`parse_sessions.rs`); the reserved-name text for `watch`; malformed explicit references only by substring, so keep the format strings as they are | `tests/team/` | read (consultant) |

## Amendment 1 (2026-12-31)

§6.3 is not met: `tests/config/daemon_file.rs` gains a file-level Low Cohesion finding (total 98 to 99).
The new test belongs in this file, beside the other `show_daemon` tests; moving it, or adding a shared
helper only to change the metric, would not make the file easier to read. The finding is kept and recorded
in `docs/cs-false-positive-candidates.md` for approval. No code changes because of it.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium), no advisor reported; tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | §6.2b allowed "a wrong source" although §2 requires an error naming the key | §6.2b corrected |
| Draft review | consultant | §7 overstated which error texts the tests pin | claim corrected |
| Architect review | architect | §6.3 failed: one new Low Cohesion finding | Amendment 1 |

Verification: §6.2 (a) to (c) behaved as stated; the new test passes on the old code. Architect rerun of
§6.1 green. `resolve_limits` (Large Method) and `resolve.rs` (String Heavy) findings remain.

## Amendment 2 (2026-12-31)

Amendment 1 is withdrawn: a change may introduce no CodeScene finding, so keeping the Low Cohesion finding
was not acceptable (found by the owner's assistant before the push; the architect missed it). Spec 3j250
removes it.
