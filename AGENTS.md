# AGENTS.md

Conventions for anyone (human or agent) changing this repository. Design lives in
`docs/`; read `docs/architecture.md` before touching a module, and `docs/philosophy.md` before
changing anything that touches safety, defaults, or what a user is allowed to do.

## Commands

Run all three before calling a change done; they must pass with no warnings:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

- The suite passes inside an a2amx-hosted session, a confined one included, with its ambient environment
  (`A2AMX_BIN`, `A2AMX_ADDR`, `A2AMX_TOKEN`, `NO_COLOR`): the tests that depend on the daemon's
  environment run the real daemon with a cleared one (`common::spawn_daemon_process`) and run their
  PTY in the fixture directory, not the checkout. Older specs name the form
  `env -u A2AMX_BIN -u NO_COLOR cargo test`; it still works.
- The OMP extension's behavior tests (`tests/omp_extension/`) run on Node 22 or newer through
  `cargo test --test omp_extension`. Without Node the test skips; `A2AMX_REQUIRE_NODE=1` (set in CI)
  makes a missing Node a failure.
- Run a working session's daemon from the installed copy (`~/.a2amx/bin/a2amx`), not
  from `target/`; development builds must not replace its executable.
- Run the test suite as an ordinary user; tests that spawn the `a2amx` binary are refused when run as root.

## Scratch files

Scratch copies, mutation copies and any extra `CARGO_TARGET_DIR` go in the gitignored
`target/` directory (for example `target/scratch/<spec>/`), never in `~/.cache`, the home
directory, or another place the owner has not named. Whoever creates a scratch directory
deletes it before reporting. Prefer mutating one file in the checkout and restoring it by
checksum over building a second copy. The WSL2 virtual disk grows with every build and does
not shrink when files are deleted, and a full host disk has crashed the VM before.

## Rust conventions

- No `unwrap()` or `expect()` outside tests (enforced by clippy lints). Return
  `anyhow::Result` at binary and daemon edges; use typed errors where a caller
  branches on the failure.
- Never block the async runtime. PTY reads and writes, PTY drop (it waits on the
  child), and file syscalls that can stall run on a blocking thread or
  `spawn_blocking`.
- `unsafe` only with a `// SAFETY:` comment stating the invariant. Prefer `rustix`
  over raw `libc`.
- Launch commands as argument vectors, never shell-interpolated strings.
- Terminal-emulation types (`alacritty_terminal::term`, `vte`, `grid`, `event`) are
  named only in `src/emulator.rs` and `src/emulator/encode.rs`; its `tty` module (PTY
  spawning) only in `src/session/spawn.rs`.
- When cutting a corner on purpose, leave a `// shortcut:` comment naming the
  ceiling and the upgrade trigger.
- Comments explain why, not what. Match the density of the surrounding code.

## Security defaults

- Bind loopback unless the operator configures otherwise. Do not add warnings or
  refusals for operator-chosen addresses.
- State files (tokens, address files, databases) are created owner-only (0600 or
  0700 for directories).
- Session tokens are random, never in argv, logs, envelopes, or terminal output.
- Derive a sender from its authenticated token, never from a caller-supplied field.
- Never send input that destroys human work. In particular, never send Ctrl-C to
  clear a composer draft.

## CodeScene

`scripts/prepush-fast.sh` runs `cs delta` from the merge-base with `origin/master` (the released
baseline) to `HEAD`, so a finding pushed earlier stays listed until fixed. `CODESCENE_BASE` overrides
it (all zeros means the root commit; a value that does not resolve is an error); setting
`CODESCENE_BASE=@{u}` (or a commit sha) restores the view of only the commits about to be pushed,
which the baseline's findings otherwise bury. Findings are advisory and never fail the script or CI;
a failure of `cs` or of its output is an error, except a CI run without `CS_ACCESS_TOKEN`. The
code-health goal is no file over 1,000 lines, tests included; the report flags a file that grows
past it.

## Engineering standard

