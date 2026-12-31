use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail};
use serde::Deserialize;

use super::{
    DurationRule, Source, ensure_file, file_error, format_duration, parse_counter,
    parse_limited_duration, read_config, resolve, validate_duration,
};
use crate::layout::Layout;
use crate::messaging::Limits;

#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub listen: Vec<SocketAddr>,
    pub host_name: Option<String>,
    pub owner_away_secs: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct DaemonSettings {
    pub listen: Vec<SocketAddr>,
    pub host_name: Option<String>,
    pub limits: Limits,
}

#[derive(Debug, Clone)]
pub struct LoadedDaemon {
    pub settings: DaemonSettings,
    pub sources: Vec<(&'static str, Source)>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    listen: Option<Vec<String>>,
    host_name: Option<String>,
    owner_away: Option<String>,
    limits: Option<FileLimits>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileLimits {
    max_pending_per_recipient: Option<u32>,
    rate_per_minute: Option<u32>,
    human_inbound_per_minute: Option<u32>,
    human_outbound_per_minute: Option<u32>,
    bot_inbound_per_minute: Option<u32>,
    bot_inbound_per_hour: Option<u32>,
    max_stored_messages: Option<u32>,
    retention: Option<String>,
    lease: Option<String>,
    code_ttl: Option<String>,
}
#[derive(Debug, Clone, Copy)]
struct Key {
    name: &'static str,
    description: &'static str,
    default: DefaultValue,
    display: fn(&DaemonSettings) -> String,
}

#[derive(Debug, Clone, Copy)]
enum DefaultValue {
    Listen,
    HostName,
    OwnerAway,
    Counter(fn(&Limits) -> u32),
    Duration(fn(&Limits) -> u64),
}

fn display_listen(settings: &DaemonSettings) -> String {
    format!(
        "[{}]",
        settings
            .listen
            .iter()
            .map(|addr| format!("\"{addr}\""))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
fn display_host_name(settings: &DaemonSettings) -> String {
    settings
        .host_name
        .clone()
        .map_or_else(|| "(unset)".into(), |value| format!("\"{value}\""))
}
fn display_owner_away(settings: &DaemonSettings) -> String {
    format!(
        "\"{}\"",
        format_duration(Duration::from_secs(settings.limits.away_secs))
    )
}
fn display_counter(value: fn(&Limits) -> u32, settings: &DaemonSettings) -> String {
    value(&settings.limits).to_string()
}
fn display_duration(value: fn(&Limits) -> u64, settings: &DaemonSettings) -> String {
    format!(
        "\"{}\"",
        format_duration(Duration::from_secs(value(&settings.limits)))
    )
}
fn display_pending(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.max_pending_per_recipient, settings)
}
fn display_rate(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.rate_per_minute, settings)
}
fn display_inbound(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.human_inbound_per_minute, settings)
}
fn display_outbound(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.human_outbound_per_minute, settings)
}
fn display_bot_inbound_minute(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.bot_inbound_per_minute, settings)
}
fn display_bot_inbound_hour(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.bot_inbound_per_hour, settings)
}
fn display_stored(settings: &DaemonSettings) -> String {
    display_counter(|limits| limits.max_stored_messages, settings)
}
fn display_retention(settings: &DaemonSettings) -> String {
    display_duration(|limits| limits.retention_secs, settings)
}
fn display_lease(settings: &DaemonSettings) -> String {
    display_duration(|limits| limits.lease_secs, settings)
}
fn display_code_ttl(settings: &DaemonSettings) -> String {
    display_duration(|limits| limits.code_secs, settings)
}

const KEYS: &[Key] = &[
    Key {
        name: "listen",
        description: "addresses to bind.",
        default: DefaultValue::Listen,
        display: display_listen,
    },
    Key {
        name: "host_name",
        description: "optional name shown in addresses.",
        default: DefaultValue::HostName,
        display: display_host_name,
    },
    Key {
        name: "owner_away",
        description: "grace after interactive attachment ends.",
        default: DefaultValue::OwnerAway,
        display: display_owner_away,
    },
    Key {
        name: "limits.max_pending_per_recipient",
        description: "pending message cap.",
        default: DefaultValue::Counter(|limits| limits.max_pending_per_recipient),
        display: display_pending,
    },
    Key {
        name: "limits.rate_per_minute",
        description: "agent send rate.",
        default: DefaultValue::Counter(|limits| limits.rate_per_minute),
        display: display_rate,
    },
    Key {
        name: "limits.human_inbound_per_minute",
        description: "human inbound rate.",
        default: DefaultValue::Counter(|limits| limits.human_inbound_per_minute),
        display: display_inbound,
    },
    Key {
        name: "limits.human_outbound_per_minute",
        description: "human outbound rate.",
        default: DefaultValue::Counter(|limits| limits.human_outbound_per_minute),
        display: display_outbound,
    },
    Key {
        name: "limits.bot_inbound_per_minute",
        description: "bot inbound rate per minute.",
        default: DefaultValue::Counter(|limits| limits.bot_inbound_per_minute),
        display: display_bot_inbound_minute,
    },
    Key {
        name: "limits.bot_inbound_per_hour",
        description: "bot inbound rate per hour.",
        default: DefaultValue::Counter(|limits| limits.bot_inbound_per_hour),
        display: display_bot_inbound_hour,
    },
    Key {
        name: "limits.max_stored_messages",
        description: "stored message cap.",
        default: DefaultValue::Counter(|limits| limits.max_stored_messages),
        display: display_stored,
    },
    Key {
        name: "limits.retention",
        description: "message retention.",
        default: DefaultValue::Duration(|limits| limits.retention_secs),
        display: display_retention,
    },
    Key {
        name: "limits.lease",
        description: "remote lease duration.",
        default: DefaultValue::Duration(|limits| limits.lease_secs),
        display: display_lease,
    },
    Key {
        name: "limits.code_ttl",
        description: "pairing code lifetime.",
        default: DefaultValue::Duration(|limits| limits.code_secs),
        display: display_code_ttl,
    },
];

