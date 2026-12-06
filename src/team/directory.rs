use std::path::{Component, Path};

use anyhow::bail;

use crate::messaging::validate_name;

const MAX_TEAM_NAME: usize = 40;

/// User-data folders under `$HOME` where a global team file must not start.
const USER_DATA_FOLDERS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
    "Public",
    "Templates",
    "Library",
    "Applications",
];

/// System prefixes where a global team file is refused (`/mnt/wsl` and `/mnt/wslg` are owned by `is_wsl_system`).
const SYSTEM_DIRECTORIES: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/proc",
    "/run",
    "/sbin",
    "/sys",
    "/usr",
    "/snap",
    "/nix",
    "/lost+found",
    "/System",
    "/Library",
    "/Applications",
    "/private/etc",
    "/var/lib",
    "/var/log",
    "/var/cache",
    "/var/spool",
    "/var/mail",
];

/// Windows system directories under `/mnt/<drive>` where a global team file is refused.
const WINDOWS_SYSTEM_FOLDERS: &[&str] = &[
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
];

/// Top-level container directories where a global team file is refused.
const TOP_LEVEL_CONTAINERS: &[&str] = &[
    "/home",
    "/Users",
    "/root",
    "/tmp",
    "/var",
    "/opt",
    "/srv",
    "/mnt",
    "/media",
    "/Volumes",
    "/private",
    "/private/tmp",
    "/private/var",
];

/// Derive a team name from a project directory.
pub fn team_name_for(dir: &Path, remedy: &str) -> anyhow::Result<String> {
    let component = dir
        .file_name()
        .ok_or_else(|| {
            anyhow::anyhow!(
                "cannot derive a team name from directory {}; {remedy}",
                dir.display()
            )
        })?
        .to_string_lossy();
    let mut name = slug(&component);
    name.truncate(MAX_TEAM_NAME);
    let name = name.trim_end_matches('-');
    validate_name(name).map_err(|error| {
        anyhow::anyhow!(
            "cannot derive a valid team name {name:?} from directory {}: {error}; {remedy}",
            dir.display()
        )
    })?;
    Ok(name.to_owned())
}

fn slug(component: &str) -> String {
    let mut name = String::new();
    let mut separator = false;
    for byte in component.bytes() {
        if byte.is_ascii_alphanumeric() {
            if separator && !name.is_empty() {
                name.push('-');
            }
            name.push(byte.to_ascii_lowercase() as char);
            separator = false;
        } else {
            separator = true;
        }
    }
    name
}

/// Reject global team files in directories that are not project-like.
pub fn check_global_allowed(
    cwd: &Path,
    user_home: Option<&Path>,
    root: &Path,
) -> anyhow::Result<()> {
    let reason = home_reason(cwd, user_home)
        .or_else(|| system_reason(cwd, root))
        .or_else(|| container_reason(cwd));
    if let Some(reason) = reason {
        bail!(
            "refusing the global team file in {}: {reason}; create an a2amx.toml here, or pass --file, to start a team in this directory",
            cwd.display()
        );
    }
    Ok(())
}

fn home_reason(cwd: &Path, user_home: Option<&Path>) -> Option<&'static str> {
    if cwd.parent().is_none() {
        return Some("the filesystem root");
    }
    let home = user_home.filter(|home| home.is_absolute())?;
    if cwd == home || home.starts_with(cwd) {
        return Some("your home directory");
    }
    let below = cwd.strip_prefix(home).ok()?;
    let first = below.components().next().map(Component::as_os_str);
    if first.is_some_and(|component| component.to_string_lossy().starts_with('.')) {
        return Some("a hidden directory under your home directory");
    }
    if USER_DATA_FOLDERS
        .iter()
        .any(|name| below == Path::new(name))
    {
        return Some("a user-data folder");
    }
    None
}

fn system_reason(cwd: &Path, root: &Path) -> Option<&'static str> {
    if is_system_prefix(cwd, root) {
        return Some("the a2amx directory or a system directory");
    }
    let components: Vec<_> = cwd.components().collect();
    if is_wsl_system(&components) || is_windows_system(&components) {
        return Some("the a2amx directory or a system directory");
    }
    None
}

fn is_system_prefix(cwd: &Path, root: &Path) -> bool {
    cwd.starts_with(root)
        || SYSTEM_DIRECTORIES
            .iter()
            .any(|prefix| cwd.starts_with(prefix))
}

fn container_reason(cwd: &Path) -> Option<&'static str> {
    if TOP_LEVEL_CONTAINERS
        .iter()
        .any(|prefix| cwd == Path::new(prefix))
    {
        return Some("a top-level container directory");
    }
    if is_other_users_home(cwd) {
        return Some("another user's home directory");
    }
    let components: Vec<_> = cwd.components().collect();
    if components.len() == 3 && is_mnt_drive(&components) {
        return Some("a top-level container directory");
    }
    if is_windows_home(&components) {
        return Some("a Windows home directory");
    }
    None
}

fn is_other_users_home(cwd: &Path) -> bool {
    is_direct_child(cwd, Path::new("/home")) || is_direct_child(cwd, Path::new("/Users"))
}

fn is_direct_child(path: &Path, parent: &Path) -> bool {
    path.parent() == Some(parent)
}

fn is_component(components: &[Component<'_>], index: usize, name: &str) -> bool {
    components.get(index).is_some_and(|component| {
        component
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
    })
}

fn is_mnt_drive(components: &[Component<'_>]) -> bool {
    is_component(components, 1, "mnt")
        && components.get(2).is_some_and(|component| {
            let name = component.as_os_str().to_string_lossy();
            name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic()
        })
}

fn is_wsl_system(components: &[Component<'_>]) -> bool {
    is_component(components, 1, "mnt")
        && (is_component(components, 2, "wsl") || is_component(components, 2, "wslg"))
}

fn is_windows_system(components: &[Component<'_>]) -> bool {
    is_mnt_drive(components)
        && WINDOWS_SYSTEM_FOLDERS
            .iter()
            .any(|name| is_component(components, 3, name))
}

fn is_windows_home(components: &[Component<'_>]) -> bool {
    is_mnt_drive(components)
        && is_component(components, 3, "Users")
        && matches!(components.len(), 4 | 5)
}
