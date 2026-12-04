use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use anyhow::{Context, bail};
use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};

use crate::config::Provider;

const MAX_FILE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Loaded {
    pub layout: crate::layout::Layout,
    pub provider: Provider,
    pub token: String,
    pub workspace_id: String,
    pub config: crate::config::GatewaySettings,
    pub pairing: Option<Pairing>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pairing {
    #[serde(alias = "guild_id")]
    pub workspace_id: String,
    pub user_id: String,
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
    let token_path = layout.discord_token();
    let token = read_secure(&token_path)?;
    let token = String::from_utf8(token)
        .with_context(|| format!("{} is not UTF-8", token_path.display()))?
        .trim()
        .to_owned();
    if token.is_empty() {
        bail!("{} is empty", token_path.display());
    }
    let loaded_config = crate::config::load_gateway(&layout)?;
    let config_path = layout.gateway_config();
    let workspace_id = loaded_config.workspace_id.clone().ok_or_else(|| {
        crate::config::file_error(
            &config_path,
            "workspace_id",
            "not set; add workspace_id = \"<your Discord server id>\"",
        )
    })?;

    let pairing_path = layout.pairing();
    let pairing = match fs::symlink_metadata(&pairing_path) {
        Ok(_) => {
            let bytes = read_secure(&pairing_path)?;
            let pairing: Pairing = serde_json::from_slice(&bytes)
                .with_context(|| format!("invalid pairing file {}", pairing_path.display()))?;
            validate_pairing(
                &pairing,
                loaded_config.provider,
                &workspace_id,
                &pairing_path,
            )?;
            Some(pairing)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(error)
                .with_context(|| format!("cannot inspect {}", pairing_path.display()));
        }
    };
    Ok(Loaded {
        layout,
        provider: loaded_config.provider,
        token,
        workspace_id,
        config: loaded_config.settings,
        pairing,
    })
}

pub fn write_token(home: &Path, token: &str) -> anyhow::Result<()> {
    if token.is_empty() {
        bail!("gateway token is empty");
    }
    let layout = crate::layout::Layout::new(home.to_owned());
    atomic_write(&layout.discord_token(), token.as_bytes(), 0o600)
}

pub fn write_pairing(home: &Path, provider: Provider, pairing: &Pairing) -> anyhow::Result<()> {
    if !provider.valid_id(&pairing.workspace_id) || !provider.valid_id(&pairing.user_id) {
        bail!("pairing ids must be digit strings");
    }
    let layout = crate::layout::Layout::new(home.to_owned());
    let payload = serde_json::to_vec(pairing)?;
    atomic_write(&layout.pairing(), &payload, 0o600)
}

fn validate_pairing(
    pairing: &Pairing,
    provider: Provider,
    workspace_id: &str,
    path: &Path,
) -> anyhow::Result<()> {
    if !provider.valid_id(&pairing.workspace_id) || !provider.valid_id(&pairing.user_id) {
        bail!("invalid ids in {}", path.display());
    }
    if pairing.workspace_id != workspace_id {
        bail!("pairing workspace_id differs from config workspace_id");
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
