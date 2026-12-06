use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, anyhow};
use serde::Deserialize;

use super::{
    DurationRule, Source, append_template_keys, ensure_file, file_error, format_duration,
    parse_counter, parse_limited_duration, resolve, source_label,
};
use crate::layout::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Discord,
    Slack,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::Slack => "slack",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Discord, Self::Slack]
            .into_iter()
            .find(|provider| provider.label() == value)
    }

    pub fn valid_workspace_id(self, id: &str) -> bool {
        match self {
            Self::Discord => crate::discord::valid_id(id),
            Self::Slack => crate::slack::valid_workspace_id(id),
        }
    }

    pub fn valid_user_id(self, id: &str) -> bool {
        match self {
            Self::Discord => crate::discord::valid_id(id),
            Self::Slack => crate::slack::valid_user_id(id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedBot {
    pub name: String,
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAllowedBot {
    name: String,
    user_id: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GatewayFile {
    provider: Option<String>,
    workspace_id: Option<String>,
    guild_id: Option<String>,
    control_category: Option<String>,
    control_channel: Option<String>,
    max_members: Option<u64>,
    sync: Option<String>,
    idle: Option<String>,
    member_check: Option<String>,
    reconnect: Option<String>,
    api_base: Option<String>,
    gateway_url: Option<String>,
    away_tag: Option<bool>,
    away_tag_bots: Option<Vec<String>>,
    allowed_bots: Option<Vec<FileAllowedBot>>,
}

#[derive(Debug, Clone)]
pub struct GatewaySettings {
    pub control_category: String,
    pub control_channel: String,
    pub max_members: u64,
    pub sync: Duration,
    pub idle: Duration,
    pub member_check: Duration,
    pub reconnect: Duration,
    pub api_base: String,
    pub gateway_url: String,
    pub away_tag: bool,
    pub away_tag_bots: Vec<String>,
    pub allowed_bots: Vec<AllowedBot>,
}

#[derive(Debug, Clone)]
pub struct LoadedGateway {
    pub provider: Provider,
    pub workspace_id: Option<String>,
    pub settings: GatewaySettings,
    pub sources: Vec<(&'static str, Source)>,
}

#[derive(Clone, Copy)]
struct GatewayKey {
    name: &'static str,
    description: &'static str,
    example: &'static str,
    display: fn(&LoadedGateway) -> String,
}

fn gateway_display_provider(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", loaded.provider.label())
}
fn gateway_display_workspace(loaded: &LoadedGateway) -> String {
    loaded
        .workspace_id
        .as_deref()
        .map(|value| format!("\"{value}\""))
        .unwrap_or_else(|| "(unset)".into())
}
fn gateway_display_category(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", loaded.settings.control_category)
}
fn gateway_display_channel(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", loaded.settings.control_channel)
}
fn gateway_display_members(loaded: &LoadedGateway) -> String {
    loaded.settings.max_members.to_string()
}
fn gateway_display_sync(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", format_duration(loaded.settings.sync))
}
fn gateway_display_idle(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", format_duration(loaded.settings.idle))
}
fn gateway_display_member_check(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", format_duration(loaded.settings.member_check))
}
fn gateway_display_reconnect(loaded: &LoadedGateway) -> String {
    format!("\"{}\"", format_duration(loaded.settings.reconnect))
}
fn gateway_display_away_tag(loaded: &LoadedGateway) -> String {
    loaded.settings.away_tag.to_string()
}
fn gateway_display_away_tag_bots(loaded: &LoadedGateway) -> String {
    format!(
        "[{}]",
        loaded
            .settings
            .away_tag_bots
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
fn gateway_display_allowed_bots(loaded: &LoadedGateway) -> String {
    format!(
        "[{}]",
        loaded
            .settings
            .allowed_bots
            .iter()
            .map(|bot| format!("\"{}\"", bot.name))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

const GATEWAY_KEYS: &[GatewayKey] = &[
    GatewayKey {
        name: "provider",
        description: "Chat provider the gateway talks to: \"discord\" or \"slack\".",
        example: "\"discord\"",
        display: gateway_display_provider,
    },
    GatewayKey {
        name: "workspace_id",
        description: "ID of the chat workspace: the Discord server ID or the Slack workspace ID (required to run the gateway).",
        example: "\"123456789012345678\"",
        display: gateway_display_workspace,
    },
    GatewayKey {
        name: "control_category",
        description: "Discord category for the control channel.",
        example: "\"a2amx\"",
        display: gateway_display_category,
    },
    GatewayKey {
        name: "control_channel",
        description: "Discord channel used for control messages.",
        example: "\"control\"",
        display: gateway_display_channel,
    },
    GatewayKey {
        name: "max_members",
        description: "Pause the gateway when the server exceeds this member count.",
        example: "2",
        display: gateway_display_members,
    },
    GatewayKey {
        name: "sync",
        description: "Interval between Discord synchronization checks.",
        example: "\"15s\"",
        display: gateway_display_sync,
    },
    GatewayKey {
        name: "idle",
        description: "Interval between idle gateway checks.",
        example: "\"1s\"",
        display: gateway_display_idle,
    },
    GatewayKey {
        name: "member_check",
        description: "Interval between member-count checks.",
        example: "\"1m\"",
        display: gateway_display_member_check,
    },
    GatewayKey {
        name: "reconnect",
        description: "Delay before reconnecting after a gateway failure.",
        example: "\"5s\"",
        display: gateway_display_reconnect,
    },
    GatewayKey {
        name: "away_tag",
        description: "Tag the paired owner (and away_tag_bots) on Slack messages to human:owner while the owner is away.",
        example: "false",
        display: gateway_display_away_tag,
    },
    GatewayKey {
        name: "away_tag_bots",
        description: "Allowlisted bot names from [[allowed_bots]] to also tag on away messages for Both-mode senders.",
        example: "[]",
        display: gateway_display_away_tag_bots,
    },
    GatewayKey {
        name: "allowed_bots",
        description: "Slack bots allowed to message sessions ([[allowed_bots]] tables).",
        example: "[]",
        display: gateway_display_allowed_bots,
    },
];

const MAX_ALLOWED_BOTS: usize = 16;

fn parse_away_tag(
    path: &Path,
    provider: Provider,
    raw: Option<bool>,
) -> anyhow::Result<(bool, Source)> {
    match raw {
        None => Ok((false, Source::Default)),
        Some(false) => Ok((false, Source::File)),
        Some(true) if provider != Provider::Slack => Err(file_error(
            path,
            "away_tag",
            format!(
                "only supported for provider \"slack\", not \"{}\"",
                provider.label()
            ),
        )),
        Some(true) => Ok((true, Source::File)),
    }
}

fn parse_away_tag_bot(
    path: &Path,
    allowed_bots: &[AllowedBot],
    accepted: &[String],
    name: String,
) -> anyhow::Result<String> {
    if accepted.contains(&name) {
        return Err(file_error(
            path,
            "away_tag_bots",
            format!("duplicate bot name \"{name}\""),
        ));
    }
    if !allowed_bots.iter().any(|bot| bot.name == name) {
        let known = if allowed_bots.is_empty() {
            "none".to_owned()
        } else {
            allowed_bots
                .iter()
                .map(|bot| bot.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(file_error(
            path,
            "away_tag_bots",
            format!("unknown bot \"{name}\" (known allowed_bots: {known})"),
        ));
    }
    Ok(name)
}

fn parse_away_tag_bots(
    path: &Path,
    allowed_bots: &[AllowedBot],
    raw: Option<Vec<String>>,
) -> anyhow::Result<(Vec<String>, Source)> {
    let Some(entries) = raw else {
        return Ok((Vec::new(), Source::Default));
    };
    let mut bots = Vec::with_capacity(entries.len());
    for name in entries {
        bots.push(parse_away_tag_bot(path, allowed_bots, &bots, name)?);
    }
    Ok((bots, Source::File))
}

fn parse_allowed_bot(
    path: &Path,
    entry: FileAllowedBot,
    accepted: &[AllowedBot],
) -> anyhow::Result<AllowedBot> {
    if !crate::messaging::valid_bot_name(&entry.name) {
        return Err(file_error(
            path,
            "allowed_bots.name",
            "must match [a-z0-9][a-z0-9-]{0,31}",
        ));
    }
    if accepted.iter().any(|bot| bot.name == entry.name) {
        return Err(file_error(
            path,
            "allowed_bots.name",
            format!("duplicate bot name \"{}\"", entry.name),
        ));
    }
    if !crate::slack::valid_user_id(&entry.user_id) {
        return Err(file_error(
            path,
            "allowed_bots.user_id",
            "must be a Slack user ID (U or W followed by capital letters and digits)",
        ));
    }
    if accepted.iter().any(|bot| bot.user_id == entry.user_id) {
        return Err(file_error(
            path,
            "allowed_bots.user_id",
            format!("duplicate user_id \"{}\"", entry.user_id),
        ));
    }
    Ok(AllowedBot {
        name: entry.name,
        user_id: entry.user_id,
    })
}

fn parse_allowed_bots(
    path: &Path,
    provider: Provider,
    raw: Option<Vec<FileAllowedBot>>,
) -> anyhow::Result<(Vec<AllowedBot>, Source)> {
    let Some(entries) = raw else {
        return Ok((Vec::new(), Source::Default));
    };
    if provider != Provider::Slack {
        return Err(file_error(
            path,
            "allowed_bots",
            format!(
                "only supported for provider \"slack\", not \"{}\"",
                provider.label()
            ),
        ));
    }
    if entries.len() > MAX_ALLOWED_BOTS {
        return Err(file_error(
            path,
            "allowed_bots",
            format!("at most {MAX_ALLOWED_BOTS} entries are allowed"),
        ));
    }
    let mut bots = Vec::with_capacity(entries.len());
    for entry in entries {
        bots.push(parse_allowed_bot(path, entry, &bots)?);
    }
    Ok((bots, Source::File))
}

fn parse_provider(path: &Path, raw: Option<&str>) -> anyhow::Result<(Provider, Source)> {
    let Some(raw) = raw else {
        return Ok((Provider::Discord, Source::Default));
    };
    let Some(provider) = Provider::parse(raw) else {
        return Err(file_error(
            path,
            "provider",
            "must be one of: discord, slack",
        ));
    };
    Ok((provider, Source::File))
}

fn resolve_workspace_id(
    path: &Path,
    provider: Provider,
    workspace_id: Option<String>,
    guild_id: Option<String>,
) -> anyhow::Result<(Option<String>, Source)> {
    let (key, value) = match (workspace_id, guild_id) {
        (Some(value), None) => ("workspace_id", value),
        (None, Some(value)) => ("guild_id", value),
        (None, None) => return Ok((None, Source::Default)),
        (Some(_), Some(_)) => {
            return Err(file_error(
                path,
                "workspace_id",
                "guild_id is the old name of this key; set only one",
            ));
        }
    };
    if !provider.valid_workspace_id(&value) {
        let expected = match provider {
            Provider::Discord => "must be 1 to 20 digits",
            Provider::Slack => {
                "must be a Slack workspace ID (T followed by capital letters and digits)"
            }
        };
        return Err(file_error(path, key, expected));
    }
    Ok((Some(value), Source::File))
}

fn read_gateway_file(path: &Path) -> anyhow::Result<GatewayFile> {
    let text = match fs::symlink_metadata(path) {
        Ok(_) => {
            let bytes = crate::relay_files::read_secure(path)?;
            String::from_utf8(bytes)
                .map_err(|_| anyhow!("{}: gateway.toml is not UTF-8", path.display()))?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(GatewayFile::default());
        }
        Err(error) => {
            return Err(error).with_context(|| format!("cannot inspect {}", path.display()));
        }
    };
    toml::from_str(&text).map_err(|error| anyhow!("{}: {error}", path.display()))
}

fn parse_millis(
    path: &Path,
    key: &'static str,
    raw: Option<&str>,
) -> anyhow::Result<Option<Duration>> {
    raw.map(|value| parse_limited_duration(path, key, value, DurationRule::Millis))
        .transpose()
}

fn check_control_names(path: &Path, file: &GatewayFile) -> anyhow::Result<()> {
    for (key, value) in [
        ("control_category", file.control_category.as_deref()),
        ("control_channel", file.control_channel.as_deref()),
    ] {
        if let Some(value) = value
            && !crate::relay_files::valid_name(value)
        {
            return Err(file_error(
                path,
                key,
                "must start with a lowercase letter or digit and contain only lowercase letters, digits, or '-'",
            ));
        }
    }
    Ok(())
}

fn resolve_settings(
    path: &Path,
    provider: Provider,
    file: GatewayFile,
) -> anyhow::Result<(GatewaySettings, Vec<(&'static str, Source)>)> {
    check_control_names(path, &file)?;
    let max_members = file
        .max_members
        .map(|value| parse_counter(path, "max_members", value))
        .transpose()?;
    let sync = parse_millis(path, "sync", file.sync.as_deref())?;
    let idle = parse_millis(path, "idle", file.idle.as_deref())?;
    let member_check = parse_millis(path, "member_check", file.member_check.as_deref())?;
    let reconnect = parse_millis(path, "reconnect", file.reconnect.as_deref())?;
    let (control_category, category_source) =
        resolve("a2amx".to_owned(), file.control_category, None);
    let (control_channel, channel_source) =
        resolve("control".to_owned(), file.control_channel, None);
    let (max_members, members_source) = resolve(2, max_members, None);
    let (sync, sync_source) = resolve(Duration::from_secs(15), sync, None);
    let (idle, idle_source) = resolve(Duration::from_secs(1), idle, None);
    let (member_check, member_source) = resolve(Duration::from_secs(60), member_check, None);
    let (reconnect, reconnect_source) = resolve(Duration::from_secs(5), reconnect, None);
    let api_base = file
        .api_base
        .unwrap_or_else(|| "https://discord.com/api/v10".to_owned());
    let gateway_url = file
        .gateway_url
        .unwrap_or_else(|| "wss://gateway.discord.gg".to_owned());
    let (allowed_bots, allowed_bots_source) =
        parse_allowed_bots(path, provider, file.allowed_bots)?;
    let (away_tag, away_tag_source) = parse_away_tag(path, provider, file.away_tag)?;
    let (away_tag_bots, away_tag_bots_source) =
        parse_away_tag_bots(path, &allowed_bots, file.away_tag_bots)?;
    let settings = GatewaySettings {
        control_category,
        control_channel,
        max_members,
        sync,
        idle,
        member_check,
        reconnect,
        api_base,
        gateway_url,
        away_tag,
        away_tag_bots,
        allowed_bots,
    };
    let sources = vec![
        ("control_category", category_source),
        ("control_channel", channel_source),
        ("max_members", members_source),
        ("sync", sync_source),
        ("idle", idle_source),
        ("member_check", member_source),
        ("reconnect", reconnect_source),
        ("away_tag", away_tag_source),
        ("away_tag_bots", away_tag_bots_source),
        ("allowed_bots", allowed_bots_source),
    ];
    Ok((settings, sources))
}

pub fn load_gateway(layout: &Layout) -> anyhow::Result<LoadedGateway> {
    let path = layout.gateway_config();
    let mut file = read_gateway_file(&path)?;
    let (provider, provider_source) = parse_provider(&path, file.provider.as_deref())?;
    let (workspace_id, workspace_source) = resolve_workspace_id(
        &path,
        provider,
        file.workspace_id.take(),
        file.guild_id.take(),
    )?;
    let (settings, rest) = resolve_settings(&path, provider, file)?;
    let mut sources = vec![
        ("provider", provider_source),
        ("workspace_id", workspace_source),
    ];
    sources.extend(rest);
    Ok(LoadedGateway {
        provider,
        workspace_id,
        settings,
        sources,
    })
}

pub fn gateway_template() -> String {
    let mut text = String::from(
        "# A2AMX gateway settings. Restart the gateway to apply changes. a2amx writes this file once and never rewrites it.\n",
    );
    append_template_keys(
        &mut text,
        GATEWAY_KEYS
            .iter()
            .filter(|key| key.name != "allowed_bots")
            .map(|key| (key.name, key.description, key.example)),
    );
    text.push_str(
        "# allowed_bots: Slack bots allowed to message sessions. Any [[allowed_bots]] tables must come last in the file.\n\
# [[allowed_bots]]\n\
# name = \"assistant\"\n\
# user_id = \"U0123456789\"\n",
    );
    text
}

pub fn ensure_gateway_file(layout: &Layout) -> anyhow::Result<()> {
    ensure_file(&layout.gateway_config(), &gateway_template())
}

pub fn show_gateway(layout: &Layout) -> anyhow::Result<String> {
    let loaded = load_gateway(layout)?;
    let path = layout.gateway_config();
    let mut out = format!(
        "gateway.toml: {} ({})\n",
        path.display(),
        if path.exists() { "present" } else { "absent" }
    );
    for key in GATEWAY_KEYS {
        let source = loaded
            .sources
            .iter()
            .find(|(name, _)| *name == key.name)
            .map(|(_, source)| source_label(*source))
            .unwrap_or("default");
        out.push_str(&format!(
            "{} = {}  ({source})\n",
            key.name,
            (key.display)(&loaded)
        ));
    }
    Ok(out)
}