This project is an experiment in how well agents follow a workflow and write code a human can
maintain. It is not vibe coding. The code must read like a skilled senior developer wrote it, and
the owner must be able to take it over and develop it without agents.

- A CodeScene finding is a prompt to look at the design, never the goal. Do not move code, split
  a function, add a parameter object or add a wrapper only to clear a finding or pass a gate. Ask
  whether a senior developer would write this without the finding. If the honest answer is no,
  change the design, or leave the finding and record why (a false positive, or a rule that would
  make the code worse), and do not contort the code.
- A refactor must make the code easier to understand for someone who has not seen the spec: one
  responsibility per function and module, names that say the domain, one error style per module,
  no one-line pass-through helpers, no single-caller helper that exists to cut a line count.
- A refactor may rearrange files, move functions and redesign large parts of the project without
  asking, as long as we can be sure the behavior does not change; behavior is what counts. A small
  cut that did not work means design again, not that the finding stays. A bug found while
  refactoring goes to `docs/backlog.md`, not into the refactor.
- Do not grow an oversized test by adding a row; add a named test for the behavior instead. Tests
  say in their names what they pin.
- Update `docs/` and the module table below in the same commit as a change that moves or adds a
  responsibility.
- Follow the workflow with no shortcut: a locked spec, pins written first and shown failing or
  passing as the spec says, an independent mutation pass, a design read, and fresh checks run by
  the architect. Report your own deviation from a rule as plainly as a peer's.
- Say what you checked and what you assumed. Never state that a command is still running, a peer
  is idle, or a check passed without having looked.
- The review record is evidence for evaluating the team: record every problem found, who found it,
  and every miss, the architect's included, and mark a change that satisfies CodeScene without
  being clearer to read.

### Verification standard

These rules come from an independent review of the specs (2026-11-29). They keep the checks meaningful without adding steps.

- **Name every surviving mutant.** The review record classifies it as equivalent (no observable difference), unobservable (behavior no test can see), no seam (a test needs a seam the code lacks) or gap (a test could catch it and none does). Only the first is closed. No-seam and gap entries go in `docs/verification-debt.md` with the file they concern and what would close them. A gap on a security or message-delivery path needs the owner's approval to stay open. Read the ledger when a spec touches the same file.
- **Claims about existing code are read or probed, never recalled.** A spec's claims table marks each row read or probed. The consultant tries to falsify the two or three riskiest claims, not only to judge whether the spec is coherent. Agreement between the architect and the consultant is not evidence.
- **Independent verification is not optional.** When the tester cannot run its pass, the architect stops the spec and reports the blocker to the owner. Only the owner can override the workflow: no stand-in tester, and the architect does not run the mutants alone. The mutation plan also asks what the spec does not say, not only whether its stated rules are pinned.
- **A mutant run is bounded.** Mutants run only in a scratch snapshot, in a subshell with a lowered process limit (`ulimit -u` at the current count plus 300) and under `timeout`, and the run stops at once if `pgrep -c -x a2amx` (the exact process name; test daemons run as `a2amx --home <dir> daemon start`, so a pattern on the subcommand never matches) passes its starting count plus 40. No mutant touches a path that re-executes the binary (`foreground`, `--foreground`, `current_exe`): the mutation recurses (spec 3j19, about 1,750 leaked processes). The mutation plan marks each mutant isolated or not.
- **Side effects have a stated order.** A spec that touches the filesystem, authorization or a launch states the order of validation, authorization, resource preparation and external side effects, and what a rejected request leaves behind.
- **Cs-driven or engineering.** Each change in a review record is tagged `engineering` (a senior would make it without the finding) or `cs-driven` (made to satisfy a threshold). The consultant's design read confirms the tag. A `cs-driven` change that is not clearer to read is reverted or the finding is recorded as accepted debt with its reason.

## Semgrep rules

