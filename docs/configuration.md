# Configuration

A2AMX stores operator configuration under the root directory (`~/.a2amx`, `A2AMX_HOME`, or
`--home`). The `config/` directory is owner-only; its layout is described in
[Architecture](architecture.md#directory-layout). Confined sessions see `config/` read-only.

For upgrades from the previous state directory, see [Installation and live builds](install.md#upgrading-from-the-old-state-directory).

## `daemon.toml`

The daemon creates this file once on a foreground or background start when it is absent. It
never rewrites an existing file. Restart the daemon to apply changes.

```toml
# A2AMX daemon policy. Restart the daemon to apply changes. The daemon writes this file once and never rewrites it.
# listen: addresses to bind.
# listen = ["127.0.0.1:0"]
# host_name: optional name shown in addresses.
# host_name = "host-a"
# owner_away: grace after interactive attachment ends.
# owner_away = "1m"
# [limits]
# max_pending_per_recipient: pending message cap.
# max_pending_per_recipient = 50
# rate_per_minute: agent send rate.
# rate_per_minute = 20
# human_inbound_per_minute: human inbound rate.
# human_inbound_per_minute = 20
# human_outbound_per_minute: human outbound rate.
# human_outbound_per_minute = 30
# bot_inbound_per_minute: bot inbound rate per minute.
# bot_inbound_per_minute = 6
# bot_inbound_per_hour: bot inbound rate per hour.
# bot_inbound_per_hour = 60
# max_stored_messages: stored message cap.
# max_stored_messages = 10000
# retention: message retention.
# retention = "7d"
# lease: remote lease duration.
# lease = "1d"
# code_ttl: pairing code lifetime.
# code_ttl = "10m"
```

### Keys and bounds

| Key | Default | Allowed values |
| --- | --- | --- |
| `listen` | `127.0.0.1:0` | One or more socket addresses |
| `host_name` | unset | Non-empty string when set |
| `owner_away` | `1m` | `0s` through `3650d` |
| `limits.max_pending_per_recipient` | `50` | `1` through `u32::MAX` |
| `limits.rate_per_minute` | `20` | `1` through `u32::MAX` |
| `limits.human_inbound_per_minute` | `20` | `1` through `u32::MAX` |
| `limits.human_outbound_per_minute` | `30` | `1` through `u32::MAX` |
| `limits.bot_inbound_per_minute` | `6` | `1` through `u32::MAX` |
| `limits.bot_inbound_per_hour` | `60` | `1` through `u32::MAX` |
| `limits.max_stored_messages` | `10000` | `1` through `u32::MAX` |
| `limits.retention` | `7d` | `1s` through `3650d` |
| `limits.lease` | `1d` | `1s` through `3650d` |
| `limits.code_ttl` | `10m` | `1s` through `3650d` |

Durations are decimal digits followed by exactly one unit: `s`, `m`, `h`, or `d`. No signs,
spaces, fractions, compound values or bare numbers are accepted. Values are resolved per key
with this precedence: command-line override, environment override, file, then Rust default.
`--listen` replaces the complete file list; `--host-name` and `--owner-away-secs` override their
file values. `A2AMX_OWNER_AWAY_SECS` is the environment override for `owner_away`.

`a2amx config show` prints each resolved value and its source without starting a daemon or
creating the file. Invalid configuration refuses daemon startup with the path and key in the
error. The file is operator policy: an unconfined operator can edit it; a symlink to a regular
file is followed as an operator-selected configuration path; confined sessions only see `config/`
read-only.

## `client.toml`

The daemon creates this file once on a foreground or background start when it is absent. It
never rewrites an existing file. Every a2amx command reads it, except the harness adapters
(`mcp`, `hook`, `statusline`, `omp-bridge`) and `confine list` or `confine suggest`.

```toml
# A2AMX client settings. Every a2amx command reads this file, so a change applies to the next command. The daemon writes this file once and never rewrites it.
# prefix: prefix key used by an attached client.
# prefix = "C-b"
# viewer_after: seconds without owner input before an attachment becomes a viewer.
# viewer_after = "5m"
```

| Key | Default | Rule |
| --- | --- | --- |
| `prefix` | `C-b` | Existing control notation such as `C-a`, `C-space`, `C-\`, `C-]`, `C-^`, or `C-_`; reserved controls are rejected |
| `viewer_after` | `5m` | Whole seconds from `0s` through `3650d`; `0s` disables the timer |

Flags and environment variables override the file per key: `--prefix` or `A2AMX_PREFIX`, and
`--viewer-after` or `A2AMX_VIEWER_AFTER`. Values are resolved with override, file, then Rust
default precedence. The flag and environment timer values remain integer seconds and are not
subject to the file's `3650d` ceiling. `daemon start` writes this file once; other commands
only read it. An invalid file also stops `daemon stop` and `gateway up`, `gateway stop`, or
`gateway status` until it is fixed. The harness adapters and `confine list` or `confine suggest`
do not read it. A malformed `A2AMX_PREFIX` or `A2AMX_VIEWER_AFTER` environment value still
fails every command during argument parsing, including adapters.

## `gateway.toml`

The gateway commands create this file once when it is absent (`gateway token` or `gateway up`) and
never rewrite it. Set `workspace_id`, then restart the gateway to apply changes.

```toml
# A2AMX gateway settings. Restart the gateway to apply changes. a2amx writes this file once and never rewrites it.
# provider: Chat provider the gateway talks to: "discord" or "slack".
# provider = "discord"
# workspace_id: ID of the chat workspace: the Discord server ID or the Slack workspace ID (required to run the gateway).
# workspace_id = "123456789012345678"
# control_category: Discord category for the control channel.
# control_category = "a2amx"
# control_channel: Discord channel used for control messages.
# control_channel = "control"
# max_members: Pause the gateway when the server exceeds this member count.
# max_members = 2
# sync: Interval between Discord synchronization checks.
# sync = "15s"
# idle: Interval between idle gateway checks.
# idle = "1s"
# member_check: Interval between member-count checks.
# member_check = "1m"
# reconnect: Delay before reconnecting after a gateway failure.
# reconnect = "5s"
# away_tag: Tag the paired owner (and away_tag_bots) on Slack messages to human:owner while the owner is away.
# away_tag = false
# away_tag_bots: Allowlisted bot names from [[allowed_bots]] to also tag on away messages for Both-mode senders.
# away_tag_bots = []
# allowed_bots: Slack bots allowed to message sessions. Any [[allowed_bots]] tables must come last in the file.
# [[allowed_bots]]
# name = "assistant"
# user_id = "U0123456789"
```

| Key | Default | Rule |
| --- | --- | --- |
| `provider` | `discord` | `discord` or `slack` |
| `workspace_id` | unset | Discord server ID (1–20 ASCII digits) or Slack workspace ID (`T` plus 8 to 19 uppercase ASCII letters or digits, 9–20 characters total); required by `gateway up` (`guild_id` is accepted as the old name of this key) |
| `control_category` | `a2amx` | 1–100 lowercase letters, digits, or `-` |
| `control_channel` | `control` | 1–100 lowercase letters, digits, or `-` |
| `max_members` | `2` | At least 1 |
| `sync` | `15s` | `1ms` through `3650d` |
| `idle` | `1s` | `1ms` through `3650d` |
| `member_check` | `1m` | `1ms` through `3650d` |
| `reconnect` | `5s` | `1ms` through `3650d` |
| `away_tag` | `false` | `true` or `false` (`provider = "slack"` only; tags the paired owner on `human:owner` messages while the owner is away) |
| `away_tag_bots` | `[]` | Unique bot names from `[[allowed_bots]]` to also tag on away messages for `both`-mode senders |
| `allowed_bots` | `[]` | Up to 16 `[[allowed_bots]]` tables (`provider = "slack"` only; must come last in `gateway.toml`), each with unique `name` (`[a-z0-9][a-z0-9-]{0,31}`) and unique Slack `user_id` (`U` or `W` id) |

Durations are decimal digits followed by exactly one unit: `ms`, `s`, `m`, `h`, or `d`; `ms` is
matched before `s`. Gateway keys accept any value from `1ms` through `3650d`. Gateway intervals
may use milliseconds for short test runs. Daemon keys must be whole seconds: `1000ms` is accepted
but `1500ms` is rejected. No signs, spaces, fractions, compound values or bare numbers are accepted.
Unknown keys are rejected. `api_base` and `gateway_url` are accepted only as test overrides and
are intentionally hidden from this template and `config show`.

The gateway file is read strictly: it must be a regular owner-only (`0600`) file, not a symlink,
and no larger than 64 KiB. `a2amx config show` prints the resolved gateway values and their
`default` or `file` source without creating either configuration file.
