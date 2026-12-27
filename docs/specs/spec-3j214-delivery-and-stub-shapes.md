# Spec 3j214: shared corruption retry in the delivery tests, one named-shell launcher, the fake agy as a script file

## 0. Status

LOCKED. Base `e476bcd`, branch `develop`, main checkout. Context
`a2amx-codescene-triage-2026-12-22`.

Scope: `tests/delivery.rs`, `tests/refs_and_list.rs`, `tests/agy_plugin.rs` and the new
`tests/fixtures/fake_agy.sh`. Does not touch `src/`, `docs/`, `CHANGELOG.md`, `AGENTS.md`
(which carries an uncommitted change of the owner's) or `tests/privilege.rs`.

Trial diffs: `target/scratch/3j214-trial/diffs/`. Two shapes differ from the trial; the whole
target files are `target/scratch/3j214-trial/delivery.rs.target` and `refs_and_list.rs.target`.

## 1. Why

Three delivery tests open with the same corruption and retry sequence, spell the final refusal
out four times and derive the second message's bytes through `String::from_utf8(..).replace`.
`refs_and_list.rs` launches a named detached shell by hand at every test that needs one.
`agy_plugin.rs` holds a shell script in a Rust string with sixteen placeholder replacements for
paths that are all in one directory.

## 2. `tests/delivery.rs`

New items:

- `Case::send_and_corrupt_once(&mut self) -> (String, Vec<u8>)`: send `Parser issue`, wait
  `submitted`, report `interleaved()` and expect `block()`, wait for the redelivered bytes,
  wait `submitted`; returns the id and the `m_1` wire bytes.
- `block_final()`: the final refusal verdict, with the reason as a literal.
- `envelope_text(id)`, `delivery_for(id)` (bracketed paste plus `\r`), `interleaved_for(id)`;
  `interleaved()` is `interleaved_for("m_1")`.

Used by `two_rejections_retire_one_message_and_allow_the_next`,
`exact_retry_resets_corruption_count_for_the_next_message` and
`three_corruptions_hold_until_release_even_after_human_submit`.

Every expected prompt and byte string keeps a literal id, as today: `m_1` for the first message
(`interleaved()`, `delivery_for("m_1")`, `ENVELOPE_TEXT`), `"m_2"` for the second. The returned
ids are used only where they are today (`wait_state`, `status`). `assert_eq!(next, "m_2")` stays.

`human_draft_survives_detach_and_release_resumes_delivery` and the end of
`three_corruptions` take one `recipient_summary()` snapshot for their two adjacent assertions;
the snapshot in `three_corruptions` is the pair before `case.report("hello")`, and no snapshot
spans a report or a release.

No assertion is dropped, weakened or reordered.

## 3. `tests/refs_and_list.rs`

`launch_named_shell(home, name, command) -> anyhow::Result<Output>` runs
`new --detach --name <name> -- sh -c <command>`, asserts success with stderr in the message and
returns the output. Every launch of that exact form in the file uses it (the two kill tests and
`agent-live`, `printf ready; cat`, `agent-plan` and `plain` further down); the output is bound
only where stdout is asserted afterwards. Launches without `--name` or without `-c` stay. One
change: some of these launches now report stderr when they fail.

## 4. `tests/agy_plugin.rs` and `tests/fixtures/fake_agy.sh`

The script moves to the fixture file, loaded with `include_str!` and written and marked
executable as today. It derives `dir=${0%/*}` (no external command) and uses `"$dir/<name>"` for each of the
former placeholders (the program is always run by absolute path, and every placeholder is a file
in that directory; the manifest path is printed through `%s` with `"$dir/plugins/a2amx"` as the
argument). The `replace` calls and the unused Rust `relist_seen` binding go; the script keeps
creating and testing `$dir/relist-seen`. The `Stub` fields tests use to create marker files keep
their names and paths.

## 5. Coverage

Test-only. The scenarios and their assertions are the coverage; the mutants of §7 check that the
new helpers are load-bearing.

## 6. Out of scope

E118 (`tests/privilege.rs` `check_root_refusal`) stays open. E92 and E93 in `delivery.rs` stop
being reported because of CodeScene's per-file threshold; the ledger does not count them as
fixed. The String Heavy finding on `delivery.rs`. The Large Assertion Blocks findings in
`refs_and_list.rs` also stop being reported (the file scores 10.00 with the helper everywhere);
they too are not counted as fixed. Where a shape and a CodeScene number conflict, the shape in
this spec wins and the developer reports it.

## 7. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.
- `--list` of `delivery`, `refs_and_list` and `agy_plugin` unchanged.
- `cs check`: E91, E94, E95, E116 and E117 are gone; no new finding in any touched file.
- Mutants, scratch copy only, each failing the named test:
  `interleaved_for` without the `X` (`exact_retry_resets_corruption_count_for_the_next_message`);
  `delivery_for` without `\r` (same test); `launch_named_shell` passing another name
  (`kill_by_name_removes_the_named_session`); `fake_agy.sh` testing another marker name for
  `invalid` (`invalid_plugin_stops_before_install`, or the test that sets that marker).
- `agy_plugin`'s `descendant_pipe_holder_fails_with_pipe_error` can exceed its 1 s limit under
  load (seen once in the trial): rerun it alone and report it.

## 8. Claims

| claim | where | how |
| --- | --- | --- |
| all sixteen placeholders are files or the directory `plugins` inside the temp dir | `tests/agy_plugin.rs:80-99` | read |
| `ENVELOPE` is `ENVELOPE_TEXT` in bracketed paste | `tests/delivery.rs:18-19` | read |
| the delivery target clears E91, E94, E95 and adds nothing | `delivery.rs.target` | probed (architect, `cs check`: only String Heavy left) |
| the `refs_and_list` target scores 10.00 | `refs_and_list.rs.target` | probed (architect, `cs check`; compile and tests not run) |
| the fixture script clears E117 and adds nothing | trial diffs (`dirname` form) | probed (developer) |

## Amendment 1

The §6 sentence "The Large Assertion Blocks findings in `refs_and_list.rs` also stop being
reported (the file scores 10.00 with the helper everywhere)" and the matching §8 row are false.
The architect's probe copy was not under a `tests/` directory, so CodeScene did not apply its
test-only rules. The file scores 9.09: E116 is gone, five Large Assertion Blocks findings remain
and none is new. Code and acceptance are unchanged.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash
(OMP). BLOCKED cycles: 0. The consultant called the shared scenarios and the fixture
engineering. CodeScene 122 to 115, no new finding (E92 and E93 stop being reported through the
per-file threshold and are not counted as fixed). Developer and tester mutants: ten, all killed.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the shared helper derived the first message's expected bytes from the returned id | literal ids everywhere, before lock |
| draft review | consultant | the launcher covered only the launches needed to clear the finding | every launch of that form, before lock |
| draft review | consultant | `dirname` added an external lookup; snapshot placement and mutant victims unstated | `${0%/*}`, both stated, before lock |
| implementation | developer | the spec claimed `refs_and_list.rs` scores 10.00; it scores 9.09. The architect probed a copy outside `tests/`, where test-only rules do not apply | Amendment 1 |
| architect review | architect | deleting the fake script's `agy-env:` line fails no test: the environment-stripping assertion is `.all(..)` over an empty set (present before this change) | spec 3j215 |

## Amendment 2

Two changes on top of the implementation commit `de2a36f`, which is not pushed.

1. `tests/fixtures/fake_agy.sh`: the outer `case "$1 $2" in` gets a last branch
   `*) ;; # any other command succeeds silently, as it always has`. The Sonar pre-push gate
   refuses a `case` without a default (`shell:S131`); the old inline script was not analysed.
   Exit status and output for every command are unchanged.
2. `tests/agy_plugin.rs`, `agy_commands_strip_session_environment_and_probe_is_exact`: keep the
   `.all(|line| line == "agy-env:||")` assertion and add, before it, a check that every `agy`
   call logged a clean environment: at least one log line starts with `plugin `, and each such
   line is immediately followed by `agy-env:||` (`log.get(i + 1)`), with the log in the failure
   message. No call count or order is hardcoded. Today the `.all` passes on an empty set, so
   deleting the script's `agy-env:` line fails no test.

Acceptance: `cargo fmt --check`, `clippy`, `cargo test` pass; `--list` of `agy_plugin`
unchanged; deleting the `agy-env:` `printf` line in a scratch copy, and in another copy skipping
it for `plugin install` only, each fail
`agy_commands_strip_session_environment_and_probe_is_exact`; the Sonar pre-push gate passes.
No other file changes.
| pre-push | Sonar gate, architect run | the fake agy, now a `.sh` file, is analysed and its `case` had no default (`shell:S131`); nothing was pushed | Amendment 2 |
| draft review of Amendment 2 | consultant | "at least one clean line" would still pass with logging skipped for one subcommand | every `agy` call must log a clean environment |

The review record above was written before Amendment 2; the environment gap it sends to
"spec 3j215" is closed by Amendment 2 instead.