fn parse_file(path: &Path, text: &str) -> anyhow::Result<FileConfig> {
    toml::from_str(text).map_err(|error| anyhow!("{}: {error}", path.display()))
}

fn default_listen() -> Vec<SocketAddr> {
    vec![SocketAddr::from(([127, 0, 0, 1], 0))]
}

fn parse_listen(
    path: &Path,
    values: Option<Vec<String>>,
) -> anyhow::Result<Option<Vec<SocketAddr>>> {
    values
        .map(|values| {
            if values.is_empty() {
                bail!(
                    "{}: key listen: must contain at least one address",
                    path.display()
                );
            }
            values
                .into_iter()
                .map(|value| {
                    value
                        .parse::<SocketAddr>()
                        .map_err(|error| file_error(path, "listen", error))
                })
                .collect()
        })
        .transpose()
}

fn validate_host(path: &Path, value: Option<String>) -> anyhow::Result<Option<String>> {
    if let Some(value) = &value
        && value.is_empty()
    {
        bail!("{}: key host_name: must not be empty", path.display());
    }
    Ok(value)
}

fn read_daemon_file(path: &Path) -> anyhow::Result<FileConfig> {
    read_config(path)?
        .map(|text| parse_file(path, &text))
        .transpose()
        .map(|file| file.unwrap_or_default())
}

