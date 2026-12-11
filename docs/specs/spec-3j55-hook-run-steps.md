# Spec 3j55: `hook::run` becomes four named steps

## 0. Status

LOCKED after the consultant's pre-lock review (m_12723); every finding is dispositioned in sections 2 to 6. Context id `a2amx-hook-run-3j55-2026-12-11`. Base: `develop` at the commit
that holds this spec. Branch: `develop` (the owner's overseer said no new branch). Scope (edit): `src/hook.rs`, and `tests/hook.rs`
for pins that are written first and must pass on the unchanged code, and `docs/verification-debt.md` for two no-seam rows. No other `src/` file, no `docs/` except the module table row
if a responsibility moves (none does), no `AGENTS.md`, no `Cargo.toml`. Behavior-preserving: hook stdout, stderr text and exit code
stay byte-identical on every path. Not a public-interface change.

## 1. Why

CodeScene flags `src/hook.rs:30` (`run`): Complex Method (cc 13) and Large Method (82 lines), the whole-tree count of 800 at
`41d33a9` lists both. `run` does four jobs in one body: read and bound stdin, turn the payload into a prompt (or a reason to do
nothing), ask the daemon with a timeout, and print the block decision. A reader cannot see that every failure is one fixed note
and a successful return. This is an `engineering` change: a senior would split it without the finding. If the split leaves one
of the two findings, the spec's acceptance records that and does not chase it.

## 2. Target shape

Every step fails with the fixed note text (`&'static str`), so there is one error style and the notes stay the existing constants.

- `async fn read_stdin() -> Result<Vec<u8>, &'static str>`: the existing function keeps its name; each `map_err` returns
  `STDIN_READ_FAILED` and the size check returns `STDIN_TOO_LARGE`, so the private `ReadError` enum is removed.
- `fn prompt_of(input: &[u8]) -> Result<Option<String>, &'static str>`: parse, check the event name, extract the prompt, apply
  `MAX_HOOK_PROMPT_BYTES`. `Ok(None)` means a different hook event, stay silent (a non-string or null event name is also silent,
  as today); `Err(note)` is a failure. The event check stays before the prompt extraction. Pure, no I/O.
- `async fn block_reason(prompt: String) -> Result<Option<String>, &'static str>`: configuration, connect, `ReportPrompt`, the timeout.
  `Ok(None)` is allow, `Ok(Some(reason))` is block (the reason is `unwrap_or_default()` as today), `Err(note)` covers configuration
  failed, timeout, request failed and an unexpected response or verdict text. No new enum: the name says what the `Option` is.
- `async fn write_block(reason: String) -> Result<(), &'static str>`: the `spawn_blocking` JSON write, `STDOUT_WRITE_FAILED`.
- `run`: one inline `async` block typed `Ok::<(), &'static str>` that calls the four steps with `?`; the silent exit is
  `let Some(prompt) = prompt_of(&input)? else { return Ok(()) }`. After the block one `if let Err(text) = outcome { note(text) }`,
  then `Ok(())`. One error site, so `run` does not repeat the same match four times.

`run` keeps `anyhow::Result<()>` although it now always returns `Ok`: its caller (`src/commands.rs`) is out of scope.

## 3. Order of effects

Unchanged: stdin is read first; nothing is sent to the daemon before the payload is valid, the event matches and the prompt is within
the cap (`mcp::configuration` reads only the environment, so nothing is opened before then); stdout is written only for a block
verdict. Every failure writes exactly one `note` line to stderr and leaves stdout empty, except `STDOUT_WRITE_FAILED`, where stdout may
hold a partial line. A rejected input leaves nothing behind (no files, no connection).

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `run` is 82 lines, cc 13 | read, `target/scratch/base-3j54/findings.tsv` (`src/hook.rs 30 Large Method / Complex Method`) |
| every failure path calls `note` once and returns `Ok(())` | read, `src/hook.rs:30-111` |
| a different event name returns silently, as do a non-string or null one; a missing event name continues | read (consultant), `src/hook.rs:54-57` |
| a non-string `prompt` and a missing `prompt` both give `PROMPT_MISSING`; a non-object payload gives `INVALID_PAYLOAD` | read, `src/hook.rs:49-66` |
| the five fail-open tests (missing credentials, closed port, invalid JSON, oversized prompt, unresponsive daemon) assert only `stderr.starts_with("a2amx hook:")`, so a swapped note survives | read (consultant), `tests/hook.rs:304,316-320,328-332,358-362,380-384` |
| a block from the real daemon always carries `Some(reason)`; an allow carries `None` | read, `src/daemon/reports.rs:58-76,169-175` |
| an admin or gateway token makes `report_prompt` answer `Response::Error`, which the hook notes as `UNEXPECTED_RESPONSE` | read, `src/daemon/reports.rs:47-49`, `src/daemon/trust.rs:27,57-61`; the connection staying open is inferred, to be shown by the pin |
| closing the child's stdout read end before the daemon answers makes the block write fail with EPIPE (Rust ignores SIGPIPE) | inferred, to be shown by the pin (deterministic: the write happens after the reply) |
| the daemon frame limit is 1 MiB, so a 512 KiB prompt reaches the daemon | read, `src/wire.rs:17` |

## 5. Pins (written first, shown passing on the unchanged code)

All use `clean_command()` (it clears the environment, so a session's `A2AMX_ADDR` and `A2AMX_TOKEN` are not inherited) and a shared
assertion helper for the fail-open shape (status ok, stdout empty, stderr exactly `a2amx hook: <note>\n`).

1. Tighten the five existing fail-open assertions to the exact stderr text (no new rows).
2. Oversized stdin: exactly 2 MiB + 1 bytes gives `STDIN_TOO_LARGE`; exactly 2 MiB of non-JSON gives `INVALID_PAYLOAD`.
3. Prompt cap: exactly 512 KiB reaches the daemon (allow, empty stderr); 512 KiB + 1 gives `PROMPT_TOO_LARGE` (exists, tightened).
4. Payload without `prompt`, and with a non-string `prompt`: `PROMPT_MISSING`. A JSON array payload: `INVALID_PAYLOAD`.
5. A different event name with no `prompt` field: silent (pins the event check before the prompt extraction). A missing event name
   with a valid prompt reports to the daemon; its oracle is the receipt observation test 1 uses (`tests/hook.rs:247-248`).
6. Admin token with a valid prompt: `UNEXPECTED_RESPONSE`.
7. The corrupted-submission case with the child's stdout read end dropped before the daemon answers: `STDOUT_WRITE_FAILED` on stderr.
8. Verdict `allow` from the real daemon: stdout and stderr empty. The block-with-no-reason and unexpected-verdict-text paths cannot
   be reached through the real daemon, and no fake wire server exists in the tests (the hello handshake would have to be written);
   this spec does not add one. Both are recorded as no-seam rows in `docs/verification-debt.md` (what would close them: a fake
   daemon in `tests/common`), which is the one edit that file receives.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `src/hook.rs`, `tests/hook.rs`, `docs/verification-debt.md` (the two no-seam rows) and this spec.
3. CodeScene compare against `target/scratch/base-3j55` (a scan of the base commit): `src/hook.rs` findings never rise; total at most
   800; no added key. `tests/hook.rs` already has a Duplicated Assertion Blocks finding: the shared assertion helper is the way to avoid
   a worse one, and a new finding there is explained in the review record. Expected: the two `src/hook.rs:30` findings gone; if one
   remains the review record says why.
4. Mutation pass (tester, scratch snapshot, bounded, narrow-then-full; none touches `exe` or `current_exe`), restated on the new code:
   `prompt_of` returns `Ok(None)` where it returns `Err`; `block_reason` maps block to `Ok(None)`, `allow` to a block, and returns
   `Ok(None)` for an unexpected response; the `write_block` error is dropped; the event check moves after the prompt extraction;
   every note constant swapped for another; the prompt cap `>` to `>=`; the stdin cap `>` to `>=` and its `+1` dropped; the timeout
   removed (a kill by the outer `timeout` counts as killed, because `hook_unresponsive_daemon` then waits forever on its server thread:
   the tester states the bound used). Each survivor is classed equivalent, unobservable, no seam or gap.
5. The a2amx binary of a working session is not rebuilt from this tree.

Baseline at lock (base `1a97807`, code identical to the base of this spec): `cargo test --test hook` 9 passed; whole-tree CodeScene
800 (scan kept at `target/scratch/base-3j55`, the compare base). Scan form: `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index`,
then `compare target/scratch/base-3j55 DIR`. No grilling record exists for this spec (the overseer chose the next safe finding); the
architect decided the open points above.

## 7. Out of scope

Hook behavior, note texts, the caps, the timeout, `mcp::configuration`, `Client`, the wire types, `src/commands.rs`.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer Antigravity CLI Gemini 4 Hydrogen (Medium, one model for planning, working and advisor); tester openai-codex/gpt-5.6-luna (omp). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft called the stdout-write failure and the unexpected-response path "no seam"; both are reachable through the real binary (admin token; dropping the child's stdout read end) | pins 6 and 7 added before the lock |
| draft review | consultant | the five existing fail-open tests assert only the `a2amx hook:` prefix, so swapped notes survive; the draft's own claims row overstated their coverage | pin 1 tightens them to exact text |
| draft review | consultant | a block with no reason cannot come from the real daemon; the draft listed it as a pin | moved to a no-seam row, the architect decided against a fake daemon in this spec |
| draft review | consultant | the target shape repeated one error match four times (the complexity would return) and `verdict_of` hid what its `Option` meant | one error site in `run`, `block_reason`, no new enum, `ReadError` removed |
| draft review | consultant | mutant list spoke of "early returns" that no longer exist, the prompt and stdin cap boundaries had no pin, and the timeout mutant kills only via the outer timeout | mutation list restated, boundary pins 2 and 3 added |
| draft review | architect | the draft claimed every failure leaves stdout empty (false for a stdout write failure) and did not allow `docs/verification-debt.md` in the scope | section 3 exception and scope fixed |
| tester pass | tester | own mutant: ignoring the `flush()` error survives, no seam | row added to `docs/verification-debt.md` by the architect |
| tester pass | tester | deviation: it deleted its scratch snapshot while three of its scratch daemons were alive, then killed those exact pids and logged it | own paths only, nothing shared touched; no process left |
| architect review | architect | a hung mutant run (event-name mutant) left a mutated `src/hook.rs` in the checkout for about nine minutes | stopped my own task, restored by checksum, confirmed no mutant text remains |

Tester pass: 11 required mutants killed, 5 unmutated hook runs green, one own mutant (flush) no seam. Architect: own mutants (decision key, trailing newline, event name) killed; `cargo test` 2,067 passed, 0 failed, 3 ignored (75 suites); the developer's clippy, fmt and diff checks and the tester's rerun agree; whole-tree CodeScene 800 to 798, both `src/hook.rs` findings gone, no added key. Tag: `engineering` (a senior would split `run` without the finding). Changelog: none, internal refactor.
