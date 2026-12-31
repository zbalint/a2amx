use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};

use crate::config::Provider;
use crate::layout::Layout;

const MAX_FILE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Bot,
    App,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Credentials {
    Discord(crate::discord::Token),
    Slack {
        bot: crate::slack::BotToken,
        app: crate::slack::AppToken,
    },
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub layout: Layout,
    pub credentials: Credentials,
    pub workspace_id: String,
    pub config: crate::config::GatewaySettings,
    pub pairing: Option<Pairing>,
}

impl Loaded {
    pub fn provider(&self) -> Provider {
        match self.credentials {
            Credentials::Discord(_) => Provider::Discord,
            Credentials::Slack { .. } => Provider::Slack,
        }
    }
}

pub fn token_files(layout: &Layout, provider: Provider) -> Vec<PathBuf> {
    match provider {
        Provider::Discord => vec![layout.discord_token()],
        Provider::Slack => vec![layout.slack_bot_token(), layout.slack_app_token()],
    }
}

fn read_token_file(path: &Path, expected_prefix: Option<&str>) -> anyhow::Result<String> {
    let bytes = read_secure(path)?;
    let token = String::from_utf8(bytes)
        .with_context(|| format!("{} is not UTF-8", path.display()))?
        .trim()
        .to_owned();
    if token.is_empty() {
        bail!("{} is empty", path.display());
    }
    if let Some(prefix) = expected_prefix
        && !token.starts_with(prefix)
    {
        bail!("{} must start with {prefix}", path.display());
    }
    Ok(token)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pairing {
    #[serde(alias = "guild_id")]
    pub workspace_id: String,
    pub user_id: String,
}

/// The provider's tokens, each read from its own file with its prefix rule (bot before app).
fn load_credentials(layout: &Layout, provider: Provider) -> anyhow::Result<Credentials> {
    let paths = token_files(layout, provider);
    match provider {
        Provider::Discord => Ok(Credentials::Discord(crate::discord::Token::new(
            read_token_file(&paths[0], None)?,
        ))),
        Provider::Slack => Ok(Credentials::Slack {
            bot: crate::slack::BotToken::new(read_token_file(&paths[0], Some("xoxb-"))?),
            app: crate::slack::AppToken::new(read_token_file(&paths[1], Some("xapp-"))?),
        }),
    }
}

/// The pairing record, or `None` when there is no pairing file.
fn load_pairing(
    layout: &Layout,
    provider: Provider,
    workspace_id: &str,
) -> anyhow::Result<Option<Pairing>> {
    let pairing_path = layout.pairing();
    match fs::symlink_metadata(&pairing_path) {
        Ok(_) => {
            let bytes = read_secure(&pairing_path)?;
            let pairing: Pairing = serde_json::from_slice(&bytes)
                .with_context(|| format!("invalid pairing file {}", pairing_path.display()))?;
            validate_pairing(&pairing, provider, workspace_id, &pairing_path)?;
            Ok(Some(pairing))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).with_context(|| format!("cannot inspect {}", pairing_path.display()))
        }
    }
}

pub fn load(home: &Path) -> anyhow::Result<Loaded> {
    let layout = crate::layout::Layout::new(home.to_owned());
    let gateway_dir = layout.gateway_state_dir();
    let metadata = fs::symlink_metadata(&gateway_dir)
        .with_context(|| format!("cannot inspect {}", gateway_dir.display()))?;
    if !metadata.file_type().is_dir() {
        bail!(
            "gateway state path is not a directory: {}",
            gateway_dir.display()
        );
    }
    let loaded_config = crate::config::load_gateway(&layout)?;
    let credentials = load_credentials(&layout, loaded_config.provider)?;
    let config_path = layout.gateway_config();
    let workspace_id = loaded_config.workspace_id.clone().ok_or_else(|| {
        let hint = match loaded_config.provider {
            Provider::Discord => "not set; add workspace_id = \"<your Discord server id>\"",
            Provider::Slack => "not set; add workspace_id = \"<your Slack workspace id>\"",
        };
        crate::config::file_error(&config_path, "workspace_id", hint)
    })?;
    let pairing = load_pairing(&layout, loaded_config.provider, &workspace_id)?;
    Ok(Loaded {
        layout,
        credentials,
        workspace_id,
        config: loaded_config.settings,
        pairing,
    })
}

