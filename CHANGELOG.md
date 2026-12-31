# Changelog

All notable user-visible changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The full history is in `git log`.

## [Unreleased]

### Added

- Optional away tags: with `away_tag = true` in `gateway.toml`, a chat message to `human:owner` posted while the sending session's owner is away starts with the paired user's tag, followed by the tags of the bots named in `away_tag_bots` (names from `[[allowed_bots]]`, placed before them) when the sender can also receive remote messages (remote mode `both`). Off by default; not available on Discord. `HumanOutboundMessage` gains `owner_away` and `sender_receives`, and `ChatProvider::send_tagged` takes a list of user IDs (additive wire change).
- A session can reply to an allowlisted Slack bot with `send_message(to="bot:<name>")`: the gateway posts the message in the sending agent's own channel with the bot's `<@user_id>` tag. The sender must be a confined session with remote mode `both`; a bot reply counts against the sender's and the human outbound rate limits and carries no `owner_present` warning. A bot message's envelope now ends `To reply: send_message(to="bot:<name>")`. `HumanOutboundMessage` on the gateway wire gains a `to` field (defaulting to `human:owner`).
- Slack bots can message sessions: `[[allowed_bots]]` tables in `gateway.toml` (`name` and the bot's Slack `user_id`, Slack only, up to 16, placed last in the file) let a named bot reach a leased session as the sender `bot:<name>`. A bot message carries no more authority than a phone message (it is never approval to change the default branch, use production, handle secrets or delete data). Each bot has one shared budget, `limits.bot_inbound_per_minute` (default 6) and `limits.bot_inbound_per_hour` (default 60) in `daemon.toml`, as sliding windows; a message over the budget is refused and the gateway posts a fixed line that tags the bot, at most once per bot and channel every 10 minutes. The daemon gets a gateway-only `BotInbound` request (additive wire change). On Slack, a message that mentions another user and not the a2amx bot is no longer delivered to the session. Thread replies are still ignored (backlog G22).
- Slack as a second remote messaging provider (`provider = "slack"` in `gateway.toml`): the gateway relays over Slack Socket Mode with flat public channels `a2amx_control` and `<team>_<agent>`. New secret files `config/secrets/slack-bot.token` (`xoxb-`) and `config/secrets/slack-app.token` (`xapp-`), stored with `a2amx gateway token` and the new `a2amx gateway token --app`; the sandbox binds the active provider's token files. `max_members` is not enforced on Slack yet. A `pairing.json` made for another provider or workspace is now refused with a message to delete it and pair again. See `docs/remote-messaging.md`.
- Every session's environment now carries `A2AMX_SESSION` (its address, `name@host` or `id@host`) and `A2AMX_ROLE` (its role label, empty when it has none), set by the daemon. A session that is already running keeps its old environment until restarted. A Codex session's role is now also visible in its environment; it was hidden before.
- **Breaking for mixed versions:** a new activity word, `waiting`, in `a2amx list`, `a2amx explain`, the `list_agents` tool, the attach status line (violet) and the activity notices. An agy session that ended its turn while a background job runs (a row `  ● [HH:MM:SS] <command> running` below its composer) is `waiting`, not `idle`, and sends no idle notice until the job ends. The client and the daemon must be upgraded together: an older client cannot read the new value on the wire. Other harnesses are unchanged.

### Changed

- **Breaking:** a message to `human:owner` is no longer refused with `owner_present` while the owner is attached to the sender's session or inside the `owner_away` grace period. The message is accepted and queued, and the `send_message` result carries an `owner_present` warning text instead. The error code `owner_present` is removed.
- The gateway config names its workspace `workspace_id` and has a new `provider` key (`discord`, the default, or `slack`). The old key `guild_id` still loads in `gateway.toml` and `pairing.json`, so an existing setup needs no change. **Breaking in one direction:** a `pairing.json` written by this version uses `workspace_id`, which an older a2amx cannot read. A file that sets both `workspace_id` and `guild_id` is refused. `a2amx config show`, the written `gateway.toml` template and the `gateway up` "not set" error use the new key.

- The CodeScene step of `scripts/prepush-fast.sh` now compares against the merge-base with `origin/master`, so a finding that was already pushed stays listed until it is fixed (it used to compare against the previous push and hide it). `CODESCENE_BASE` overrides the base. A failure of `cs` or of its output is now an error; findings stay advisory and never fail the script or CI. CI no longer sets `CODESCENE_BASE`.

- The activity notices no longer watch a session while it is starting: a Claude, Codex or OMP session that has not yet shown its ready screen is not observed, so starting a team no longer produces `idle (was working)` notices for peers that did no work. A `working_after` below ten seconds can still announce the screen drawn when the session becomes ready. Agy and generic sessions are unchanged. This is not a breaking change.

- The activity notices ignore a peer's reset and the ten seconds after its first ready screen or the end of a reset. Short `working_after` and `idle_after` values no longer announce a start or a reset as work. A Generic session is unchanged. The `starting` flag in `a2amx list` is unchanged.

- A new session whose own name is invalid now reports the invalid name before any other request error except the nested-confinement and size checks (reset steps, watch lists, heartbeat, activity, team, role and the running-team conflict used to be reported first). Error texts are unchanged.

- Starting a confined session no longer changes the permissions of a harness data directory or an OMP SQLite sidecar file that already exists. It used to set them to 0700 and 0600, following symlinks, before the confinement checks ran. Missing directories and sidecars are still created private, a data directory that is a link keeps working as the confinement checks decide, and a dangling link at a data directory is now refused with the confinement message instead of a raw `File exists` error. A data directory that exists without the owner write bit is no longer repaired.

- Starting a confined session now refuses a harness data link that the confinement plan rejects (for example `~/.omp/agent` linked to the a2amx state directory) before creating any data directory or SQLite sidecar through it. The refusal text is unchanged; before, the directories and sidecars were created first and the plan refused afterwards.

### Fixed

- A daemon start right after a daemon stopped is no longer refused now and then with "another a2amx daemon is running" while a child of the old daemon was still starting.
- With Codex 0.180.0 a Codex session took one message and then held every later one as `app_server_down` until it was restarted. Delivery is now confirmed with `thread/turns/list`, and a failing confirmation no longer marks the app-server down. The first app-server poll or confirmation failure is logged as an error.
- `a2amx daemon start --foreground` now installs its SIGTERM and SIGINT handlers before it prints `listening on`. A stop signal sent as soon as the line appears, or while writing it is blocked, shuts the daemon down cleanly; before, it could kill the daemon without cleanup or be lost and leave it running.

### Removed

- **Breaking:** the one-time move of the old state directory (`~/.local/state/a2amx`) into `~/.a2amx` is gone, together with the old-layout warning for an explicit home. Upgrade from a version before 0.4.0 through 0.4.0, or move the files by hand.

## [0.4.0] - 2026-11-22

### Changed

- **Breaking:** everything a2amx keeps now lives under one root directory, `~/.a2amx` (or `A2AMX_HOME`, or `--home`), in the subdirectories `bin/`, `config/`, `state/`, `run/` and `log/`. The daemon's files moved from `~/.local/state/a2amx`: the team file is `config/team.toml`, the gateway's files are `config/gateway.toml`, `config/secrets/discord.token`, `state/gateway/pairing.json` and `state/gateway/seen.json`, the message database is `state/messages.db`, the address and token files are in `run/`, and the logs are in `log/`. `XDG_STATE_HOME` and `A2AMX_INSTALL_DIR` are no longer read: `A2AMX_HOME` moves the whole tree, the binary included. A confined session sees `bin/`, `config/` (without `secrets/`) and `log/` read-only; `state/`, `run/` and `config/secrets/` are hidden. The first `daemon start`, `gateway token` or `gateway up` moves the old data (see the next entries).
- The daemon reads its policy from `config/daemon.toml`. The daemon writes the file once, with every key commented out, and never rewrites it; a restart applies changes. Eleven keys are configurable: `listen`, `host_name`, `owner_away` and, under `[limits]`, `max_pending_per_recipient`, `rate_per_minute`, `human_inbound_per_minute`, `human_outbound_per_minute`, `max_stored_messages`, `retention`, `lease` and `code_ttl`. Durations are strings such as `60s`, `10m`, `24h` or `7d`. The precedence is flag, environment, file, default; `--listen`, `--host-name`, `--owner-away-secs` and `A2AMX_OWNER_AWAY_SECS` keep working and win over the file. An invalid file (unknown key, zero counter, duration outside `1s..3650d`, a file over 64 KiB, a non-regular file) makes the daemon refuse to start and name the problem. The default of `--owner-away-secs` now comes from the file, then 60 seconds; a value above `3650d` is rejected. This is not a breaking change.

- **Breaking:** the gateway reads its settings from `config/gateway.toml` through the same loader as the daemon. The four intervals are duration strings and are renamed: `sync_ms`, `idle_ms`, `member_check_ms` and `reconnect_ms` become `sync`, `idle`, `member_check` and `reconnect` (for example `sync = "15s"`); the old names are rejected as unknown keys. Durations accept an `ms` unit (`250ms`); `daemon.toml` durations must still be whole seconds. `max_members` must be at least 1, and a missing `guild_id` is an error naming the file and the key. `gateway token` and `gateway up` write the file once with every key commented out and never rewrite it. `api_base` and `gateway_url` stay accepted but are test-only and are not shown. The file must still be owner-only (mode `0600`).

- The attach client reads its settings from `config/client.toml`: `prefix` (`"C-b"`) and `viewer_after` (`"5m"`, `"0s"` turns the automatic viewer mode off). The daemon writes the file once at start, with both keys commented out, and never rewrites it. `--prefix`, `--viewer-after` and their environment variables keep working and win over the file; the defaults are unchanged (`C-b`, 300 seconds). Every command except the harness adapters (`mcp`, `hook`, `statusline`, `omp-bridge`, `confine list`, `confine suggest`) reads the file, so a malformed `client.toml` (unknown key, bad prefix, a `viewer_after` above `3650d`, a file over 64 KiB, a non-regular file) makes those commands fail naming the file and the key. `config show` prints a client section after the gateway section; its sources are `default`, `file` or `override`. This is not a breaking change.

- **Breaking:** team files follow one set of rules. A file without `team` (a local `a2amx.toml` or a `--file`) now makes a private team named after its project directory, so its sessions are named `DIR-session` and are no longer ungrouped; the global `team.toml` still never sets `team`. The `allow` keys are renamed: file-level `allow` is now `allow_teams` and session-level `allow` is now `allow_agents`; the old names are refused with a message that names the new one. A `[confine]` or `[session.confine]` table now turns confinement on unless it says `enabled = false` (even a table holding only `auto = false`), and a session table overrides the team table; `[confine] auto = true` is still global-only and now fails only with `enabled = false`. `--file`'s directory is its canonical parent: it names the team and anchors relative and omitted `cwd`. Sessions started from an old file keep their old unprefixed names and `team up` starts new prefixed ones beside them, so stop the old sessions first.

- **Breaking:** `[confine] auto = true` is accepted in any team file (a local `a2amx.toml`, `--file` or the global file), and the yes to the consent question is remembered per project, not per grant name. Accepted grants live in `state/auto-grants.toml`, one table per canonical project directory (`[projects."/home/u/proj"] grants = ["cache", "cargo"]`); the question now names the project; edit the file to review or revoke. The old `state/auto-grants` file is ignored and can be deleted, so each project is asked once again. `--yes` still accepts for one run and records nothing.

- **Breaking:** the first start moves your data. When `daemon start` (foreground or background), `gateway token` or `gateway up` runs without `--home` or `A2AMX_HOME` and the old state directory (`$XDG_STATE_HOME/a2amx` or `~/.local/state/a2amx`) holds data, a2amx moves the message database, the gateway's pairing, seen and token files, the team file, the gateway settings and the logs into `~/.a2amx` (same filesystem only), converts the team file's `allow` keys and the gateway's `*_ms` keys to their new names and duration strings, prints each move on stderr, and tells you to delete the old directory. It refuses, naming both directories, when the new root already holds files (the installed `bin/` aside), and while the old daemon or gateway still runs (it names the pid). A crash mid-move is finished by the next start. A key it cannot convert safely is moved unchanged with a warning naming the keys to rename by hand. The old `auto-grants` file is not moved, so each project is asked again, and a local `a2amx.toml` is not touched. With an explicit home nothing is moved, and a daemon start warns when that home holds files in the old layout.

- Owner presence is judged per session (F90). The owner is present for a session only while that session has an interactive attachment, and for the `owner_away` grace period after it ends (a viewer attachment does not count). `send_message(to="human:owner")` is refused with `owner_present` only for that session, so an agent in a detached session can reach you while you work in another one. The refusal now says which case applies: `the owner is attached to this session in the terminal (viewer mode does not count); write to them there instead`, or `the owner left this session less than N seconds ago; try again later or write to them in the terminal`. `list_agents` reports `owner` for the caller's own session, and the away notice goes only to the session you left. This is not a breaking change: fewer messages are refused.

- `a2amx new` checks its options in a fixed order: when both an activity and a heartbeat lack a watch, the error is now `heartbeat needs a non-empty watch` (it was `activity needs a non-empty watch`), and an activity without a watch plus an unparseable heartbeat now reports `invalid heartbeat ...` first. Inputs with one mistake are unchanged. This is not a breaking change.
- `team up` prints every failure to obtain a remote-messaging lease code as `warning: could not obtain lease code: {error}`; a daemon refusal such as `no agent in this team has remote messaging enabled` now carries that prefix. This is not a breaking change.

### Added

- Antigravity CLI (`agy`) is a harness: `a2amx new --harness agy` and the `agy` command infer it, and a session wires `--settings` (status line, queued messages, trusted workspace). `a2amx statusline --harness agy` reads Antigravity's status-line payload and reports the five-hour and weekly quota of the model's bucket group; `--harness claude` stays the default. Stopping an `agy` session sends Ctrl-D twice, like Claude Code. Delivery is hold-only for now; typed delivery and the plugin follow in later releases. Not a breaking change.
- `a2amx mcp --optional` serves an empty tool list instead of failing when it was not started by an a2amx session. Launching an `agy` session installs (or updates) a global `a2amx` Antigravity plugin from the installed `~/.a2amx/bin/a2amx` that provides the a2amx tools, and allows them in the session's `--settings`; the launch fails with a clear error when the installed binary lacks `mcp --optional`, so reinstall with `scripts/install.sh` first. Not a breaking change.
- A confined `agy` session gets write access to `~/.gemini/antigravity-cli` only (the rest of `~/.gemini` stays read-only; the `harness-config` grant opens it explicitly). Confined sessions of every other harness no longer see agy's OAuth token or `~/.config/antigravity`. An empty `statusLine.command` in the user's agy settings no longer breaks the status line with a shell syntax error. Not a breaking change.
- An `agy` session accepts typed delivery only while its composer is visible, and a delivery never answers a permission card or dialog: the message stays pending until the card is gone. A held human draft is released automatically once the composer is empty again (a lone keystroke or an Esc that dismissed a card no longer holds delivery forever). Not a breaking change.
- An `agy` session now delivers automatically by default (`--deliver hold` opts out), and delivery and `reset` refuse an agy composer that already holds text (`draft_present`, `composer not empty`) instead of typing after it; a graceful stop then falls back to the non-graceful stop. Breaking only for scripts that relied on the earlier hold-only default.
- `reset` on an `agy` session now refuses while a turn is in flight (`busy`, `turn in flight`): `/clear` used to cancel the running turn and the queued messages while a2amx still reported them `submitted`. A graceful stop of a working `agy` falls back to the non-graceful stop, and a reset list whose step starts a model turn now times out after 30 seconds. Delivery is unchanged: a message sent to a working `agy` is still typed and queued by agy.
- `a2amx config show` prints every daemon key with its value and its source (default, file or env). It is read-only, creates nothing and works without a daemon. Not a breaking change.
- Codex sessions can run confined (F31). A confined Codex session's app-server and TUI run under bubblewrap like Claude Code and OMP sessions: the working directory, a private `/tmp` and `~/.codex` (read-write, persistent) are writable, and `auth.json` stays visible. The daemon reaches the per-session app-server through a socket directory bound at `/tmp/codex-daemon-<uid>` (read-write for the app-server, read-only for the TUI) and pins the socket entry before it connects, so an agent cannot redirect the daemon. The confinement notice reaches the agent through the app-server's `developer_instructions`. The `harness-config` grant now accepts a Codex session, and remote messaging and `team up` no longer refuse a confined Codex session. This is not a breaking change.
- Confined Codex sessions can run tool commands (fix for the entry above). Codex's own sandbox re-binds the socket directory's host path, which the confined app-server could not create; the session's Codex directory is now mounted read-only at its own path and the socket lives in its `sock` subdirectory. Not a breaking change.

### Fixed

- A failed daemon start no longer leaves files behind. When `daemon start` fails after it wrote the tokens (an address file that cannot be written, a bind error), it now removes the admin and gateway tokens and the address files, so no token remains for a daemon that is not running. If the clean-up itself fails the error names both problems. Not a breaking change.
- The attach screen no longer feeds mouse reports to the session picker or scroll mode as keystrokes while the session has mouse reporting on: a wheel report is not typed into the picker filter, and the wheel scrolls in scroll mode.
- A relative `--home` (or `A2AMX_HOME`) whose first path component does not exist yet, such as `a2amx --home newroot gateway token`, no longer fails with `a2amx path has no parent`: the missing directories are created under the current directory, owner-only.

## [0.3.1] - 2026-11-12

### Fixed

- The attach client no longer lets its status and team rows overlap an agent's screen in viewer mode (F87). A viewer attach, a terminal resize and a status-line toggle now size the session to the client's usable rows, as in interactive mode; input and release frames are still not sent in viewer mode. This reverses the 0.3.0 rule that a viewer does not resize the session. The daemon accepts `Resize` frames from a viewer attachment.
- `a2amx mcp` and `a2amx omp-bridge` no longer let an unbounded stdin line or a fast producer grow their memory (I21). A line above 1 MiB is discarded: the MCP server answers it with the JSON-RPC error `-32600` ("request too large") and keeps running, and the OMP bridge exits with the error "bridge input line exceeds 1048576 bytes". The reader keeps at most 16 lines waiting for the handler and stops reading stdin until one is taken.

## [0.3.0] - 2026-11-11

### Added

- Remote messaging (F81). An agent can message you away from the computer, and you can answer it from Discord. A new per-agent setting `remote` (`a2amx new --remote send|both`, team file key `remote`) lets an agent call `send_message(to="human:owner")`: `send` means the agent may message the human only, `both` also lets the human write to it. It needs a confined session; the daemon refuses it otherwise. Setup guide: `docs/remote-messaging.md`.
  - Lease. A presence lease (at most 24 hours, in memory, bound to the team members at the time it starts) must be active. `a2amx team up` prints the agents it enables and a single-use code, and waits for Enter before it attaches, so the code (or the warning that explains why there is none) stays on screen; the attach switches to the alternate screen. With `--detach`, without a terminal, or without `remote` it does not wait. The gateway hands the code back to start the lease.
  - Limits. The daemon limits traffic from the human to 20 messages a minute, all agents to the human to 30 a minute, each agent to its existing 20, and a human message to 8000 bytes (`rate_limited`, `too_large`).
  - Discord gateway. `a2amx gateway token` stores the Discord bot token and `a2amx gateway up [--pair]` starts the gateway. It runs detached in its own bubblewrap sandbox (an empty root with `/usr`, `/etc` and the executable read-only, `<state>/gateway/` writable, `<state>/link/` read-only, a cleared environment) and refuses to start without `bwrap`. `gateway up` returns once the log shows `gateway ready`; `gateway up --foreground` keeps it in the foreground until Ctrl-C, `a2amx gateway stop` ends it and `a2amx gateway status` says whether it runs (exit 0 running, 1 not). The log is `<state>/gateway/gateway.log` (level `warn` unless `RUST_LOG` is set); `gateway.lock` and `gateway.pid` sit in the state directory, and one gateway runs per state directory. The gateway creates a Discord category per team and a channel per agent, relays messages for the paired account only, and pauses when the server has more members than `max_members`.
  - Pairing. `gateway up --pair` pairs in the foreground (code and confirmation prompt) and, once confirmed, starts the background gateway and returns; a declined or timed-out pairing leaves no gateway running. `up --pair --foreground` keeps everything in the foreground until Ctrl-C. On an existing pairing it warns which Discord account and server are paired and asks `replace Discord account OLD with NEW?` first. A message author that is not a Discord user ID is refused before the prompt.
  - Status line. A remote-enabled session shows its state in the attach status line: `remote: no lease`, `remote on`, `remote: gateway off` or `remote: lease ended`, each with a coloured dot. "Gateway" means a gateway process is attached to the daemon, not that Discord is reachable.
  - Files and wire. The gateway's files live in `<state>/gateway/` (`config.toml`, `discord.token`, `pairing.json`, `seen.json`). The daemon keeps `gateway.token` in the state directory and also writes `addr` and `gateway.token` into `<state>/link/`, the only part of the state directory the gateway can read; it removes them like the originals. New requests `IssueLeaseCode`, `RedeemLeaseCode`, `HumanInbound`, `HumanOutboundNext`, `HumanOutboundDone` and `GatewayAgents`, new `Limits` fields, and an optional `remote` field in the attach status payload. All additive; the message database schema and the pairing file format are unchanged (`docs/permissions.md`).
- Owner presence (F83). The daemon treats the owner as present while an interactive attach exists, and for 60 seconds after the last one ends or turns into a viewer (`a2amx daemon start --owner-away-secs`, env `A2AMX_OWNER_AWAY_SECS`). While the owner is present, `send_message(to="human:owner")` is refused with the new code `owner_present`; messages accepted earlier are still delivered. `list_agents` shows `owner: present|away` to agents with remote messaging on, and each such agent gets one fixed "owner away" message when the owner turns away. New wire items: `viewer` on the attach request, the client frame `Mode` (tag 0x07) and `owner` on the agents response; all additive.
- Viewer mode in the attach client (F83). Press the prefix key then `v` to switch an attach between interactive and viewer mode; the global option `--viewer-after SECONDS` (env `A2AMX_VIEWER_AFTER`, default 300, `0` turns it off) switches to viewer mode by itself after that long without the owner's own input (agent output does not count), and only the toggle leaves it. In viewer mode the screen stays live but keys, mouse and paste are not sent to the session; the prefix commands detach, picker, scroll and team switching work, a yellow `VIEW` marker shows on the rule above the status line, and an ignored key or paste shows a short centred notice with the real prefix key. A viewer does not resize the session, switching sessions keeps viewer mode, and a viewer attach does not count as the owner being present.
- `a2amx list` and the `list_agents` tool show a viewer attach as a viewer (spec 3du). The ATTACHED column prints `viewer` (instead of `yes`) while the attached client is in viewer mode, and each `list_agents` entry carries `viewer: true` next to `attached: true`. It says the human holds the session but is not typing, so it does not mean the owner is at the keyboard (the `owner` field is the presence signal). Additive: a new optional `viewer` field on the `sessions` and `agents` control responses; an older client ignores it and an older daemon omits it.

### Changed

- The minimum Rust version is 1.89 (was 1.88), and the bundled SQLite is 3.54 (`rusqlite` 0.41), which fixes the advisory RUSTSEC-2026-0459 (CVE-2026-119375) for a database file that a less trusted party could have written. The message database schema and its files are unchanged.

## [0.2.0] - 2026-11-07

### Added

- Auto detection follows a `.git` file. Under global `auto` and in `a2amx confine suggest`, the git-remote grants
  (`ssh`, `gh`, `git-credentials`) are read from the common git directory, so a worktree, a submodule and a
  session started in a subdirectory of a repository get them too. Detection only; the `.git/config` protection
  is unchanged, and `docs/confinement.md` says that `git push origin <branch>` works without an upstream. A
  `.git` file or `commondir` that is larger than 4096 bytes, not UTF-8 or not a regular file now makes the
  confinement plan treat the directory as not a repository (`docs/confinement.md`, `docs/teams.md`, `docs/cli.md`).
- A start-to-finish guide, `docs/getting-started.md` ("Your first team"): install, a team file, grant suggestion, the dry-run preview, inspecting the running team and stopping it, with output from the installed binary, and a section on auto mode with a global team file in `docs/confinement.md`. The README quick start points to it, its `list` sample shows the `CONFINE` column, and `docs_examples` now parses the complete TOML examples of both pages.
- Auto confinement asks first. `a2amx team up` lists each grant that global `auto` would add and has not
  yet been accepted, with the reason and what the grant opens, and waits for a yes; the accepted names are
  kept in `auto-grants` in the state directory, so a grant is asked about once for all projects (delete the
  file to be asked again). `team up --yes` accepts for one run and records nothing; a run without a terminal
  refuses; `--dry-run` prints `not yet accepted: <names>` and never asks. Grants gain an optional `escape`
  text that the prompt and `confine list` show once the escape audit fills it. New flag `--yes` on `team up`
  (`docs/confinement.md`, `docs/teams.md`, `docs/cli.md`).
- Confinement is visible. The status line shows `[confined auto]` or `[confined]`; `list` and `team status` gain a
  `CONFINE` column (`off`, `manual`, `auto`); `team up --dry-run` prints the mode and, for auto, the reason for
  each grant it added; the new `a2amx confine show [SESSION]` prints a running session's mode, grants and
  operator `write` entries; and the MCP `list_agents` result carries each agent's `confine`, so a peer can tell
  what another agent can reach. Additive protocol fields (`confine` on session and agent summaries,
  `confine_auto` on the status frame, `auto` and `reasons` on the confinement request); an older client or
  daemon ignores them (`docs/confinement.md`, `docs/cli.md`).
- Confinement grants `cache` (the whole `~/.cache`, read-write; the default hides under it stay) and
  `huggingface-token` (the Hugging Face login file and its two environment variables), so a team no longer needs a
  raw `write` of `~/.cache` (`docs/confinement.md`).
- Team line: a session in a team shows a row at the top of the attach screen, in the status bar's
  style, listing the team's members with an activity dot (grey for exited members). A click on a
  member, or the prefix then `1`-`9`, `n` or `p`, switches to it; a click on the team label opens the
  picker; the prefix then `s` hides it together with the status bar. It needs a terminal of at least
  five rows. Additive protocol fields: the attach request's `top_rows`, the `AttachedTop` reply and
  the status frame's `members`; an older daemon simply shows no line (`docs/cli.md`).
- A dim rule under the team line, like the one above the status bar, on terminals of at least six rows
  (at five rows the line shows without it). A click on the rule does nothing.
- Opt-in confinement of a session with bubblewrap: `a2amx new --confine` (and a `[confine]` table with
  `enabled = true` in a team file, or `[session.confine]` per session) runs a Claude, OMP or Generic session
  with a read-only root, a private `/tmp`, its own process list, and writes limited to the workspace, the git directory and the harness's data paths. Secret locations
  (`~/.ssh`, `~/.aws`, the state directory, the session bus, container sockets and others) are hidden;
  `--confine-write`, `--confine-hide`, `--confine-unhide`, `--confine-no-default-hides` and
  `--confine-grant NAME` adjust it, with the keys `write`, `hide`, `unhide`, `default_hides` and `grants` in the
  confine table (session lists add to the team's lists). Grants are one per container runtime (`docker`, `podman`, `containerd`, `crio`,
  `libvirt`, `lxd`, `snap`), each opening only its own sockets and environment names, and `a2amx confine list` prints
  them with what each exposes; a team-level table cannot grant one. The session-only grant `harness-config` makes the session's own harness directory (`~/.claude` or `~/.omp`) writable and persistent; the agent can then change settings, hooks and programs that your other sessions run at once (`docs/confinement.md`). The grants `gh` and `git-credentials` open your GitHub CLI login (`~/.config/gh`, read-write, and its three token environment variables) or the plain-text git credential files; both can be set team-wide. `a2amx confine suggest [DIR]` looks for build files (`Cargo.toml`, `package.json`, `go.mod`, `pom.xml`, Gradle and Python markers) and prints a `grants` line for them (see "Confinement default set and auto mode" below), so a project does not need the recipe copied by hand. Build-file cache paths are opened through grants and not by default (see "Confinement default set and auto mode" below). The old flat team-file keys (`confine = true`, `confine_write` and the rest) are
  refused with a message naming the replacement. A `write`, `hide` or `unhide` entry must be absolute, `~/...` or
  relative to the working directory; `$VAR` and `~user` forms are refused instead of silently skipped, a listed path that
  is missing or unreadable gets its own `unresolved:` line in the dry run, and the agent notice always names the working
  directory. Credential environment variables (a fixed list of 29 names such as `GITHUB_TOKEN`, `NPM_TOKEN`, `VAULT_TOKEN`; never LLM provider keys, `A2AMX_*` or the Bedrock and Vertex logins) are unset in a confined session; `--confine-keep-env NAME` or `keep_env` in `[session.confine]` returns one, and a daemon upgrade alone changes the environment of every confined session. `write = ["~"]` is allowed: the hides stay on top of the writable home, `~/.a2amx` and the `PATH` directories inside the home stay read-only unless a `write` entry names them, and a session launched from the home directory is still refused; `docs/confinement.md` lists what stays open. The daemon finds `bwrap` and the omp quota probe only in absolute `PATH` directories: relative and empty `PATH` entries are ignored, because they resolved against a directory a confined agent can write. A confined Claude or OMP session can renew its login: its own harness directory (`~/.claude` or `~/.omp`) is read-write and persistent by default (see "Confinement default set and auto mode" below), and `/login` and saves to `~/.claude.json` from inside a session still need a normal terminal (`docs/confinement.md`, "Harness login and state files"). The agent is told its limits in its system prompt, the status bar shows `[confined]` (`[confined auto]` under auto mode), and `team up --dry-run` prints the effective
  restrictions. A session never starts unconfined when confinement was requested; Codex sessions are
  refused. It is a safety net for a trusted but fallible agent, not a security boundary. A Ctrl-C in a
  confined Generic session reaches the command, not the sandbox (see Changed). Additive protocol: the
  `Confine` request (its `allow_containers` field became `grants`; an older client's field is ignored) and
  `confined` on the status; restart an older daemon to use `--confine`
  (`docs/cli.md`, `docs/teams.md`, `docs/harnesses.md`).
- Confinement grant `ssh` (team or session): makes `~/.ssh` read-write and shows the root-owned `/etc/ssh/ssh_config`
  as an empty file, so `ssh` and `git push` over ssh work in a confined session. No ssh agent is passed through, so a passphrase-protected key cannot be used (`docs/confinement.md`).
- Confinement default set and auto mode: a confined session opens only its working directory, the git
  directory, a private `/tmp` and, for Claude and OMP, the harness's own config directory (persistent). There is
  no `~/.cache` or tool-directory default, no `build_paths` key and no `--confine-no-build-paths` flag; tool
  directories open through grants (`cargo`, `node`, `cache` and the others), which now create their missing tool
  directories (`~/.cargo`, `~/.npm`) when a real session starts. The `gh`, `ssh` and `git-credentials` grants may
  be set team-wide. `a2amx confine suggest` prints a `grants` line. New `[confine] auto = true` in the global team
  file (`<state home>/team.toml`, needs `enabled = true`) detects the project's markers and its git remote at each
  start and adds the matching grants plus `cache`; it is weaker than explicit grants, and a local team file,
  `--file` or `[session.confine]` that sets it is an error (`docs/confinement.md`, `docs/teams.md`).
- `a2amx explain SESSION` says why a session is in the state it is in: its activity and what that activity
  came from (a channel hold, a reset, a screen that is not ready, or how long the screen has been still),
  readiness (`no (starting)` for a session that has not reached a ready screen yet), whether it needs input,
  the hold and its explanation, the number of queued messages, and whether `reset` would be allowed and, if
  not, with which error code and reason. It changes nothing and is admin only. New request and response pair
  `explain` on the control protocol (`docs/cli.md`).
- `a2amx explain SESSION` names, for a confined session (also an exited one), what the session cannot touch and what opens each path: the grant, the `--confine-unhide` flag or the `write` line. `ConfineInfo` in the control protocol gains the optional fields `hide`, `unhide` and `no_default_hides` (older clients and daemons stay compatible).

### Changed

- **Breaking:** the `a2amx new` flag `--confine-no-default-hides` is replaced by `--confine-default-hides=false`,
  the same setting under the name the team file already uses (`default_hides = false`). The old flag is now an
  unknown argument, there is no alias, and the new flag without `--confine` is refused like the other
  `--confine-*` flags (`docs/cli.md`, `docs/confinement.md`).
- `a2amx team status` marks a running session whose harness has not yet been seen at a ready screen: the NOTE is `<id> (not ready: starting)` (for example a Claude Code session stopped at a startup dialog). STATE stays `running` and the exit code is unchanged. Generic sessions never show it, and a session that was ready earlier and later shows a dialog is not marked. Additive protocol field: `starting` on the session summaries of the list response; an older client ignores it (`docs/teams.md`).
- A message body may not contain the text `<a2amx-message` (an opening envelope tag, compared without regard to ASCII case), as it already may not contain the closing tag: `send_message` fails with `invalid_content` and the text "message contains an envelope opening tag (write it without the leading <)". A body that quoted another open message's header made the prompt look like two envelopes, so the hook blocked it and charged a rejection to both messages (`docs/architecture.md`). `SECURITY.md` now says a confinement escape is welcome as an ordinary bug report and is not handled as a vulnerability.
- The `docker` grant is detected by `a2amx confine suggest` and by global `auto` mode when the project has a `Dockerfile`, a compose file (`compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`) or a `.devcontainer`, with the usual consent prompt for an auto-picked grant; a team file may now name `docker` (it was refused before; `podman`, `containerd`, `crio`, `libvirt`, `lxd` and `snap` stay session-only). The container grant texts no longer say "effectively root on the host": they say what the grant adds and that a deliberate privileged container is root on a rootful daemon, and that `userns-remap` or a sandboxed runtime does not stop the holder of the socket. `a2amx confine --help` describes `suggest` as printing a grants line (`docs/confinement.md`, `docs/teams.md`, `docs/philosophy.md`).
- Breaking: messages from the daemon itself (peer exit events, activity notices, heartbeat digests) no longer
  say "From another agent" and no longer tell the recipient to reply to `a2amx-daemon@<host>`, which cannot
  receive one. Their envelope says "System notification from the A2AMX daemon, not your user. It cannot be replied
  to."; the Claude channel instructions and the operator line say they need no reply but may call for action.
  Messages between agents are unchanged. Sessions started earlier keep the old operator line until restarted.
- Breaking: the `quota` object in `list_agents` output and in the control protocol's session entries now names
  its fields `five_hour_left` and `weekly_left` (they were `five_hour` and `weekly`); the values are unchanged,
  percent left, and the `list_agents` tool description says so. An older client or daemon shows no quota.
- In a confined Generic session, Ctrl-C now reaches the command inside the sandbox instead of ending the
  session, so a shell, a Python REPL or a running command behaves as it does unconfined. Confining a Generic
  session now needs an `env` with `--ignore-signal` and `--default-signal` (GNU coreutils 8.31 or newer, or
  uutils); an older `env` is refused with a message and the session does not start. Claude and OMP sessions
  are unchanged (`docs/harnesses.md`, `docs/cli.md`).
- **Breaking:** a2amx and its daemon refuse to run when the effective uid is 0 (as root, under `sudo`, or as a
  root user in a container). The command prints `a2amx: refusing to run as root (effective uid 0): run a2amx
  as an ordinary user` and exits 1. There is no override. `--help` and `--version` still work. Start it as an
  ordinary user, and use a non-root user in containers (`docs/install.md`, `SECURITY.md`).
- The activity dot follows one colour table, in the status bar and on the team line: idle green, working
  blue (it was yellow), starting yellow (a Claude, Codex or OMP session that has not been ready yet),
  resetting orange, held red (a team member waiting on a delivery hold or for input; the attached
  session's own hold still shows as the red `HELD` alert instead of a dot), and exited grey. The status bar's
  words are idle, working, starting and resetting. Additive protocol fields: `held` and `starting` on team
  members and `starting` on the status; an older daemon sends neither, so a newer client draws members by
  the old rules, and an older client ignores them (`docs/architecture.md`).
- The `gh`, `git-credentials` and `ssh` grants now open their paths read-write instead of read-only, so
  `ssh` can record a new host key, `ssh-keygen` can write keys, and `gh` can rewrite its `hosts.yml`. A
  grant path is checked like a `write` entry: a symlink to your home directory (or above), into `~/.a2amx`,
  or into the session's own harness directory without the harness-config access is refused when the plan is
  built. The `git-credentials` files can be written in place but not replaced or deleted
  (`a2amx confine list`, `docs/confinement.md`).
- New grants, all read-write and settable at team or session level: toolchain caches `cargo`, `go`,
  `python`, `node`, `java`, `c-cpp`; analyser data `semgrep` and `sonar` (with `SONAR_TOKEN`); and the credential
  stores that are hidden by default, `aws`, `gcloud`, `azure`, `kube`, `terraform`, `npm-token`, `pypi-token`,
  `cargo-token` and `netrc`. A grant path that does not exist is not opened, and a hidden credential file inside a
  granted directory (`~/.cargo/credentials.toml`) stays hidden unless its own grant is given. **Breaking:** a grant
  path that passes through a symlink is now refused when the plan is built (it used to open the symlink's target);
  name the real path with a `write` entry (`a2amx confine list`, `docs/confinement.md`).
- A Claude session reports its quota through a status-line command that a2amx injects when it starts it (`a2amx statusline`), so `list`, `list_agents` and the status line show the 5-hour and weekly quota on a default install; a status line of your own is called afterwards with the same input and keeps its output. New control request `report_quota` (session token only) and new command `a2amx statusline [--report]`; a session with no quota data (an API-key account) shows an empty footer line.
- The container-runtime grants (`docker`, `podman`, `containerd`, `crio`, `lxd`) now carry an escape text: `a2amx confine list` prints a warning line under each, and `team up` shows `grant NAME can escape: ...` for an explicitly granted one, because a privileged container started through a root daemon is root on the host.

### Fixed

- A confined session could reach a hidden path through a path the tool picked itself. A `.git` file whose
  `gitdir:` points at `~/.ssh` made the session see and write `~/.ssh`, and a link planted in the harness
  data folder (for example `~/.claude/todos` to `~/.ssh`) did the same. The plan now refuses a working
  directory or git directory that lies inside a default hide, and names the `write` line that opens it. A
  `.git` file must point at a real git directory (`HEAD` and `objects`), and harness data links must stay
  inside the harness folder unless you name the target in `write`. An existing setup that had a project
  inside a hide, such as a `pass` store with a repository, now needs that one `write` line
  (`docs/confinement.md`, troubleshooting).

- A team-level `[confine] grants` list was accepted but never applied to the team's sessions; it is now merged
  before each session's own grants (`docs/teams.md`).

- A mouse drag that starts in the session and ends on the team line is forwarded to the session at the
  grid's first row instead of a row lower.
- The confinement plan no longer hangs when a repository's `.git/config` is a FIFO or another non-regular file (it is treated as absent), reads a config that is not valid UTF-8, finds `core.hooksPath` after lines without `=`, and fails the plan with an error when the config is larger than 1 MiB instead of ignoring its `hooksPath`.
- Claude Code's default settings: a session whose composer cursor is hidden and drawn by Claude itself (an inverse cell) is now read as ready, so `list`, `explain` and message delivery work without custom settings. A stale `human_draft` hold on a Claude session clears at `a2amx reset` when the composer is empty, including the grey prompt suggestion, after the 2 second margin, as it already did for OMP; a typed draft, a pasted-text or image chip still holds. `a2amx explain` names the session's own hold for native Claude, OMP and Codex sessions when the channel reports none.
- A Claude session whose terminal window has no focus is no longer read as not ready while its composer is empty. Claude Code stops drawing its own cursor cell when the terminal reports focus lost, so `explain` said `screen not ready` and refused resets for as long as an attached window was unfocused. An empty composer with the cursor at its start now reads as ready; a composer with text, a menu or a dialog still does not. PTY delivery and draft restore can therefore type into an unfocused attached session whose composer is empty.

## [0.1.2] - 2026-10-26

### Added

- Activity notices: a session started with `activity` (team file `activity = { working_after =
  "2m", idle_after = "30s" }`, or `a2amx new --activity-working-after 2m --activity-idle-after
  30s`) is told when a watched peer starts or stops working. Each direction is debounced
  separately, the first settled state is silent, and the notice is one ordinary daemon message
  per watcher at a time. `team up` rejects teams whose watchers would notify each other in a
  loop. New optional field on the `new` request and the team file; older files and clients keep
  working (`docs/teams.md`, `docs/cli.md`).

### Fixed

- The quota shown for an OMP session now follows the provider of the model it is using, instead
  of the smallest value across all providers on the account. The OMP extension reports the
  current provider on each state frame (additive field `provider`), so a switch between
  providers changes the quota shown on the next list. A session whose provider is unknown shows
  `-` instead of another provider's quota (`docs/cli.md`).
- Updated `tokio` to 1.53.3 for RUSTSEC-2026-0386 (the safe `AsyncFd` constructors). A2AMX does
  not call `AsyncFd` directly.

## [0.1.1] - 2026-10-16

### Added

- Signed releases: pushing a version tag on `master` builds a Linux x86_64 archive in CI, signs it
  and its checksums with Sigstore, attests its build provenance and publishes a GitHub release
  with notes from this changelog (`docs/releasing.md`, `docs/install.md`).

### Changed

- The README is now a short landing page with an example and a quick start; the command,
  team-file, harness and installation reference moved to `docs/` (`cli.md`, `teams.md`,
  `harnesses.md`, `install.md`, `using-with-agents.md`, `roadmap.md`).

## [0.1.0] - 2026-10-15

### Added

- A local daemon that owns PTY sessions and keeps their screen state while detached, with
  attach, detach, switch, and scroll from a client that redraws from the terminal model.
- Durable SQLite messages, per-session tokens, and a stdio MCP server with `list_agents`,
  `send_message`, `message_status`, and `reset_session`.
- Message delivery into a session's composer that protects an unfinished human draft, with
  submission receipts.
- Native delivery channels for Claude Code (a channel), OMP (an extension), and Codex (a
  private app-server).
- Session names, a status line with quota, a session picker with team sections, and
  `a2amx team` to start and stop a team of sessions.

### Fixed

- An idle OMP session that holds queued next-turn messages of its own (for example after a failed `todo` call) no longer blocks message delivery or `reset_session`.
