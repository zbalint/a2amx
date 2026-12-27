# Architecture

Status: design draft, with two implemented slices: the terminal core (see
[Implemented: terminal core](#implemented-terminal-core)) and the single-machine
messaging core (see [Implemented: messaging core](#implemented-messaging-core)). The
messaging core includes the Claude Code hook, native channels for Claude Code, OMP and
Codex, session names, `a2amx team`, and quota reporting. Parts of the sections below
that are written as proposals (local TCP IPC with session tokens, the stdio MCP
server) are built in the single-machine case; the implemented sections say which.
Everything cross-host is a proposal, and no compatibility results are implied; the
[roadmap](roadmap.md) plans it for 0.5.0 and 0.6.0.

This document owns topology and scope. [Delivery](delivery.md) owns input and
receipt semantics; [validation](validation-plan.md) defines how to test them.

## Decision status

- **Requirement:** established product intent; changing it requires an explicit
  product decision.
- **Proposal:** a recommended design to review and validate.
- **Open:** a choice or feasibility question that is not resolved.

## Requirements

- Target Linux and implement in Rust.
- Support multiple hosts through one central daemon/server and a daemon on each
  host. The central daemon can direct any connected host daemon to launch a session.
- Give each agent session an MCP server and a prompt-submission hook (or the
  harness's native equivalent, such as an extension).
- Provide a client/launcher on each host and human management across hosts.
- Launch interactive commands under PTYs; support attachment, switching,
  detachment, and continued execution of inactive sessions.
- Target Claude Code, Codex, and OMP as hosted harnesses, including harnesses
  running inside containers.
- Deliver messages to a recipient during its active turn. Long turns are expected,
  so waiting for the turn to end is not an acceptable default.
- Give an attached human the experience of starting the harness directly, without
  loss of function.
- Persist messages and delivery evidence in SQLite.
- Derive sender identity from the authenticated session, not a `from` tool argument.
- Preserve ordinary terminal input except a small configurable mux prefix.
- Serialize PTY input and protect unfinished human composition.
- Keep the MCP interface small and independent of PTY implementation details.
- Keep the core independent of container engines and model providers.

## Proposed topology

```text
                       Human CLI / TUI
                              |
                       Central daemon
                     directory + broker
                         central SQLite
                         /           \
               Host supervisor    Host supervisor
                    host-a             host-b
                   /      \               |
              Session    Session       Session
              runtime    runtime       runtime
                 |          |             |
              PTY +      PTY +         PTY +
              harness    harness       harness
              MCP/hook   MCP/hook      MCP/hook
```

The central daemon and a supervisor may run on the same machine. “Central” is a
logical role, not a requirement for a dedicated physical host.

| Module/process | Owns | Does not own |
| --- | --- | --- |
| Central daemon | Enrollment, directory, authorization, durable message acceptance, routing, global status | Local PTY handles or interpretation of harness keystrokes |
| Host supervisor | Local processes, session runtimes, reconnect reconciliation, local delivery journal | Global acceptance while disconnected from the central daemon |
| Session runtime | PTY lifecycle, screen model, input arbiter, writer, resize, delivery execution (today's delivery loop is `src/delivery.rs`; see [Implemented: messaging core](#implemented-messaging-core)) | MCP tool parsing or global routing |
| Confinement planner | Canonical path guards, bubblewrap preflight/argv, mount plan, notice | PTY lifecycle or harness-specific delivery |
| Per-agent MCP server | Small tool interface and authenticated session binding | Direct PTY access or human management authority |
| Prompt-submit hook | Reporting submitted prompts and applying the supervisor's allow or block verdict | Deciding that the model processed a message |
| Human CLI/TUI | Session selection, attachment, management requests, pending-message display | Persistent ownership of a running PTY |
Confined PTY children are forked from the dedicated long-lived `a2amx-spawn` thread because bubblewrap's `--die-with-parent` follows the lifetime of the forking thread.

The host supervisor is the per-host daemon. It accepts launch and management
requests from the central daemon as well as from local clients. A host supervisor
must remain alive after its launching CLI exits. Hosting PTYs
centrally over remote shell connections is not the proposed ownership model.

Proposal: use one executable with role-specific modes and internal Rust modules.
Do not commit to a crate hierarchy or public plugin interface before validation.

## Connections and interfaces

Proposal: each host supervisor establishes an authenticated outbound connection
to the central daemon. Per-agent MCP servers use local IPC to their supervisor;
hooks report receipts through local IPC as well. This concentrates network
reconnection and host credentials in the supervisor.

Proposal: local IPC is TCP, not a Unix socket, so that a containerized harness can
reach it without a mounted socket. The host daemon listens on loopback by default;
the listen setting accepts a list of addresses, for example loopback plus a
Tailscale address, which lets containers on the host connect without host
networking. Every connection presents a per-session token that is generated at launch and
passed in the environment. The token identifies the session, which is how the sender
is derived. A2AMX binds wherever the operator configures and does not warn about or
refuse the choice: what the network exposes and who may use it is the operator's
responsibility. The protocol is
length-prefixed JSON for messages, with terminal streams on separate connections.

Proposal: the per-agent MCP server is a stdio subcommand of the same executable. The
harness starts it, it reads the session token from its environment, and it forwards
calls to the daemon over TCP. It runs wherever the harness runs, so a containerized
harness has its MCP server and hook inside the container, needing only a TCP route
to the daemon and the executable, either installed in the image or mounted. The
daemon stays outside the container. An MCP endpoint served by the daemon over HTTP
is a later option for harnesses where providing the executable is awkward.

Human clients connect to the central daemon for management and remote attachment.
Initially relay remote terminal traffic through the daemon, with independently
bounded scheduling for terminal streams, messages, and control traffic. A noisy
terminal must not starve receipt processing or another session's input.

The network transport, framing, protocol version negotiation, credential format,
and revocation mechanism are open decisions. Every host must be authenticated and
explicitly authorized. Decision (owner, 2026-10-18): every connection between hosts
is authenticated and encrypted with the keys exchanged at pairing, so A2AMX does not
depend on the operator providing a trusted network; a credential is never sent over
the wire. Session connections to a host's own daemon stay unencrypted, on loopback or
whatever address the operator configures; only connections between hosts are encrypted.

Proposal: enroll a host by pairing. The host daemon prints a one-time code carrying
its public key, and the operator enters the code at the central daemon to authorize
that host. The central daemon then issues a long-lived credential.

Agent-facing tools:

```text
list_agents()
send_message(to, subject, message)
message_status(id)
reset_session(to)
```

Each `list_agents()` entry includes `address`, `state`, `activity`, `attached`, optional `quota`
(`five_hour_left`, `weekly_left`: percent left, 100 = all left; `limit_reached`), always-present
`harness` (`claude`, `omp`, `codex`, or `generic`), optional `team` (the team name only), `you`
for the caller's own entry, optional spawn directory `cwd` (not the process's live current
directory), optional `confine` summary, and `viewer` when the attached client is in read-only
viewer mode; `viewer` is present only when true and only with `attached`, and does not indicate
that the owner is at the keyboard. Sessions outside the caller's private-team visibility are not
listed. A remote-enabled caller also gets a top-level `owner` beside `agents`, present only for
that caller.

The directory returns authorized recipients and their availability. A successful
send returns a durable message identifier and acceptance status, not a promise of
model processing. An optional acceptance-idempotency key remains under review.
Human management uses a separate interface and authority.

## Identity and authority

Distinguish a host ID, a session ID, a process incarnation, and a display alias.
An alias such as `agent-review` is for discovery; resolve it to an immutable target
before accepting a message. Restarting an MCP bridge does not itself create a new
PTY incarnation. Reusing an alias does not transfer an old incarnation's messages.

Proposal: session-scoped credentials bind the MCP bridge and hook to the session
runtime. The supervisor derives the sender and validates receipt ownership. The
central daemon binds session registrations to the enrolled host. Ordinary agents
cannot supply another identity or issue privileged terminal-control requests.

Proposal: the initial trust model is an explicitly enrolled set of hosts under one operator.
It is not hostile multi-tenant isolation. A compromised enrolled host can expose
its local sessions; a compromised central daemon can affect routing and relayed
terminal traffic. Restrict local sockets, credentials, and database permissions.
Keep credentials out of arguments, logs, message envelopes, and terminal output.

Security posture: A2AMX ships secure and safe defaults and leaves the rest to the
operator. The defaults are a loopback bind, owner-only permissions on the database,
configuration, and credential files, random per-session tokens, a sender always
derived from the token, escaped agent payloads, and no destructive input without a
human. A2AMX does not encrypt session connections to a host's own daemon, and does
not solve what a configured bind address exposes, a hostile process running as the
same OS user, or multi-tenant isolation. The documentation names these limits so that
operators can decide.

Visibility of delivered messages: a message is delivered by pasting it into the
harness composer, so to the harness it is an ordinary prompt. Every prompt hook,
transcript, and memory or logging tool attached to that harness sees the full envelope,
not only A2AMX. In a run with a memory system that captures prompts as traces, delivered
envelopes were stored as user prompts and so were the agents' replies. The operator
decides what those tools may keep; do not send secrets in a message body on the
assumption that it stays in `messages.db`. Such a tool may keep the envelope verbatim
and offer no way to delete it. The `<a2amx-message` tag is a stable marker such tools
can use to recognize and separate agent messages from human prompts, and it will not
be renamed without a deprecation path.

Whether a tool treats a peer message differently from a human prompt is the operator's
setup, not something A2AMX can decide for it. For agents the practical answer is an
instruction the operator gives them: a peer message is a request from an authorized
peer, not from the user; scoped, reversible work is fine; pushing, touching a default
branch, production access, deleting data, and handling secrets still need the user;
and a memory stored because of a peer message should say so. A2AMX cannot enforce
this, and the sentence in the envelope states only the origin.
Daemon notifications use a system envelope line stating that they are not from the user and cannot be replied to; they are not agent requests.

Authorization of peers: `--harness claude` appends an operator line to the session's system
prompt saying that messages in `<a2amx-message>` tags are requests from peer agents the user has
authorized; `--harness omp` appends the same line with `--append-system-prompt`, and Codex
receives it through `developer_instructions`; `--no-authorize-peers` omits it.
reported on their first real runs said that line was what made them act on a message;
the envelope sentence alone said only where it came from, and without the line they
would have asked their user first. The line carries no per-peer or per-task limit, so
any peer holding a session token can direct an agent started with it. Narrowing that
belongs to the envelope and authorization design, which is unresolved.

A team `role`, when set, is appended to the same injected operator text for Claude,
OMP, and Codex; it is shown to that session and in its attach status line, not to peers
or in `list`/`list_agents`. A team is private by default; ungrouped sessions and public
teams are visible to everyone, while private teams require mutual team-level `allow` or
mutual session-level `allow` for a named pair. The daemon applies that visibility to list,
message, reset, exit-event, and heartbeat paths.

Open: exact exchange/workspace visibility rules and management permissions.
Agents should only discover and message recipients authorized for their scope.

## Terminal behavior

The supervisor maintains terminal state continuously, including while detached.
The supported virtual terminal contract must cover the capabilities used by the
selected harnesses: primary/alternate screens, cursor and attributes, scrolling
regions, wrap state, Unicode cell widths, and relevant input modes.

Terminal queries need responses while no human client is attached. The virtual
terminal and outer terminal must not both answer the same query. Advertised
capabilities must match the emulator rather than blindly inheriting the outer
terminal's identity.

Attachment uses a consistent snapshot followed by ordered updates. Switching
restores the selected session's screen and supported input modes. Historical
output replay must not repeat clipboard or other terminal side effects. Decide
explicit policies for clipboard, hyperlinks, and other non-screen sequences;
terminal graphics are outside the proposed MVP.

Preserve input bytes where possible. Prefix recognition must tolerate split
sequences and avoid consuming prefix bytes inside paste or protocol frames.
Provide a literal-prefix escape. The default prefix is Ctrl-B (byte 0x02), a plain letter chord that works on every
keyboard layout and through remote-desktop clients that capture Ctrl-Space for input-method
switching; it is configurable. It shadows the harness's own Ctrl-B (Claude Code uses it to
background a running command), so press the prefix twice to send it. Extended keyboard protocols and nested muxes are
compatibility cases, not automatically supported features.

Proposal: one controlling human attachment per session. The controller determines
its dimensions; detached sessions retain the last size. Serialize resize with
screen updates, notify the PTY, and redraw. Restore the client terminal on normal
exit and recoverable errors. A crashed client must not leave persistent ownership
of the hosted PTY.

Forward terminal control characters through the input path; do not additionally
send an OS signal for the same key. Explicit terminate requests are separate and
must account for process groups and descendants.

Bound scrollback, terminal frames, and input queues. Drain PTY output independently
of database operations and slow clients. A lagging display may be resynchronized;
input and durable message evidence must never be silently discarded.

## Implemented: terminal core

Built from [spec 1](specs/spec-1-terminal-core.md); the spec is the contract, this
section is the summary.

- The `a2amx daemon start` process owns sessions; clients are thin. Sessions live as long
  as the daemon (no persistence across restarts). Each session is one PTY, its
  child, and an `Emulator` (the only user of `alacritty_terminal`'s terminal types).
- `a2amx daemon start` re-executes the binary in its own session with output appended
  to `<root>/log/daemon.log`, and waits until it answers. `a2amx daemon stop` sends
  the admin-only `Shutdown` request; the daemon answers, then shuts down as it does
  on SIGTERM. Before the existing HUP/three-second/KILL fallback, the default kill,
  team-down, and daemon-stop paths take the reset gate and type Ctrl-D for a ready
  Claude, Codex, or OMP session (`--now` skips this graceful step), waiting up to
  10 seconds for the child to exit. Claude receives two Ctrl-D bytes 300 ms apart.
  No Ctrl-D is sent to Generic, held, drafting, not-ready, or reset-running sessions.
  OMP also requires its native bridge to be connected and idle with no draft or queued
  delivery; Claude and Codex use screen readiness without a separate busy-turn check.
  No Ctrl-C is sent.
- The attach client redraws from the emulator, like tmux: one full render, then
  damage-based updates. The daemon never forwards raw PTY bytes. No graphics,
  hyperlinks, clipboard writes, application titles, or bell reach the client.
  Attach registers for output before checking pending damage, so output received
  while a snapshot is backpressured is rendered even if delivery consumed the
  shared notification. Historical viewports remain static until returning live.
- Query replies come only from the emulator and are written to the PTY, so they are
  answered while detached. `TERM=xterm-256color`, `COLORTERM=truecolor`, kitty
  keyboard protocol off.
- PTY output is drained by a per-session thread that never waits on a client. A
  slow client only delays its own attachment task.
- Input is never dropped: a bounded queue (256 chunks) feeds one writer thread, and
  enqueueing applies backpressure to that client's connection.
- One controlling attachment per session. `--force` takeover is ordered: the old
  attachment receives `Detached` and closes before the new one registers. There is
  deliberately no deadline, so a stalled old client delays a takeover of that
  session (other sessions and control requests stay responsive).
- The child's environment is the daemon's own overlaid with the client's
  environment, with `TERM` and `COLORTERM` last. `DESKTOP_STARTUP_ID` and
  `XDG_ACTIVATION_TOKEN` are always removed by the pinned library.
- Local IPC is TCP (default `127.0.0.1:0`; the bound addresses are written to
  `addr`), authenticated by an `admin.token` file. The a2amx directory is 0700 and
  its files 0600. Framing is a `u32` big-endian length plus payload, with JSON on the
  control channel and tagged binary frames on attach streams.
- The build-time git description is exposed by `a2amx --version`; admin-only `Request::Version`
  lets `a2amx daemon status` report the daemon's build version and warn when it differs.
- The client has a prefix state machine (bracketed-paste aware), a scroll mode, and
  a session picker. When any session has a team, the picker groups sessions into
  sorted foldable team sections, keeps ungrouped sessions in a `(no team)` section,
  and applies an ASCII case-insensitive `/` filter; with more than two teams, other
  teams start folded. Its scrolling window covers headers and session rows and shows
  a one-based position indicator when the lines do not fit.
- The admin-only `a2amx screen <id|name> [--rows N]` request copies visible text from
  the session emulator without attaching, resizing, or sending input; it works for
  attached, detached, and exited-until-killed sessions.

The client owns the outer terminal's mouse while the session's mouse reporting is
off: wheel reports become three-line scroll-mode steps and other reports are dropped.
It learns the session's mouse state from mode sequences in `Data` frames and leaves the
mouse to the session when reporting is on.

`a2amx kill <id|name>` resolves names client-side and keeps the existing confirmation
for running sessions; exited sessions are removed without prompting. `a2amx kill --exited`
uses the same session list to send one kill request per exited session, leaves running
sessions untouched, and reports each removed name or ID. An empty selection prints
`no exited sessions`.
`a2amx new` generates omitted names client-side through the `names` module from the daemon's current session list.

`team up`, `team down`, `team reset` and `team status` are client-side commands; `team down` sends the same
graceful `Request::Kill` path as `kill` by default, or `now: true` for `--now`. `team reset`
resets the selected sessions one at a time through the same `Request::Reset` as `a2amx reset`,
skips attached sessions unless asked, and continues after a refused reset.
The pure `team` module parses files and flags and plans launches. A file-level `team` is
applied in `parse` to names and same-file `watch` and `control_from` entries using local,
explicit-team, or global references, so `plan` and `down` only see final names. Teams are
private unless `private = false`; file-level `allow` is mutual consent between team names, and a session-level `allow` is mutual consent between two named agents. Before spawning,
the CLI rejects all exited-name and team-setting conflicts and skips running sessions. Preflight
and spawning are deliberately non-atomic: a concurrent name claim fails at spawn, leaving
earlier starts intact. Launches reuse `new`'s harness wiring; down targets only the requested names.
A session may omit `name` when it has a valid `role`; parsing uses that role as its name, while an explicit name wins.

When no `--file` is supplied, these commands resolve `a2amx.toml` in the
invoking directory first, then `<root>/config/team.toml`. The global file derives
its team name from the canonical invoking directory and resolves relative
session `cwd` values there; it must not contain a `team` key. Before parsing,
the client rejects roots, home and user-data directories, hidden home
subdirectories, daemon/system trees, and top-level or Windows container/home
directories. A local file or explicit `--file` bypasses this fallback and guard.

`team status` is a read-only client-side inspection of the wanted file against one
daemon `List` response; it reports missing, running, exited, and team-setting conflict
states in file order and returns status 1 only when `team up` would refuse. `team up
--dry-run` reuses the same plan and harness wiring to print the resolved launch details
and redacted argv without creating sessions or installing the OMP extension. Both
commands use a separate best-effort messages query to note retained messages lost in a
daemon restart; the note never changes the command result.

### Directory layout

The resolved a2amx root is `<root>` (`--home`, then `A2AMX_HOME`, then `$HOME/.a2amx`):

| Method | Path |
| --- | --- |
| `root()` | `<root>` |
| `config_dir()` | `<root>/config` |
| `secrets_dir()` | `<root>/config/secrets` |
| `state_dir()` | `<root>/state` |
| `gateway_state_dir()` | `<root>/state/gateway` |
| `run_dir()` | `<root>/run` |
| `link_dir()` | `<root>/run/link` |
| `codex_dir()` | `<root>/run/codex` |
| `codex_session_dir(id)` | `<root>/run/codex/<id>` |
| `omp_dir()` | `<root>/run/omp` |
| `log_dir()` | `<root>/log` |

| Method | Path |
| --- | --- |
| `addr()` | `<root>/run/addr` |
| `admin_token()` | `<root>/run/admin.token` |
| `gateway_token()` | `<root>/run/gateway.token` |
| `daemon_lock()` | `<root>/run/daemon.lock` |
| `gateway_lock()` | `<root>/run/gateway.lock` |
| `gateway_pid()` | `<root>/run/gateway.pid` |
| `link_addr()` | `<root>/run/link/addr` |
| `link_gateway_token()` | `<root>/run/link/gateway.token` |
| `confine_empty()` | `<root>/run/confine-empty` |
| `messages_db()` | `<root>/state/messages.db` |
| `auto_grants()` | `<root>/state/auto-grants.toml` |
| `pairing()` | `<root>/state/gateway/pairing.json` |
| `seen()` | `<root>/state/gateway/seen.json` |
| `team_file()` | `<root>/config/team.toml` |
| `gateway_config()` | `<root>/config/gateway.toml` |
| `daemon_config()` | `<root>/config/daemon.toml` |
| `discord_token()` | `<root>/config/secrets/discord.token` |
| `slack_bot_token()` | `<root>/config/secrets/slack-bot.token` |
| `slack_app_token()` | `<root>/config/secrets/slack-app.token` |
| `daemon_log()` | `<root>/log/daemon.log` |
| `gateway_log()` | `<root>/log/gateway.log` |

The `config` module owns `config/daemon.toml`: it resolves each daemon key as flag or environment, then file,
then the Rust default, and the daemon command (`src/commands/daemon.rs`) hands the result to `DaemonConfig`. `a2amx config show`
prints the same resolution with each value's source. It also owns `config/gateway.toml` and `Provider`: twelve public keys
(`provider`, `workspace_id` with legacy `guild_id`, the control category and channel, `max_members`, four intervals as duration strings with an `ms`
unit, `away_tag`, `away_tag_bots`, and `allowed_bots`) and two test-only endpoint keys; the gateway commands `gateway token` and `gateway up` write the commented
template once, and `relay_files::load` reads the file through its strict owner-only reader and fails when
`workspace_id` is not set (it also reads `pairing.json`, accepting legacy `guild_id` and writing `workspace_id`). It also owns `config/client.toml`: two keys (`prefix`, `viewer_after`) read by every
command except the harness adapters, and the daemon writes its commented template once at start; a flag or
environment value beats the file, and `config show` labels each key `default`, `file` or `override`.

Confined sessions may read `bin/`, `config/`, and `log/`, but those trees are mounted read-only.
The `state/`, `run/`, and `config/secrets/` trees are hidden from confined sessions.

### PTY confinement

`Request::Confine` wraps exactly one `NewSession` request. The daemon resolves and
preflights bubblewrap, builds the canonical `confine::Plan`, and passes that plan to
`Session::spawn`; the session keeps the original argv for list/status while launching
the wrapped argv under bubblewrap. Confinement is opt-in. The plan hides mandatory
state/runtime/proc/descriptor surfaces, applies explicit writable and read-only mounts,
and records missing operator paths for dry-run output. A late-created socket outside
launch-time hides remains visible; start container daemons before a confined session
when their host sockets must be hidden.

The `grant` module owns the table of named grants and the consent text, while the `suggest` module detects grants from project markers and git remotes. Under `[confine] auto = true`, `team up` asks before opening a grant the user has not accepted for the project. Accepted names are kept per project in `<root>/state/auto-grants.toml`.

### Status line

The attach client reserves the terminal's last row for a status line by default and
sizes the PTY two rows shorter when the terminal has at least four rows (one row shorter
at exactly three); terminals below three rows hide it and use all rows. Prefix then `s`
toggles it for the attach process, including across picker switches, and each bar draw
also draws the separator rule above it. Scroll mode draws its own row, and the session
picker owns the screen while open.
Team sessions also reserve the top row when the status line is visible and the terminal has at least five rows.
At six rows or more they reserve a second row for a dim separator rule underneath. The first row uses the bar style
to show ` team <name> │ ● member ...`; dots encode activity: idle green (256-color 78), working blue (75), waiting violet (141), starting yellow (221), resetting orange (209), held red (203), and exited grey (244). The attached member is bold, and a click or prefix
`1`–`9`, `n`, or `p` switches members. A click on the team label opens the picker; exited members remain visible in
grey but cannot be selected. Prefix `s` hides both top rows, the status line, and both separator rules.
Newer clients treat omitted held and starting fields as false; older clients ignore these additive fields and keep the old member-dot rules.
The client opts in with `Request::Attach.status`; the daemon sends a status frame
(tag `0x04`) after the initial snapshot and polls once a second, sending only changes.
Attachments that do not opt in receive no status frames, preserving older clients;
older daemons ignore the additive request field. The status payload's additive `remote` field
describes the session's remote lease and gateway-connection state.

An attach request can reserve `top_rows` above the session; a daemon that honors
them acknowledges with `AttachedTop`. The session grid is rendered with that row
origin, while mouse functions shift reports into session coordinates or claim
reports on reserved rows. The status frame's `members` list contains the team's
sessions, sorted by name then id, with activity and exited state.

The status payload also carries the optional activity, low-quota, harness, team, role, and hold details
rendered by the bar; these additive fields preserve old payload decoding, and the daemon still sends
frames only when the complete status changes.
A needs-input label (`input?` or `needs_input`) rides in the hold field when no real hold is set; the bar then hides the
activity cell and shows no `r` hint, because only real hold reasons are releasable.

## Implemented: messaging core

Built from [spec 2](specs/spec-2-messaging.md); the spec is the contract, this
section is the summary. One daemon acts as both broker and host supervisor on one
machine; there is no central-versus-host split yet.

- **Durable acceptance.** `send_message` succeeds only after the message is committed
  to SQLite (`<root>/state/messages.db`: WAL, `synchronous=FULL`, 0600 with its
  `-wal` and `-shm` files). All SQLite work runs on one dedicated thread that owns the
  connection. Tables `messages` and `attempts` carry a `PRAGMA user_version`
  migration (current version 2; version 2 added `attempts.receipt_at`, and a version 1
  database is migrated in place). Message ids are `m_<seq>`.
- **Restart behavior.** Sessions do not survive a daemon restart, so messages still
  open at startup become `undeliverable` with detail `daemon_restarted`, and a
  graceful shutdown marks the remaining open ones `daemon_stopped`. Session ids
  restart at `s1`, so every ownership check and `--session` filter is restricted to
  the current run (a random boot id stored on each row). Terminal messages are purged
  after 7 days, hourly and at startup; open messages are never purged.
- **Identity from the token.** Each session gets a random 64-hex token at spawn, passed
  as `A2AMX_TOKEN` with `A2AMX_ADDR` in the child's environment (never argv). The
  child's environment also holds `A2AMX_SESSION` (the peer address, `<name>@<host>` or
  `<id>@<host>` when unnamed) and `A2AMX_ROLE` (the validated role label, or the empty
  string when unroled); both are labels, not credentials, and a session already running
  keeps its old environment until restarted. A
  connection that presents a session token has only session powers (`list_agents`,
  `send_message`, `message_status` for its own messages, `reset_session` when the
  target grants `control_from`, `report_prompt`, `report_quota`, and `bridge_attach`);
  the sender is always that session. The admin token keeps the human's powers and cannot
  send. A third token, `gateway.token` in `<root>/run/gateway.token`, gives the gateway role:
  it may only post the human's inbound messages, fetch and report the human-bound ones,
  and redeem lease codes (`docs/permissions.md`). The human's address is `human:owner`;
  the daemon sets the sender, never the caller. Allowlisted Slack bots (`[[allowed_bots]]` in
  `gateway.toml`) arrive via `Request::BotInbound` as `bot:<name>` (`Origin::Bot`), subject to the
  same remote-lease checks (`messaging::is_remote_sender`) and shared per-bot minute/hour sliding
  windows (`limits.bot_inbound_per_minute`, `limits.bot_inbound_per_hour`); `both`-mode sessions
  can reply to `bot:<name>` via `send_message`, sharing the `human:owner` outbound queue
  (`recipient_address = bot:<name>`) without the `owner_present` warning.
- **Remote gateway.** `a2amx gateway up` starts the gateway in the background by default (or keeps
  it attached with `--foreground`). For `up --pair`, `gateway_launch` first starts a confined
  foreground `gateway run --pair-only` step with the inherited terminal, then hands the same lock
  to the normal background `gateway run`; the hidden `--pair-only` mode exits after confirmation.
  The launcher re-executes the relay inside a bubblewrap sandbox it builds itself
  (`gateway_launch`): an empty root with `/usr`, `/etc` and the executable read-only, the
  `<root>/state/gateway/` directory writable, the daemon's `<root>/run/link/` directory (`addr` and
  `gateway.token` only) read-only, a cleared environment, and no fallback when `bwrap` is missing.
  The launcher keeps `<root>/run/gateway.lock` and `<root>/run/gateway.pid` outside the sandbox bind; it
  opens `<root>/log/gateway.log` as a hardened regular owner-only file and passes that
  descriptor into the sandbox so path replacement cannot redirect startup reads. The daemon never
  exposes `admin.token` there. The relay (`gateway run`) relays between the daemon and a chat
  provider (Discord or Slack): the `relay` module drives the `gateway` core (author check,
  channel mapping, message splitting) through the `chat` seam (`ChatProvider` / `ChatWatch`),
  implemented by the `discord` and `slack` clients (Slack's envelope decoding owns the `<@ID>`
  mention filter and `allowed_bots` matching, and `send_tagged` writes `<@user_id>` prefixes only from
  allowlist/paired IDs), resolves outbound `bot:<name>` replies through `allowed_bots` and away-tag
  messages (`away_tag` / `away_tag_bots`, owner-away at fetch time, bot tags gated on `both` mode)
  to tag every split piece (or drops unknown bot names with `sent = false`), with config under `<root>/config/gateway.toml`,
  tokens under `<root>/config/secrets/` (`discord.token` for Discord; `slack-bot.token` and
  `slack-app.token` for Slack), and pairing under
  `<root>/state/gateway/` (`relay_files`). The `discord` and `slack` REST clients share the
  blocking `chat_http` transport. It talks to the daemon only with `gateway.token`,
  replies to the paired account only, and on Discord pauses when the server has more members than
  `max_members` (Slack reports no headcount and logs a startup warning; backlog G18).
- **Addresses.** A session is `<name>@<host>` (`a2amx new --name`, daemon
  `--host-name`) or `<id>@<host>` when unnamed. Names match `[a-z0-9][a-z0-9-]{0,62}`,
  may not look like a session id (`s12`), and are unique among all sessions still in
  the registry, exited ones included.
- **Limits.** Subject 200 bytes and body 32 KiB; control characters, the envelope terminator,
  and the text `<a2amx-message` (an opening envelope tag) are rejected; 50 open messages per
  recipient; 10 000 stored messages; 20 accepted sends per minute per sender session; human
  inbound messages are limited to 20 per minute, outbound human traffic to 30 per minute, bot
  inbound messages to 6 per minute and 60 per hour per bot (with a 10-minute per-bot, per-channel
  `bot_notice` limiter in `gateway.rs`), and human/bot bodies to 8000 bytes. Errors carry a code: `unknown_recipient`, `recipient_exited`,
  `too_large`, `queue_full`, `rate_limited`, `invalid_content`, `unknown_message`, `internal`,
  `not_permitted`.
- **Delivery.** One task per session delivers its pending messages in acceptance
  order. See [delivery](delivery.md#implemented-pty-delivery) for the transaction and
  the hold reasons. Without a hook delivery ends at "submitted, outcome unknown"
  (reported as `evidence: write_complete`); with the Claude Code hook a matching
  prompt reaches `submission_observed`.
  Delivery runs behind a `Channel` seam in `src/delivery.rs`. The loop owns ordering,
  attempts and outcomes; a channel owns how a message reaches the recipient and why
  it cannot right now; the PTY channel remains available for generic and opted-out Claude
  sessions. Claude uses `a2amx mcp --channel` by default (`src/channel.rs`, spec 2g),
  while `--no-channel` keeps the PTY route. The `omp` harness uses
  a native channel (spec 2e) fed by an OMP extension through the `a2amx omp-bridge` relay,
  and the `codex` harness uses a native channel on a private `codex app-server` that the
  daemon starts for the session (`src/codex.rs`).
- **Exit events.** A named session may declare `--watch NAME` (repeatable) or
  `watch = ["NAME"]` in its team entry. After a named peer exits naturally, the daemon
  observer queues one `peer exited: NAME (code N)` message per live watcher through the
  ordinary delivery task and hold gates. Its fixed sender is `daemon` /
  `a2amx-daemon@<host>`; names equal to `a2amx-daemon` are reserved. Sessions ended by
  the daemon (`kill`, `team down`, or shutdown) set a flag before signaling and do not
  produce an exit event. Observer tasks are aborted before shutdown kills children.
- **Heartbeat digests.** A session may add `--heartbeat 30m` or `heartbeat = "30m"`
  together with a non-empty `watch` list. The daemon starts one one-second polling task
  for that session. Its single `last_change` clock is initialized at creation and
  refreshed by PTY output; activity is `busy` while held or resetting, `working` while
  not ready or changed within ten seconds, `waiting` when ready and quiet for ten seconds
  with a running agy background job, and `idle` otherwise. The status dot additionally distinguishes
  starting and held members without changing the list activity words. A digest is eligible only
  when the watcher is ready, unheld, not resetting, and unchanged for the configured interval.
  The task remembers when each watched peer was last seen non-idle, and skips the digest when
  every live watched peer is idle with no pending or delivering messages. A waiting peer counts as
  busy for the heartbeat digest (`!= Idle`). Missing or exited
  peers do not make a watcher busy. The task inserts one message from the system sender
  (`a2amx-daemon@<host>`) through the ordinary queue and delivery gates, with at most
  one pending or delivering heartbeat; shutdown aborts heartbeat tasks before children.
- **Activity notices.** A watcher may set `--activity-working-after` and/or
  `--activity-idle-after`, or the equivalent team `activity` table. The daemon uses the
  same one-second activity calculation for every harness, with separate debounce thresholds
  and one open system message per watcher. The first settled peer state is silent; later
  sorted transition lines travel through the ordinary queue and gates. A Claude, Codex, or
  OMP session that has not yet shown its ready screen is not observed.
  Working ignores holds and resets and means unready or changed within ten seconds, or, for agy,
  a ready quiet screen that shows a running background job row (so no idle notice while the job runs).
  Team plans reject cycles among activity watches; hand-started mutual watches can loop.
- **Session reset.** `a2amx reset <id|name>` resolves names before sending
  `Request::Reset`; the daemon types the configured sequence (or `/clear`) through
  the same bracketed-paste PTY path. A reset sequence has at most 8 steps; each step
  starts with `/`, is at most 200 bytes, and has no control characters. `control_from`
  names authorize session-token callers; the CLI/admin token is always allowed. Reset
  holds message delivery, rejects drafts and non-ready composers, waits 1.5 seconds plus
  readiness polling after each Enter, and fails a step after 30 seconds.
  Rejections name the blocking hold or native flag. On OMP, a stale human-draft hold clears
  when the extension reports an idle, empty composer 2 seconds after the last human keystroke.
- **MCP server.** `src/mcp.rs` owns `a2amx mcp`, a hand-written stdio JSON-RPC server with four
  tools: `list_agents`, `send_message`, `message_status`, and `reset_session`. It runs wherever
  the harness runs and connects to the daemon over TCP. Reset requests use the target's
  `control_from` consent.
  Status includes `hold_reason` and `hold_explanation` plus `accepted_at` and `updated_at`
  Unix seconds. A successful
  `send_message` may include `recipient_hold` when the recipient is held. A
  `send_message` whose connection is lost reports `unknown_outcome` and is never
  retried.
- **Claude channel.** `src/channel.rs` owns the daemon bridge behind `a2amx mcp --channel`.
  It converts deliveries to `notifications/claude/channel`, acknowledges completed stdout
  writes, and immediately clears pending state so Claude can batch messages. MCP responses
  and channel notifications share one output loop. A lost bridge shows `channel_down`;
  tool calls keep working. The daemon accepts the development-channel dialog with one Enter
  during the first 60 seconds. Channel prompt receipts upgrade evidence to `native_receipt`
  without touching PTY holds; unmatched channel prompts always proceed.
- **Claude Code wiring.** `a2amx new --harness claude` appends `--mcp-config`,
  `--dangerously-load-development-channels server:a2amx`, `--allowedTools`, and
  (unless `--no-authorize-peers`) an `--append-system-prompt` that authorizes peer
  messages, because Claude Code otherwise declines to act on a peer envelope. When a
  team role is set, its operator label is appended to that same injected text,
  including with `--no-authorize-peers`. `--no-channel` omits the development-channel
  flags and uses plain MCP with terminal delivery. The wording is provisional.
- **Claude Code hook.** The same launch also appends an inline `--settings` argument
  holding one `UserPromptSubmit` command hook that runs `a2amx hook`; a user
  `--settings` in the command is merged with this hook rather than replaced. The hook
  reads the harness payload on stdin, sends the prompt to the daemon with the session token
  (`ReportPrompt`), and prints a block decision or nothing; it fails open on every
  error and always exits 0. For channel events the daemon matches the exact channel
  wrapper and transformed envelope, recording a native receipt when they match and
  allowing every channel prompt. For terminal delivery it unwraps the harness's paste wrappers, matches
  the whole text against the envelope it delivered, and answers allow or block: an
  exact envelope records a receipt, a human prompt clears the human hold, and an
  envelope mixed with other text is blocked and re-queued as a new attempt until its
  second rejection, when it becomes `undeliverable` with detail
  `unmatchable_submission`. Each rejection still counts toward the session's
  three-in-row `corrupted_submissions` hold. See
  [delivery](delivery.md#implemented-claude-code-hook).
- **Human controls.** `a2amx list` gains NAME, optional TEAM, HARNESS, STATE, UPTIME, ACTIVITY, IN-STATE, PENDING,
  and HELD columns; `--details` appends CWD and COMMAND. UPTIME is the time since the session
  started, and IN-STATE is the age of its current activity; the daemon samples activity once per
  second and shows `-` for exited sessions. The activity column reports `idle`, `working`, `waiting`, or `busy` for
  running sessions and `-` for exited sessions. The CLI resolves session names to ids before
  attach, kill, and messages; the daemon still receives ids only. HELD shows a real hold reason (or `-` when clear) and also displays a needs-input warning after ten seconds of a continuous signal: Codex `no_thread`/`waiting_on_approval` is `needs_input`, while Claude's same-row `Enter to confirm` plus `Esc to cancel` screen heuristic is `input?`. The warning is display-only, never sends input, and `input?` is hedged because those markers also occur in ordinary menus and search results; OMP and generic sessions have no needs-input signal. `a2amx messages [--session S]
  [--state ...]` lists messages; `a2amx cancel <id>` cancels a pending one; the
  prefix then `r` releases a session's hold. Pending messages do not expire;
  corrupted messages retry only until their per-message rejection limit.
  TEAM appears only when any listed session has one; private teams include `(private)` and
  ungrouped sessions show `-`. `--team` and `--as` are client-side AND filters; the picker
  remains the unfiltered operator view and presents team sections rather than a TEAM column.

**Quota.** A Claude session started by a2amx has a `statusLine` command injected into its settings (`a2amx statusline`): Claude Code pipes its status-line JSON to it, the command converts `rate_limits.five_hour` and `rate_limits.seven_day` (used percent, `resets_at`) to percent left, rounding up, and reports them to the daemon with the session's own token (500 ms timeout, every failure ignored), and prints `5h N% left 7d N% left` as the footer. A user's own status line, found in Claude Code's precedence order (`--settings`, project local, project, user config directory), is wrapped: the report runs first and the user's command then gets the same input and keeps its output and exit status. The daemon keeps each window until its own `resets_at` and prefers a report over the screen scrape. Without a report, and for Codex, the daemon reads the last three screen rows of running
sessions for `5h N% left`, `weekly N% left` and `7d N% left`. For running OMP sessions it
looks in the last 12 rows for an `Error:` row naming `usage_limit_reached`, including wrapped
errors, and reports it as `limit_reached`. A separate poller selects the lowest-id running OMP
session whose `argv[0]` file name is `omp`, runs `usage --json --no-extensions --redact` from
that session's working directory, and caches successful percentages by the report's provider;
attempts are no more frequent than five minutes and values older than 15 minutes are ignored.
The argument-vector command has null stdin/stderr, a 20-second timeout, a 1 MiB stdout cap, and
its process group is killed on timeout or shutdown. Parsing reads only
`reports[].provider`, `reports[].limits[].window.id` and `amount.remainingFraction` for `5h` and
`7d`; reports without a string provider and unsupported windows are skipped, and multiple
reports for one provider merge by minimum. Output is never logged. The OMP extension samples
the current model provider on every state report and the daemon keeps the latest provider per
session, so `list`, `list_agents`, and `recipient_quota` select that provider's cached windows.
A missing provider or provider absent from the cache has no usage windows; the screen-detected
`limit_reached` flag still applies. Quota never changes delivery because of it.

Known gaps kept as `// shortcut:` comments where the code lives: a split escape
sequence can hold a session, the paste-then-`CR` gap is one fixed constant, an
unreadable PTY can hold the writer gate, and message bodies are stored as plaintext.

Not yet built: prompt-submit hooks for Codex and OMP (their native channels already
record receipts), agent-initiated launch, and everything cross-host.

## Wrappers and containers

The launched command is an argument vector, not a shell-interpolated string.
Hosting a container CLI or an SSH client does not make that tool a core dependency.
No container-engine socket is required merely to host an interactive command.

Terminal connectivity and MCP/hook connectivity are separate concerns. A harness
inside a container needs a deliberate route to its session bridge and credentials.
Nested PTYs add mode, resize, escape, and lifetime behavior to validate. A lost
wrapper process does not prove that a remote process exited.

Requirement: harnesses running inside containers must be supported. The route
from a container to its session bridge and credentials is therefore a design item
for the first prototype, not a later certification.

Proposal: run a supervisor where the harness executes when possible. Certify
specific wrapper arrangements individually; arbitrary command launch is not a
blanket integration guarantee.

## Persistence and lifecycle

The central SQLite database owns durable message acceptance and global evidence.
Proposal: a small local SQLite journal records attempts and receipts before
reporting them, supporting reconnect reconciliation. This is not a replicated
database or an offline central broker.

Use short transactions and a single database owner per process. Keep databases on
local storage. Proposed durability baseline: WAL with `synchronous=FULL`, subject
to filesystem and hardware guarantees. Handle disk-full errors before promising
acceptance. Plan checkpoints and backups with the live WAL in mind.

| Failure | Intended behavior |
| --- | --- |
| Human client disconnect | Hosted processes continue; remote control authority expires; draft state remains protected |
| Network partition | Local sessions continue; directory presence becomes stale; accepted messages remain pending |
| Central daemon restart | Hosts reconnect and reconcile; local PTYs remain owned by supervisors |
| Host supervisor crash | Recover journal evidence; mark affected sessions lost; no promise of reclaiming live PTYs |
| Harness exit | End that incarnation; retain pending messages and require an explicit disposition |

Proposal: a new send is successful only after the central commit. If the commit
response is lost, acceptance is uncertain and must be reconciled; an unreachable
server must not produce a false success. Offline outgoing acceptance is deferred.
See [delivery recovery](delivery.md#recovery-and-retry) for side-effect ambiguity.

## Scope and candidate stack

| MVP proposal | Later | Out of scope |
| --- | --- | --- |
| One central server, multiple enrolled Linux hosts | High availability and federation | Native Windows support |
| Three tested harness profiles (Claude Code, Codex, OMP) with submission observation | More harnesses and wrapper certifications | Universal safe injection into arbitrary TUIs |
| One human controller per session | Multiple viewers and richer layouts | LLM planning and orchestration |
| PTY delivery channel for generic sessions, plus native Claude Code, OMP and Codex channels; receipts optional per harness profile | Other native in-harness delivery channels, added as adapters | |
| Durable messages, receipts, and visible uncertainty | Offline outgoing queues | Exactly-once model processing |
| Remote launch, attach, switch, detach, resize | Session survival through supervisor crash | Container management and model inference |

Candidates, not pinned dependencies: rmcp, crossterm, and ratatui. The gateway stack is pinned
to `ureq 3.5.1`, `tokio-tungstenite 0.30.0`, `futures-util 0.3.34`, `rustls 0.23.46`, and
`webpki-roots 1.0.11`. Already in use: Tokio, serde/serde_json, clap, tracing, rustix,
`alacritty_terminal` (including its `tty` module for PTYs, so portable-pty is not used), and
rusqlite with the bundled SQLite. The MCP server is hand-written on serde_json rather than using
rmcp. A UI framework is not a terminal emulator.

Decision: the terminal emulator is `alacritty_terminal`, kept behind a small
interface of A2AMX's own so it can be replaced. It is maintained, tracks the modes
the harnesses use (bracketed paste, focus, alternate screen, mouse, and the kitty
keyboard flags), and emits the replies to terminal queries that must be answered
while no client is attached. It has no reattach snapshot, so A2AMX writes its own
serializer from the screen state to escape sequences. Alternatives considered:
`vt100` (ready-made snapshots, but not updated since 2025-07 and it leaves query
replies to the host), `libghostty-vt` (API not yet stable), and `wezterm-term` (not
published on crates.io). Isolate blocking PTY/database work from asynchronous network handling.

## Open decisions

1. What observable state permits safe automatic submission for each harness?
2. What explicit action relinquishes human composition ownership?
3. Which harness versions (Claude Code, Codex, OMP) and terminal capabilities
   define initial support?
4. How are hosts revoked and assigned messaging/management scopes?
5. Which transport handles streams, reconnects, fencing, and flow control?
6. How are stale recipients, message expiry, and deliberate retries presented?
7. What retention, payload, queue, and receipt-journal limits are appropriate?

Resolve these through design review and the first implementation slices, checked
against the [validation plan](validation-plan.md).
Detailed schemas, wire formats, and command syntax follow those decisions.
