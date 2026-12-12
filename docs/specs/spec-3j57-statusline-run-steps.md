# Spec 3j57: `statusline::run` has one output site

## 0. Status

LOCKED after the consultant's pre-lock review (m_12774); every finding is dispositioned in sections 1 to 6. Context id `a2amx-statusline-run-3j57-2026-12-12`. Base: `develop` at the commit that holds this spec. Branch: `develop` (no new
branch). Scope (edit): `src/statusline.rs`; `tests/statusline.rs` for pins that are written first and must pass on the unchanged
code; `docs/verification-debt.md` only if a surviving mutant is classed no seam. No other `src/` file, no `docs/` except the module
table row if a responsibility moves (none does), no `AGENTS.md`, no `Cargo.toml`. Behavior-preserving: stdout, stderr text and exit
code stay byte-identical on every path. Not a public-interface change.

## 1. Why

CodeScene flags `src/statusline.rs:18` (`run`): Complex Method (cc 10) and Bumpy Road Ahead (2 bumps); the whole-tree count of 791 at
`837d4eb` lists both. The cause is plain: `run` writes the empty status line (`if !report { write_output(String::new()).await }`)
in four separate early exits (input too large, unreadable, invalid payload, no limits); the first three also call `note`, and every exit returns.
A reader has to check four copies to see that every failure prints the same empty line unless `--report` was given. The fix a senior
would make without the finding: the failures stop being exits. Reading and parsing the payload becomes one step that fails with a
fixed note text; `run` turns "no limits" into an empty line in one place, and writes once. This is an `engineering` change. If the
split leaves one of the two findings, the review record says why and the spec does not chase it.

Rejected: a `Failure` enum with a `Display` (the notes are four existing string literals; hook.rs, spec 3j55, settled on
`&'static str` notes for the same reason); a helper that wraps `if !report { write_output(..) }` (a one-line pass-through that
leaves the four exits in place).

## 2. Target shape

- `fn read_payload() -> Result<Value, &'static str>` (new, synchronous, runs on `spawn_blocking`): reads stdin up to
  `MAX_STDIN_BYTES`, then parses JSON. Fails with `STDIN_TOO_LARGE` ("status-line input is too large"), `STDIN_READ_FAILED`
  ("cannot read status-line input") or `PAYLOAD_INVALID` ("invalid status-line payload"); the three texts become `const`s.
  It replaces `read_stdin` (one function, about 12 lines: the bounded read with its `+1` cap check, then `serde_json::from_slice`);
  `read_stdin` and the private `ReadError` enum are removed.
- `run` has one shape: `let limits = match tokio::task::spawn_blocking(read_payload).await? { Ok(payload) => <harness match as
  today, inline, over &payload and now_unix()>, Err(text) => { note(text); None } };` then
  `let line = match limits { Some(limits) => { let line = format_line(&limits); report_quota(limits).await; line } None => String::new() };`
  then one `if !report { write_output(line).await; }` and `Ok(())`. The join error of `spawn_blocking` still propagates with `?`, as
  today. If the inline harness match leaves CodeScene's Bumpy Road finding, the developer reports it; the architect then decides
  between a `limits_of(payload, harness)` function (a harness-to-limits mapping that names a domain step) and accepting the finding.
  Do not add that function in advance.
- `format_line`, `report_quota`, `write_output`, `now_unix` and `note` are unchanged. `run` keeps `anyhow::Result<()>`.

## 3. Order of effects