type KeySource = (&'static str, Source);

fn resolve_counter(
    path: &Path,
    key: &'static str,
    default: u32,
    value: Option<u32>,
) -> anyhow::Result<(u32, KeySource)> {
    let value = parse_counter(path, key, value)?;
    let (value, source) = resolve(default, value, None);
    Ok((value, (key, source)))
}

fn resolve_seconds(
    path: &Path,
    key: &'static str,
    default: u64,
    text: Option<&str>,
) -> anyhow::Result<(u64, KeySource)> {
    let value = parse_limited_duration(path, key, text, DurationRule::WholeSeconds)?
        .map(|value| value.as_secs());
    let (value, source) = resolve(default, value, None);
    Ok((value, (key, source)))
}

fn resolve_limits(path: &Path, file: FileLimits) -> anyhow::Result<(Limits, [KeySource; 10])> {
    let defaults = Limits::default();
    let (max_pending_per_recipient, pending_source) = resolve_counter(
        path,
        "limits.max_pending_per_recipient",
        defaults.max_pending_per_recipient,
        file.max_pending_per_recipient,
    )?;
    let (rate_per_minute, rate_source) = resolve_counter(
        path,
        "limits.rate_per_minute",
        defaults.rate_per_minute,
        file.rate_per_minute,
    )?;
    let (human_inbound_per_minute, inbound_source) = resolve_counter(
        path,
        "limits.human_inbound_per_minute",
        defaults.human_inbound_per_minute,
        file.human_inbound_per_minute,
    )?;
    let (human_outbound_per_minute, outbound_source) = resolve_counter(
        path,
        "limits.human_outbound_per_minute",
        defaults.human_outbound_per_minute,
        file.human_outbound_per_minute,
    )?;
    let (bot_inbound_per_minute, bot_inbound_minute_source) = resolve_counter(
        path,
        "limits.bot_inbound_per_minute",
        defaults.bot_inbound_per_minute,
        file.bot_inbound_per_minute,
    )?;
    let (bot_inbound_per_hour, bot_inbound_hour_source) = resolve_counter(
        path,
        "limits.bot_inbound_per_hour",
        defaults.bot_inbound_per_hour,
        file.bot_inbound_per_hour,
    )?;
    let (max_stored_messages, stored_source) = resolve_counter(
        path,
        "limits.max_stored_messages",
        defaults.max_stored_messages,
        file.max_stored_messages,
    )?;
    let (retention_secs, retention_source) = resolve_seconds(
        path,
        "limits.retention",
        defaults.retention_secs,
        file.retention.as_deref(),
    )?;
    let (lease_secs, lease_source) = resolve_seconds(
        path,
        "limits.lease",
        defaults.lease_secs,
        file.lease.as_deref(),
    )?;
    let (code_secs, code_source) = resolve_seconds(
        path,
        "limits.code_ttl",
        defaults.code_secs,
        file.code_ttl.as_deref(),
    )?;
    Ok((
        Limits {
            max_pending_per_recipient,
            rate_per_minute,
            human_inbound_per_minute,
            human_outbound_per_minute,
            bot_inbound_per_minute,
            bot_inbound_per_hour,
            max_stored_messages,
            retention_secs,
            lease_secs,
            code_secs,
            // owner_away is resolved by load_daemon after all file limits.
            away_secs: defaults.away_secs,
        },
        [
            pending_source,
            rate_source,
            inbound_source,
            outbound_source,
            bot_inbound_minute_source,
            bot_inbound_hour_source,
            stored_source,
            retention_source,
            lease_source,
            code_source,
        ],
    ))
}

pub fn load_daemon(layout: &Layout, overrides: &Overrides) -> anyhow::Result<LoadedDaemon> {
    let path = layout.daemon_config();
    let FileConfig {
        listen: file_listen,
        host_name: file_host_name,
        owner_away: file_owner_away,
        limits: file_limits,
    } = read_daemon_file(&path)?;
    let file_listen = parse_listen(&path, file_listen)?;
    let file_host_name = validate_host(&path, file_host_name)?;
    let file_owner_away = parse_limited_duration(
        &path,
        "owner_away",
        file_owner_away.as_deref(),
        DurationRule::WholeSecondsOrZero,
    )?
    .map(|value| value.as_secs());
    let override_host_name = validate_host(&path, overrides.host_name.clone())?;
    let (limits, limit_sources) = resolve_limits(&path, file_limits.unwrap_or_default())?;
    let defaults = Limits::default();
    let (listen, listen_source) = resolve(
        default_listen(),
        file_listen,
        (!overrides.listen.is_empty()).then(|| overrides.listen.clone()),
    );
    let (host_name, host_source) =
        resolve(None, file_host_name.map(Some), override_host_name.map(Some));
    let (away_secs, away_source) = resolve(
        defaults.away_secs,
        file_owner_away,
        overrides
            .owner_away_secs
            .map(|value| {
                validate_duration(
                    &path,
                    "owner_away",
                    Duration::from_secs(value),
                    DurationRule::WholeSecondsOrZero,
                )
                .map(|value| value.as_secs())
            })
            .transpose()?,
    );
    let limits = Limits {
        away_secs,
        ..limits
    };
    let sources = [
        ("listen", listen_source),
        ("host_name", host_source),
        ("owner_away", away_source),
    ]
    .into_iter()
    .chain(limit_sources)
    .collect();
    Ok(LoadedDaemon {
        settings: DaemonSettings {
            listen,
            host_name,
            limits,
        },
        sources,
    })
}

pub fn ensure_daemon_file(layout: &Layout) -> anyhow::Result<()> {
    ensure_file(&layout.daemon_config(), &daemon_template())
}

pub fn show_daemon(layout: &Layout, env_owner_away_secs: Option<u64>) -> anyhow::Result<String> {
    let loaded = load_daemon(
        layout,
        &Overrides {
            owner_away_secs: env_owner_away_secs,
            ..Overrides::default()
        },
    )?;
    let present = layout.daemon_config().exists();
    let mut out = format!(
        "daemon.toml: {} ({})\n",
        layout.daemon_config().display(),
        if present { "present" } else { "absent" }
    );
    for key in KEYS {
        let (_, source) = loaded
            .sources
            .iter()
            .find(|(name, _)| *name == key.name)
            .ok_or_else(|| anyhow!("missing source for key {}", key.name))?;
        let source = match source {
            Source::Default => "default",
            Source::File => "file",
            // Config show has only the environment override entry point.
            Source::Override => "env",
        };
        out.push_str(&format!(
            "{} = {}  ({source})\n",
            key.name,
            (key.display)(&loaded.settings)
        ));
    }
    Ok(out)
}

fn default_text(key: &Key, limits: &Limits) -> String {
    match key.default {
        DefaultValue::Listen => format!(
            "[{}]",
            default_listen()
                .iter()
                .map(|addr| format!("\"{addr}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        DefaultValue::HostName => "\"host-a\"".into(),
        DefaultValue::OwnerAway => {
            format!(
                "\"{}\"",
                format_duration(Duration::from_secs(limits.away_secs))
            )
        }
        DefaultValue::Counter(value) => value(limits).to_string(),
        DefaultValue::Duration(value) => {
            format!(
                "\"{}\"",
                format_duration(Duration::from_secs(value(limits)))
            )
        }
    }
}

pub fn daemon_template() -> String {
    let defaults = Limits::default();
    let mut template = String::from(
        "# A2AMX daemon policy. Restart the daemon to apply changes. The daemon writes this file once and never rewrites it.\n",
    );
    for key in KEYS {
        if key.name == "limits.max_pending_per_recipient" {
            template.push_str("# [limits]\n");
        }
        let short_name = key.name.rsplit('.').next().unwrap_or(key.name);
        template.push_str(&format!(
            "# {short_name}: {}\n# {short_name} = {}\n",
            key.description,
            default_text(key, &defaults)
        ));
    }
    template
}
