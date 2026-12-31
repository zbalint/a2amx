# Spec 3j240: remove the four CodeScene findings from the Codex receipt lookup

## 0. Status

LOCKED. Scope: `src/codex.rs`, `tests/common/fake_codex.rs`. Does not touch: any other source or
test file, `docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout, branch `develop`. Public test
seam: the daemon driven by `tests/codex` against the fake app-server. Context `a2amx-cs-3j240`.

## 1. Why

Spec 3j239 added four CodeScene findings (whole tree 98 to 102) and they were pushed, against the
rule that new findings are fixed before a push: Bumpy Road in `src/codex.rs` (`Poller::settle`);
Bumpy Road and Complex Method on `serve`, and Large Method on `answer`, in
`tests/common/fake_codex.rs`. This is a behavior-preserving refactor.

## 2. `src/codex.rs`

1. `Awaiting` derives `Clone`. `settle` snapshots it in its own `let` statement,
   `let awaiting = self.link.lock().awaiting.clone();` (the guard is dropped at the end of that
   statement, before any await), instead of a four-element tuple. `give_up` is still computed
   before the lookup.
2. A new `Poller` method, `fn report_lookup_failure(&self, thread: &str, awaiting: &Awaiting,
   error: &CallError)`, owns the logging of one failed receipt lookup. Behavior as now: when the
   snapshot's `lookup_warned` is false, `tracing::error!` and then set `lookup_warned` on the
   link's awaited message only if its id still equals the snapshot's id; otherwise
   `tracing::debug!`. The log statement comes before the flag update, as now. Message text,
   the explicit fields and the 200-character limit are unchanged.
3. The `Err` arm of `settle` calls it and returns `(give_up, drop_connection)`, where
   `drop_connection` is true exactly for `CallError::Transport`.

The log level sequence is not pinned by any test (no log seam). The developer moves the two log
statements without rewording them, and the architect compares them in review.

## 3. `tests/common/fake_codex.rs`

The fake keeps every reply, counter and ordering it has now.

1. `answer` becomes a dispatch over the method name. Each non-trivial method is an `impl State`
   method: `list_loaded_threads(&self)`, `read_thread(&self, params)`,
   `list_turns(&mut self, params)`, `start_turn(&mut self, params)`.
2. The close-without-answering path leaves `serve`. `serve` keeps the `thread/turns/list`
   method test before taking the lock, then asks
   `State::close_turns_list_if_requested(&mut self) -> bool`, which returns true while
   `close_on_turns_list` is set and counts that lookup once (also when a rejection is set: close
   wins). This lock is separate from the one `answer` takes. A separate async function shuts the
   stream down and counts every message that still decodes (`requests_after_close`), with or
   without an id, locking once per increment. No lock guard is held across an await.

## 4. Out of scope

Any change of daemon behavior, of a test's assertions, or of another CodeScene finding. No new
suppression. No helper that exists only to shorten a function.

## 5. Acceptance

1. `cargo test --test codex` passes, and so does `cargo test`.
2. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.
3. `cs check src/codex.rs` and `cs check tests/common/fake_codex.rs` exit 0 and print no
   `warn:` line (today they print one and three). `cs` needs a socket: where it cannot run, the
   report says so and the architect runs it.
4. `scripts/codescene-count.sh compare` of a scan of `de1b80d` against a scan of the staged
   candidate shows no added row, and the candidate total is 98. Each `--out` directory must not
   exist before the scan.
5. `git status --short` shows, beyond what it showed before the work (the modified
   `AGENTS.md`), only the two files in scope. The developer leaves them unstaged; the architect
   stages them, checks `git diff --cached --name-only`, then runs item 4.
6. Tester, scratch copy only, both mutants isolated (no re-exec path): in `src/codex.rs`, making the connection drop on every lookup
   error fails `a_rejected_receipt_lookup_keeps_the_connection_and_holds_in_flight`, and never
   dropping it fails `a_closed_receipt_lookup_reconnects_and_holds_in_flight`. The tester reads
   the fake's diff for a reply, counter or lock scope that changed.

## 6. Claims about current behavior

| Claim | Where | Verified |
| --- | --- | --- |
| The snapshot is a tuple; the first failure logs `error!`, later ones `debug!`; the flag is set only for the same id | `src/codex.rs`, `Poller::settle` | read |
| Only a transport error drops the connection | same | read |
| The fake closes only `thread/turns/list`, counting the lookup, then counts later messages | `tests/common/fake_codex.rs`, `serve` | read |
| Today `cs check` warns once on `src/codex.rs` and three times on the fake (two on `serve`, one on `answer`) | both files | probed |
| The two mutant-killing tests exist | `tests/codex/delivery.rs` | read |
| No test pins the log level sequence | `rg 'receipt lookup failed' tests` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), one model slot; tester OMP,
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 0.

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | `git diff --stat` acceptance would miss staged work; a failed `cs check` would look clean; the fake's method test had to stay before its lock | §5, §3 amended before lock |
| implementation | developer | The specified shape left `serve` over the complexity threshold; the developer moved the notification send into `write_response` to clear it (`cs-driven`, the name no longer fit) and said so | rejected in review; `answer` builds the whole response instead |
| draft review | architect, consultant | Neither counted the branches left in `serve`, which caused the row above | same |
| tester pass | tester | `answer` now holds the fake's state lock while building the response; nothing awaits under it | accepted |
| tester pass | tester | No test asserts a positive `requests_after_close` (test instrumentation) | accepted |
| architect review | architect | The warned flag is unpinned: no test reads the log | verification debt |

Architect spot check in a scratch copy: a fake that never closes and a fake that does not count
lookups are caught; never setting the warned flag survives. All changes are `engineering`: the
four findings showed real design problems and the accepted shape reads better without them.
Consultant did not review the built diff.

