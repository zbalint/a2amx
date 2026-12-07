use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use rustix::fs::OFlags;

mod client_file;
mod daemon_file;
mod gateway_file;

pub use client_file::{
    ClientOverrides, ClientSettings, LoadedClient, client_template, ensure_client_file,
    load_client, show_client,
};
pub use daemon_file::{
    DaemonSettings, LoadedDaemon, Overrides, daemon_template, ensure_daemon_file, load_daemon,
    show_daemon,
};
pub use gateway_file::{
    AllowedBot, GatewaySettings, LoadedGateway, Provider, ensure_gateway_file, gateway_template,
    load_gateway, show_gateway,
};

const MAX_FILE_BYTES: usize = 64 * 1024;
// shortcut: ten years bounds Instant arithmetic while allowing any sensible operator lifetime.
const MAX_DURATION_SECS: u64 = 3650 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    File,
    Override,
}

fn resolve<T: Clone>(default: T, file: Option<T>, override_value: Option<T>) -> (T, Source) {
    if let Some(value) = override_value {
        (value, Source::Override)
    } else if let Some(value) = file {
        (value, Source::File)
    } else {
        (default, Source::Default)
    }
}

pub(crate) fn file_error(path: &Path, key: &str, message: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("{}: key {}: {}", path.display(), key, message)
}

fn read_config(path: &Path) -> anyhow::Result<Option<String>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    let file_name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("configuration");
    let metadata = file
        .metadata()
        .with_context(|| format!("cannot inspect {}", path.display()))?;
    if !metadata.file_type().is_file() {
        bail!("{}: {file_name} is not a regular file", path.display());
    }
    let mut bytes = Vec::with_capacity(MAX_FILE_BYTES + 1);
    file.take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .with_context(|| format!("cannot read {}", path.display()))?;
    if bytes.len() > MAX_FILE_BYTES {
        bail!("{}: {file_name} exceeds 65536 bytes", path.display());
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| anyhow!("{}: {file_name} is not UTF-8", path.display()))?;
    Ok(Some(text))
}

fn parse_counter<T>(path: &Path, key: &'static str, value: Option<T>) -> anyhow::Result<Option<T>>
where
    T: PartialEq + From<u8>,
{
    value
        .map(|value| {
            if value == T::from(0) {
                bail!(
                    "{}: key {}: 0 is not allowed; use 1 or more",
                    path.display(),
                    key
                );
            }
            Ok(value)
        })
        .transpose()
}

#[derive(Debug, Clone, Copy)]
enum DurationRule {
    WholeSeconds,
    WholeSecondsOrZero,
    Millis,
}

impl DurationRule {
    fn bounds(self) -> (Duration, bool, &'static str) {
        match self {
            Self::WholeSeconds => (Duration::from_secs(1), true, "1s"),
            Self::WholeSecondsOrZero => (Duration::ZERO, true, "0s"),
            Self::Millis => (Duration::from_millis(1), false, "1ms"),
        }
    }
}

fn validate_duration(
    path: &Path,
    key: &'static str,
    duration: Duration,
    rule: DurationRule,
) -> anyhow::Result<Duration> {
    let (minimum, whole_seconds, minimum_text) = rule.bounds();
    let range_error = || {
        anyhow!(
            "{}: key {}: duration must be between {} and 3650d",
            path.display(),
            key,
            minimum_text
        )
    };
    if duration > Duration::from_secs(MAX_DURATION_SECS) {
        return Err(range_error());
    }
    if whole_seconds && duration.subsec_nanos() != 0 {
        bail!(
            "{}: key {}: duration must be a whole number of seconds",
            path.display(),
            key
        );
    }
    if duration < minimum {
        return Err(range_error());
    }
    Ok(duration)
}

fn parse_limited_duration(
    path: &Path,
    key: &'static str,
    text: Option<&str>,
    rule: DurationRule,
) -> anyhow::Result<Option<Duration>> {
    text.map(|text| {
        let duration = parse_duration(text).map_err(|error| file_error(path, key, error))?;
        validate_duration(path, key, duration, rule)
    })
    .transpose()
}

fn ensure_file(path: &Path, text: &str) -> anyhow::Result<()> {
    let mut file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("cannot create {}", path.display()));
        }
    };
    if let Err(error) = file
        .write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
    {
        let _ = fs::remove_file(path);
        return Err(error).with_context(|| format!("cannot write {}", path.display()));
    }
    Ok(())
}

fn append_template_keys(
    text: &mut String,
    keys: impl IntoIterator<Item = (&'static str, &'static str, &'static str)>,
) {
    for (name, description, example) in keys {
        text.push_str(&format!("# {name}: {description}\n# {name} = {example}\n"));
    }
}

fn source_label(source: Source) -> &'static str {
    match source {
        Source::Default => "default",
        Source::File => "file",
        Source::Override => "override",
    }
}

pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let (digits, unit) = ["ms", "s", "m", "h", "d"]
        .iter()
        .find_map(|unit| text.strip_suffix(unit).map(|digits| (digits, *unit)))
        .unwrap_or((text, ""));
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "{text:?} is not a duration; use digits followed by ms, s, m, h or d"
        ));
    }
    let multiplier = match unit {
        "ms" => 1,
        "s" => 1000,
        "m" => 60 * 1000,
        "h" => 3600 * 1000,
        "d" => 86400 * 1000,
        _ => {
            return Err(format!(
                "{text:?} is not a duration; use digits followed by ms, s, m, h or d"
            ));
        }
    };
    let value = digits
        .parse::<u64>()
        .map_err(|_| format!("{text:?} overflows u64"))?;
    let milliseconds = value
        .checked_mul(multiplier)
        .ok_or_else(|| format!("{text:?} overflows u64"))?;
    Ok(Duration::from_millis(milliseconds))
}

pub fn format_duration(duration: Duration) -> String {
    if duration.subsec_nanos() != 0 {
        return format!("{}ms", duration.as_millis());
    }
    let seconds = duration.as_secs();
    if seconds == 0 {
        return "0s".into();
    }
    for (unit, size) in [("d", 86400), ("h", 3600), ("m", 60)] {
        if seconds.is_multiple_of(size) {
            return format!("{}{}", seconds / size, unit);
        }
    }
    format!("{seconds}s")
}