pub fn write_token(
    home: &Path,
    provider: Provider,
    kind: TokenKind,
    token: &str,
) -> anyhow::Result<()> {
    if token.is_empty() {
        bail!("gateway token is empty");
    }
    let layout = Layout::new(home.to_owned());
    let path = match (provider, kind) {
        (Provider::Discord, TokenKind::Bot) => {
            if token.starts_with("xoxb-") || token.starts_with("xapp-") {
                bail!(
                    "that looks like a Slack token, but gateway.toml selects discord: set provider = \"slack\" first"
                );
            }
            layout.discord_token()
        }
        (Provider::Discord, TokenKind::App) => {
            bail!("the Discord provider has no app token");
        }
        (Provider::Slack, TokenKind::Bot) => {
            if !token.starts_with("xoxb-") {
                bail!("Slack bot token must start with xoxb-");
            }
            layout.slack_bot_token()
        }
        (Provider::Slack, TokenKind::App) => {
            if !token.starts_with("xapp-") {
                bail!("Slack app token must start with xapp-");
            }
            layout.slack_app_token()
        }
    };
    atomic_write(&path, token.as_bytes(), 0o600)
}

pub fn write_pairing(home: &Path, provider: Provider, pairing: &Pairing) -> anyhow::Result<()> {
    if !provider.valid_workspace_id(&pairing.workspace_id)
        || !provider.valid_user_id(&pairing.user_id)
    {
        bail!("invalid pairing ids for the {} provider", provider.label());
    }
    let layout = Layout::new(home.to_owned());
    let payload = serde_json::to_vec(pairing)?;
    atomic_write(&layout.pairing(), &payload, 0o600)
}

fn validate_pairing(
    pairing: &Pairing,
    provider: Provider,
    workspace_id: &str,
    path: &Path,
) -> anyhow::Result<()> {
    if !provider.valid_workspace_id(&pairing.workspace_id)
        || !provider.valid_user_id(&pairing.user_id)
    {
        bail!(
            "{} was not made for the {} provider; delete it and run `a2amx gateway up --pair`",
            path.display(),
            provider.label()
        );
    }
    if pairing.workspace_id != workspace_id {
        bail!(
            "{} belongs to another workspace than workspace_id in gateway.toml; delete it and run `a2amx gateway up --pair`",
            path.display()
        );
    }
    Ok(())
}

pub(crate) fn valid_name(value: &str) -> bool {
    if value.is_empty() || value.len() > 100 {
        return false;
    }
    let bytes = value.as_bytes();
    (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

pub(crate) fn read_secure(path: &Path) -> anyhow::Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::CLOEXEC).bits() as i32)
        .open(path)
        .with_context(|| format!("cannot open secure file {}", path.display()))?;
    let metadata = file
        .metadata()
        .with_context(|| format!("cannot stat secure file {}", path.display()))?;
    let mode = metadata.mode();
    let uid = rustix::process::geteuid().as_raw();
    if !metadata.file_type().is_file() {
        bail!("secure file is not regular: {}", path.display());
    }
    if metadata.uid() != uid {
        bail!("secure file is not owned by this user: {}", path.display());
    }
    if mode & 0o077 != 0 {
        bail!("secure file permissions are too broad: {}", path.display());
    }
    let mut bytes = Vec::new();
    file.take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .with_context(|| format!("cannot read secure file {}", path.display()))?;
    if bytes.len() > MAX_FILE_BYTES {
        bail!("secure file exceeds 64 KiB: {}", path.display());
    }
    Ok(bytes)
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> anyhow::Result<()> {
    let random = crate::daemon::random_hex::<4>()?;
    let temp = path.with_file_name(format!(
        ".{}.tmp-{random}",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let result = (|| -> anyhow::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(OFlags::CLOEXEC.bits() as i32)
            .mode(mode)
            .open(&temp)
            .with_context(|| format!("cannot create temporary file for {}", path.display()))?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path).with_context(|| format!("cannot replace {}", path.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