Unchanged: stdin is read first; nothing is sent to the daemon unless the payload is valid JSON and yields limits
(`mcp::configuration` reads only the environment); the quota report is sent before the status line is written; the line is written
once, last, and only without `--report`. Every failure writes exactly one `a2amx statusline: <note>` line to stderr; an
unreadable, oversized or invalid payload and a payload with no limits all exit 0 (fail open) with stdout `\n` (no `--report`) or empty
(`--report`). A failed quota report or unavailable credentials still print the rendered line. A rejected input leaves nothing behind.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `run` is cc 10 with two bumps; the four `write_output(String::new())` sites are lines 24, 31, 41, 52 (before the edit) | read, `src/statusline.rs:18-60`; `target/scratch/base-3j57/findings.tsv` |
| a directory on stdin gives `cannot read status-line input` with stdout `\n` (no `--report`) or empty (`--report`) | probed with `target/debug/a2amx` on this tree |
| a valid payload with no `A2AMX_ADDR`/`A2AMX_TOKEN` prints the line and notes `daemon credentials are unavailable` | probed, same binary, `env -i` |
| a valid payload with a dead address prints the line and notes `daemon quota report failed`; with `--report` stdout is empty | probed, same binary |
| `nope` on stdin gives `invalid status-line payload`, stdout `\n` | probed, same binary |
| no existing test asserts any of the five stderr texts; `statusline_bounds_input_and_fails_open` asserts stdout and status only | read, `tests/statusline.rs:275-327`; grep of the five texts over `src tests docs scripts` finds them only in `src/statusline.rs` and, for the credentials text, `src/hook.rs` and `tests/hook.rs` (a separate constant) |
| `statusline::run` has one caller, `src/commands.rs:109`; `ReadError` is private | read, grep over `src` |
| a payload `{}` gives no limits (stdout `\n`, no stderr) | probed, `quota::from_claude_rate_limits` returns `None` without `rate_limits` |
| the test file has existing findings (Primitive Obsession; Code Duplication at lines 78, 106, 125, 136, 173 and 187; Excess Arguments at 78 and 136, five each) | read (consultant), `target/scratch/base-3j57/findings.tsv` |
| `mcp::configuration` requires exactly 64 ASCII hex digits for the token, so a non-hex 64-character token gives the credentials note | read (consultant), `src/mcp.rs:160` |

## 5. Pins (written first, shown passing on the unchanged code)

All run the real binary with a cleared environment (`env_clear`), so a session's `A2AMX_ADDR` and `A2AMX_TOKEN` are not inherited;
each states in its name what it pins. They share one new runner with three parameters: the arguments, the environment pairs and the
path of the file (or directory) that becomes the child's stdin. Its body is
`Command::new(env!("CARGO_BIN_EXE_a2amx")).arg("statusline").args(args).env_clear().envs(env).stdin(File::open(path).unwrap()).output().unwrap()`.
The existing runners are not reused (they always set `A2AMX_ADDR`/`A2AMX_TOKEN` and pipe stdin through spawn, write and wait, so a
directory on stdin and a missing address cannot be expressed) and are not copied (a fifth copy of the spawn/write/wait block would
add to the file's Code Duplication findings). Each pin writes its input bytes to a file in a `TempDir` (pin 3 passes the directory
itself) and covers both modes (without and with `--report`) in one test, reopening the path per call, because the mode is exactly
what the exits had duplicated.

1. `statusline_too_large_input_notes_and_prints_an_empty_line`: 256 KiB + 1 bytes: stderr exactly
   `a2amx statusline: status-line input is too large\n`, stdout `\n` (empty with `--report`), exit 0.
2. `statusline_invalid_payload_...`: `not json`: stderr exactly `a2amx statusline: invalid status-line payload\n`, same stdout rule.
3. `statusline_unreadable_input_...`: stdin is a directory: stderr exactly `a2amx statusline: cannot read status-line input\n`, same stdout rule.
4. `statusline_without_limits_is_silent`: `{}`: stderr empty, stdout `\n` (empty with `--report`), exit 0.
5. `statusline_without_credentials_still_prints_the_line`: valid payload, no address or token: stdout `5h 77% left 7d 59% left\n`
   (empty with `--report`), stderr exactly `a2amx statusline: daemon credentials are unavailable\n`. The payload resets one hour ahead
   (the existing `payload(now_unix() + 3600)`).
6. `statusline_unreachable_daemon_still_prints_the_line`: valid payload, `A2AMX_ADDR=127.0.0.1:9` and a token of 64 hex characters (`"a".repeat(64)`; `mcp::configuration` rejects anything else as
   unavailable credentials, `src/mcp.rs:160`): same stdout rule, stderr exactly `a2amx statusline: daemon quota report failed\n`.

The existing tests stay unchanged. The Agy harness path is covered by the existing `agy_statusline_renders_and_reports_quota`; the harness
`match` stays as it is.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `src/statusline.rs`, `tests/statusline.rs`, this spec and, if the tester finds a no-seam survivor,
   `docs/verification-debt.md`.