Rules live in `.semgrep/rules/`, one per invariant, with a same-named fixture in `.semgrep/tests/`;
`scripts/prepush-fast.sh` runs them locally and in CI.
New rules ship with `ruleid:` and `ok:` samples and are first run against the current code.
Do not add `# nosemgrep`-style suppression comments without the owner's approval.
Review still covers variable program names, `env sh`, emulator re-exports, `unsafe fn`, and grouped
`tty` imports in `src/emulator.rs` and `src/emulator/encode.rs`.
The Ctrl-C rule also flags an escaped backslash before `x03` and misses `\x03` after an escaped quote.

## Versioning

The project follows [Semantic Versioning 2.0.0](https://semver.org/). `version` in
`Cargo.toml` is the single source of truth, and `CHANGELOG.md` records user-visible changes.

- The public interface is what an operator or a harness depends on: CLI commands and flags,
  the config and team file formats, the control and wire protocol between client and daemon,
  the message database schema, and the MCP tools with their arguments. Internal modules are
  not public.
- While the major version is 0, a breaking change raises the minor version and a compatible
  change or fix raises the patch version. From 1.0.0, a breaking change raises the major
  version.
- Only the architect changes `version`, when cutting a release, in the commit that moves
  the changelog's Unreleased entries under the new heading. A feature or fix does not bump it.
  Between releases `develop` keeps the last released version; `a2amx --version` shows the commits since
  then from `git describe`. The release workflow requires a tag's version (without any `-rc.N`
  suffix) to equal `version` in `Cargo.toml`, so the release commit sets it before the tag.
- A change that breaks the public interface says so in its spec and in its changelog entry.
  The architect adds a line under Unreleased for each user-visible change when committing
  it; a developer's spec scope does not include the changelog.
- Release tags are `vMAJOR.MINOR.PATCH`, created on the default branch.

## Dependency updates

Dependabot opens weekly update pull requests against `develop` for Cargo and for the pinned
GitHub Actions. The architect treats each like any change: CI and the Sonar gate must pass, and
an update that changes behavior or the public interface gets a spec first. The Rust toolchain
pinned in `rust-toolchain.toml` is not updated by Dependabot; change it on purpose.

## Tests

- Test through public interfaces at agreed seams; do not test private functions or
  mock internal collaborators.
- Write the failing test first, then the minimum code to pass it, one behavior at
  a time.
- Expected values come from literals or worked examples, never recomputed with the
  logic under test.
- Integration tests start a real daemon in a temp a2amx root directory on port 0
  (`tests/common`); no shared ports, no fixed paths.

## Review record

The project measures how well its review process works, so every accepted spec carries a
record of what the review found. The architect appends a `## Review record` section to the
spec in the commit that accepts the implementation:

- A line naming the models used: architect, consultant, and for the developer and tester the
  planning, working and advisor models. The developer and tester state theirs in their
  report; the architect states its own and the consultant's.
- The number of BLOCKED/amend cycles.
- One table row per problem found after the first draft: where it was found (draft review,
  implementation, tester pass, architect review, or after the push), by which role and model,
  the problem in one line, and how it was resolved. A problem is anything that changed the
  spec or the diff, or a claim in the spec that turned out false.
- The text "no problems found" when there were none. An empty record is not the same as a
  missing one.

A problem found after the push is added to its spec's record in a later commit, with the
commit that fixed it. The record describes the process, not individuals: do not rank agents
by it, and do not use it to decide that a check can be dropped without a measured run of
specs showing it found nothing.

## Modules

