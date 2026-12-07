//! Pure project and git detection for confinement grants.

use crate::grant;

/// Grants whose marker exists, in grant-table order; only grants a team table may name.
pub fn detect(has_file: impl Fn(&str) -> bool) -> Vec<&'static str> {
    grant::all()
        .iter()
        .filter(|grant| {
            grant.team_default_ok
                && !grant.detect.is_empty()
                && grant.detect.iter().any(|marker| has_file(marker))
        })
        .map(|grant| grant.name)
        .collect()
}

/// Grants requested by the remotes in a git config, in grant-table order.
pub fn git_remote_grants(config: &str, has_host_path: impl Fn(&str) -> bool) -> Vec<&'static str> {
    table_order(remote_urls(config).flat_map(|url| url_grants(url, &has_host_path)))
}

/// Remote URL values found in the git config.
fn remote_urls(config: &str) -> impl Iterator<Item = &str> {
    let mut in_remote = false;
    config.lines().filter_map(move |raw_line| {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_remote = line.starts_with("[remote ");
            return None;
        }
        if !in_remote {
            return None;
        }
        let (key, raw_value) = line.split_once('=')?;
        if !(key.trim().eq_ignore_ascii_case("url") || key.trim().eq_ignore_ascii_case("pushurl")) {
            return None;
        }
        let value = raw_value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(value);
        Some(value)
    })
}

/// Grants requested by one remote URL.
fn url_grants(url: &str, has_host_path: &impl Fn(&str) -> bool) -> Vec<&'static str> {
    if is_ssh_url(url) {
        return vec!["ssh"];
    }
    if !url.starts_with("https://") {
        return Vec::new();
    }
    let mut grants = Vec::new();
    if has_host_path("~/.config/gh") {
        grants.push("gh");
    }
    if has_host_path("~/.git-credentials") || has_host_path("~/.config/git/credentials") {
        grants.push("git-credentials");
    }
    grants
}

/// Whether a remote URL uses SSH.
fn is_ssh_url(url: &str) -> bool {
    url.starts_with("ssh://")
        || url.starts_with("git+ssh://")
        // Scp form: host:path.
        || (!url.contains("://") && url.contains(':'))
}

/// What auto adds and `confine suggest` prints: cache plus detected grants.
pub fn grants(
    has_file: impl Fn(&str) -> bool,
    git_config: Option<&str>,
    has_host_path: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    let mut found = detect(has_file);
    if let Some(config) = git_config {
        found.extend(git_remote_grants(config, has_host_path));
    }
    found.push("cache");
    table_order(found)
}
/// Explain each grant that auto mode would add, preserving grant-table order.
pub fn explain(
    has_file: impl Fn(&str) -> bool,
    git_config: Option<&str>,
    has_host_path: impl Fn(&str) -> bool,
) -> Vec<(&'static str, String)> {
    let detected = detect(&has_file);
    let remotes: Vec<&'static str> = git_config
        .map(|config| git_remote_grants(config, &has_host_path))
        .unwrap_or_default();
    let mut found: Vec<(&'static str, String)> = grant::all()
        .iter()
        .filter_map(|grant| {
            if detected.contains(&grant.name) {
                // detect() selected this grant, so one of its markers is present.
                let marker = grant
                    .detect
                    .iter()
                    .copied()
                    .find(|marker| has_file(marker))?;
                Some((grant.name, format!("{marker} found")))
            } else if remotes.contains(&grant.name) {
                Some((grant.name, remote_reason(grant.name).to_owned()))
            } else {
                None
            }
        })
        // `cache` is not a detector outcome and is always added.
        .chain(std::iter::once((
            "cache",
            "always added by auto".to_owned(),
        )))
        .collect();
    // The same grant can come from both a marker and a remote (none do today, but
    // grant names are the only join); keep first in table order.
    let mut seen = std::collections::HashSet::new();
    found.retain(|(name, _)| seen.insert(*name));
    found
}

/// The fixed reason the section 3 table words for each remote-detected grant.
fn remote_reason(name: &str) -> &'static str {
    match name {
        "ssh" => "git remote uses ssh",
        "gh" => "git remote uses https and ~/.config/gh exists",
        "git-credentials" => "git remote uses https and a git credentials file exists",
        _ => "claimed by a git remote",
    }
}

/// Render one copyable grants line.
pub fn render(found: &[&'static str]) -> String {
    let names = found
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!("# Suggested grants:\ngrants = [{names}]\n")
}

fn table_order(found: impl IntoIterator<Item = &'static str>) -> Vec<&'static str> {
    let found = found.into_iter().collect::<std::collections::HashSet<_>>();
    grant::all()
        .iter()
        .filter(|grant| found.contains(grant.name))
        .map(|grant| grant.name)
        .collect()
}