3. CodeScene compare against `target/scratch/base-3j57` (a scan of `837d4eb`): `src/statusline.rs` findings never rise; total at most 791;
   no added key (the test file's findings must not grow; a new helper in it that adds a finding is a defect to fix). Expected: the two
   `src/statusline.rs:18` findings gone; if one remains the review record says why. Scan form:
   `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add` of the changed files, then
   `compare target/scratch/base-3j57 DIR`. `--index` reads the staged content, so the developer stages for its scan and runs
   `git restore --staged .` afterwards (developer and tester leave changes unstaged); the architect repeats the scan.
4. Pins 1 to 6 pass on the unchanged code before `src/statusline.rs` is edited (a contract test: they must not be red).
5. Mutation pass (tester, scratch snapshot, bounded, narrow-then-full; none touches `exe` or `current_exe`): each of the five note
   texts swapped for another; the `if !report` guard dropped (the line printed under `--report`); `None` limits mapped to a printed
   non-empty line; a failure that skips the final write (empty line not printed without `--report`); `report_quota` moved after the
   write (observable only by timing: classify honestly); `MAX_STDIN_BYTES` check `>` to `>=` and its `+1` dropped; the harness arms swapped
   (existing Agy test kills it). Not planned: ignoring the `spawn_blocking` join error (`read_payload` has no way to panic: no seam,
   unobservable). All mutants are isolated: none touches `exe`, `current_exe` or `foreground`. Each survivor is classed equivalent, unobservable, no seam
   or gap.
6. The a2amx binary of a working session is not rebuilt from this tree.

## 7. Out of scope

Note texts and exit codes, `write_output` ignoring its write error (a swallowed failure, recorded in the review as observed, not
changed here), `report_quota`'s two configuration branches, `format_line`, the caps, the timeout, `mcp::configuration`, `Client`, the
wire types, `src/commands.rs`, the test file's existing runner helpers and their findings.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer Antigravity CLI Gemini 4 Hydrogen (Medium, one model for planning, working and advisor); tester openai-codex/gpt-5.6-luna (omp; advisor not exposed). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (m_12774) | the pin runner could not be built from the existing runners (they always set `A2AMX_ADDR`/`A2AMX_TOKEN` and pipe stdin; pin 3 needs a directory on stdin, pin 5 no address) without a fifth copy of the spawn/write/wait block | a three-parameter runner over `File::open(path)` and `env_clear` stated in section 5 |
| draft review | consultant | pin 6 said "64-character token"; `mcp::configuration` needs 64 hex digits, a non-hex token gives the credentials note instead | "64 hex characters" |
| draft review | consultant | claim row 9 said four duplicated runner helpers; the base scan lists six Code Duplication spots | claim corrected |
| draft review | consultant | acceptance told the developer to stage for the `--index` scan, against the rule that developer and tester leave changes unstaged | stage, scan, `git restore --staged .`; the architect repeats the scan |
| draft review | consultant | `read_stdin` plus `read_payload` was a two-line helper split with one caller | one function `read_payload`, `read_stdin` and `ReadError` removed |
| draft review | consultant | section 1 said every exit calls `note`; the no-limits exit does not; mutant plan did not state isolation and listed an unreachable join-error mutant | wording fixed, mutants marked isolated, join-error mutant not planned |
| tester pass | tester (m_12789) | gap: moving `report_quota` after the final write survived all 15 tests (the report-before-line order was pinned only for the composed command) | pin 7 `statusline_reports_quota_before_writing_the_line`, the fake daemon extracted into `spawn_quota_report_server` and shared with the composed test; it fails with the mutant |

Observed, not changed: `format_line` has no dedicated one-window assertion (tester); `write_output` ignores its write error (out of scope in section 7).

Tester pass: 12 of 13 mutants killed on the first run, the survivor above closed after. One pre-existing timing flake (`composed_statusline_reports_before_slow_user_command_even_when_daemon_hangs`, 2.13 s against a 2 s bound) failed once in 5 baseline runs and once for the developer while a CodeScene scan ran concurrently; it is recorded as pre-existing. Tester setup deviation: its first harness attempt contaminated only its scratch copy and was discarded before any credited mutant. Architect: `A2AMX_REQUIRE_BWRAP=1 cargo test` 2,077 passed, 0 failed, 3 ignored (75 suites); `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` clean; own mutants (invalid payload note swapped for the read-failed note, error note dropped, report call removed) killed, `src/statusline.rs` restored by checksum; whole-tree CodeScene 791 to 789, both `src/statusline.rs:18` findings gone, no added key. Tag: `engineering` (a senior would give `run` one output site without the finding). Changelog: none, internal refactor.