| Module | Owns |
| --- | --- |
| `emulator` | Screen model and query replies; `emulator/encode.rs` holds the escape-sequence encoding (the second alacritty user) |
| `prefix` | Prefix-key state machine for the attach client |
| `privilege` | Refusal to run with effective uid 0 |
| `wire` | Framing, control JSON, stream frames |
| `session` | One PTY, its child, its emulator |
| `daemon` / `client` | TCP server and the client API; `client/requests.rs` holds one typed method per control request with its reply semantics; `daemon/omp_usage.rs` holds the OMP usage cache and probe; `daemon/registry.rs` holds the session map (a leaf lock: callers filter a snapshot); `daemon/notices.rs` holds the system-notice producers (presence, peer exit, activity, heartbeat) and the one `post_system` helper; `daemon/remote.rs` holds the remote-messaging lease book (`Leases`, a leaf lock), the lease and gateway-agent views and the remote eligibility verdict; `daemon/trust.rs` holds the one table of which token role may send which request; `daemon/views.rs` holds the read-only session, team and message views with the derived per-session facts, `daemon/attach.rs` the attach stream and `daemon/bridge.rs` the OMP bridge relay; `daemon/launch.rs` holds session creation (confinement plan, Codex preparation, the background tasks) and `kill_session`, `daemon/session_request.rs` holds session request admission (the nested-confine split and every `NewSession` validation message, pure; not message admission, which is `daemon/admission.rs`), `daemon/admission.rs` message admission and cancel (`send_message`, the rate limit, the human inbound and outbound side, `cancel_message`), `daemon/reports.rs` what a session reports about itself (the prompt hook verdict, the receipt predicate and recording, quota), `daemon/serve.rs` the per-connection loop (hello, token role, the trust verdict, dispatch onto the handlers), `daemon/lifecycle.rs` `Daemon::start` and `shutdown` (the lock, `publish` and its one `rollback` of the token and address files, the background tasks, the shutdown order) |
| `bridge` | The `omp-bridge` relay between an OMP extension and the daemon |
| `channel` | The `a2amx mcp --channel` process that relays daemon deliveries to Claude Code as channel events |
| `delivery` | Ordered delivery attempts and the PTY, native, and Codex delivery channels |
| `chat` | The `ChatProvider` and `ChatWatch` traits that decouple `relay` from a specific chat backend; no policy |
| `chat_http` | Blocking HTTP transport shared by the chat clients: the `Transport` (agent, retry cap, body hint), size limit, 429 retry, error kinds; no provider names |
| `chat_ws` | WebSocket helpers shared by the chat clients: TLS connect with size limits, backoff, URL parts; no provider names or protocol |
| `discord` | The Discord side of the gateway: REST calls (channels, messages) using `chat_http`, the gateway websocket connection and its reconnect rules (`discord/watch.rs`, behind `Watch`), and the `ChatProvider` / `ChatWatch` impls; names no a2amx policy |
| `slack` | The Slack REST client, `ChatProvider` implementation (flat `<category>_<name>` public channels, workspace check in `member_count`), and the Socket Mode watch (`slack/watch.rs`, behind `Watch`); `slack/envelope.rs` decodes one envelope into a `gateway::Event`, applying the `<@ID>` mention filter and matching the configured bot allowlist; names no other a2amx policy |
| `gateway` | The chat-independent core of the remote messaging gateway: author check, channel mapping, dedup file, fixed reply lines, message splitting, bot routing and the tagged-notice limiter |
| `relay` | The `a2amx gateway run` loop: pairing, channel sync from the daemon, relay of inbound and outbound messages, member-count pause, reconnect to the daemon; uses `gateway` and `chat` (`ChatProvider` / `ChatWatch`) |
| `relay_files` | The gateway's secure files (`config/gateway.toml`, provider tokens under `config/secrets/`, `state/gateway/pairing.json`): the strict owner-only read, `TokenKind` / `token_files` / `write_token` with prefix checks, pairing validation, and atomic writes; it creates no directory |
| `gateway_proc` | The background gateway's lock (`gateway.lock`), pid file, hardened log open and readiness scan, and `gateway stop` / `status` (verified signalling) |
| `gateway_launch` | The `a2amx gateway up` launch: pre-checks (config, token, link files, `bwrap` preflight), the sandbox argument vector (`sandbox_argv`, pure over a `Layout`) and the confined re-exec of `gateway run` |
| `harness` | Harness profiles, command wiring, readiness, and peer authorization |
| `hook` | The Claude Code `UserPromptSubmit` hook adapter |
| `messaging` | Vocabulary (origins, limits, presence, states, addresses, and the typing detector `input_is_typing`, which moves to the session code in a later spec); `messaging/envelope.rs` (rendering and reading envelopes) and `messaging/validation.rs` (what names, hosts, intervals and bodies may contain) |
| `mouse` | Mouse-report parsing and the row shift or claim for client-reserved top rows (pure) |
| `names` | Generated session names (pure, ADJECTIVE-NOUN with a seeded picker) |
| `mcp` | The stdio MCP server and its authenticated agent tools |
| `omp` | The embedded OMP extension and its launch files |
| `picker` | The session picker's key parser, view model (team sections, folds, filter) and scroll window (pure) |
| `quota` | Harness quota extraction from screen, conversation state, and `omp usage` command output |
| `status` | Attach status-line formatting and status frames |
| `statusline` | The `a2amx statusline` command that Claude Code runs as its status line: it reports quota to the daemon and prints the short quota line |
| `layout` | The a2amx root directory (`~/.a2amx`, `A2AMX_HOME` or `--home`) and every path below it: `bin/ config/ state/ run/ log/`; the only place that names them (`discord_token`, `slack_bot_token`, `slack_app_token`) and the only code that creates directories under the root (`Layout::ensure`) |
| `config` | The policy files `config/daemon.toml`, `config/gateway.toml` and `config/client.toml`, each in its own submodule (`daemon_file`, `gateway_file`, `client_file`) with its key table, load, show text and commented template; `gateway_file` also holds the `Provider` type (`Discord`, `Slack`, workspace and user ID rules). `config.rs` holds what they share: the strict file read, defaults-file-override resolution (flag, environment, file, default), value validation, duration parsing and formatting, and the write-once template file |
| `store` | SQLite message and delivery-attempt persistence |
| `codex` | A session's private Codex app-server (`codex/launch.rs`), its JSON-RPC client (`codex/rpc.rs`), and the link and poller behind the Codex channel |
| `cli` | Command-line shape |
| `team` | The team file and flag formats and the up-plan (pure; the commands live in `commands`): `team/file.rs` (reading a team file), `team/confine_table.rs` (the confine tables), `team/resolve.rs` (name resolution), `team/directory.rs` (directory naming and global rules), `team/validate.rs` (session validation) |
| `grant` | Named confinement grants: the table of what each one exposes (sockets and environment names), name validation, the closest-match error and the `confine list` text (pure) |
| `suggest` | Grant detection from project markers and git remotes, and the `confine suggest` grants line (pure) |
| `attach` | The interactive attach screen: `model` (the pure `Model`: all screen state, `step`/`on_output`/`on_status`/`on_tick`/`resize` turning events into `Intent`s, plus `Viewport`, `Geometry`; no I/O, no clock), `state` (the async driver that performs intents over the daemon connection and the terminal), `input` (byte parsing helpers), `event_loop` (the select loop), `picker` (the pure `PickerScreen`) |
| `terminal` | The human's terminal: raw stdout/stderr writes, the output thread, restore-on-exit guards (`EchoGuard`, `TerminalGuard`), size and tty tests, the yes/no prompt |
| `table` | CLI text over wire views: aligned session and message tables for the list commands and the picker, and the `explain` state lines (pure) |
| `lookup` | Resolving a user's session reference (name or id) over the session list |
| `commands` | `commands::run`, the one public entry: dispatch over the parsed CLI to the command handlers, one file per responsibility (`home` root preparation, `config` for `config show`, `daemon`, `gateway`, `launch` and `grants` for starting a session, `team` with its `dry_run`, `sessions` for commands on existing sessions and messages) |
| `main` | The process entry: tracing setup, argument parsing, the root-user refusal, the final error line and exit code |

## Public repository rules

Examples and fixtures use fictional names and hosts (`host-a`, `agent-plan`,
`example.invalid`). No personal data, no real addresses, no credentials.
