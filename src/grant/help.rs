//! Denial help and grant-list rendering.

use crate::wire::ConfineInfo;

use super::table::{Grant, all};

/// Explain the paths a confined session cannot reach and the options that open them.
pub fn denial_help(
    info: &ConfineInfo,
    cwd: Option<&str>,
    default_hides: &[String],
    exists: &dyn Fn(&str) -> bool,
) -> String {
    let present_defaults = present_default_hides(info, default_hides, exists);
    let mut output = access_summary(info, cwd);
    output.push_str(&hidden_line(info, &present_defaults));
    output.push_str("to open a denied path:\n");
    output.push_str(&grant_hints(info, exists));
    output.push_str(&uncovered_default_hint(&present_defaults));
    output.push_str(
        "any other home path  write = [\"PATH\"] in [session.confine], or --confine-write PATH\n",
    );
    output.push_str(
        "a grant goes in [session.confine] grants = [\"NAME\"], or --confine-grant NAME\n",
    );
    output.push_str(&session_overrides(info));
    output
}

/// The default hidden paths that exist on this host and that the session does not unhide; an
/// unhide entry matches a default when both are equal after trimming whitespace.
fn present_default_hides(
    info: &ConfineInfo,
    default_hides: &[String],
    exists: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    if info.no_default_hides {
        return Vec::new();
    }
    default_hides
        .iter()
        .filter(|path| {
            exists(path.as_str()) && !info.unhide.iter().any(|entry| entry.trim() == path.trim())
        })
        .cloned()
        .collect()
}

/// The confinement, writable, read-only and protected lines.
fn access_summary(info: &ConfineInfo, cwd: Option<&str>) -> String {
    let grant_names = info
        .grants
        .iter()
        .filter(|name| name.as_str() != "harness-config")
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let grant_names = if grant_names.is_empty() {
        "none"
    } else {
        grant_names.as_str()
    };
    let harness_config = info.grants.iter().any(|name| name == "harness-config");
    let mut output = format!(
        "confinement: {}; grants: {grant_names}",
        if info.auto { "auto" } else { "manual" }
    );
    if harness_config {
        output.push_str("; harness config");
    }
    output.push('\n');

    let mut writable = vec![format!(
        "working directory {}, its git directory",
        cwd.unwrap_or("unknown")
    )];
    if harness_config {
        writable.push("harness config".to_owned());
    }
    writable.extend(info.write.iter().cloned());
    output.push_str(&format!("writable: {}\n", writable.join(", ")));
    output.push_str("read-only: the rest of the home directory and the system\n");
    output.push_str(
        "protected (no option opens them): git hooks and config, the hooksPath target, tool directories on PATH inside writable paths, the a2amx state and runtime directories, /run/WSL, /mnt/wslg\n",
    );
    output
}

/// The hidden-paths summary line over present defaults and session hides.
fn hidden_line(info: &ConfineInfo, present_defaults: &[String]) -> String {
    let hidden = present_defaults
        .iter()
        .chain(&info.hide)
        .cloned()
        .collect::<Vec<_>>();
    if hidden.is_empty() {
        "hidden: nothing from the default set is present\n".to_owned()
    } else {
        format!("hidden (present on this host): {}\n", hidden.join(", "))
    }
}

/// One line per grant the session lacks whose paths exist on this host.
fn grant_hints(info: &ConfineInfo, exists: &dyn Fn(&str) -> bool) -> String {
    all()
        .iter()
        .filter(|row| !info.grants.iter().any(|name| name == row.name))
        .filter_map(|row| {
            let paths = present_paths(row, exists);
            (!paths.is_empty()).then(|| {
                let scope = if row.team_default_ok {
                    "team or session"
                } else {
                    "session only"
                };
                format!("  {}  grant {} ({scope})\n", paths.join(", "), row.name)
            })
        })
        .collect()
}

/// The distinct unhide and socket paths of a grant that exist on this host, in table order.
fn present_paths(row: &Grant, exists: &dyn Fn(&str) -> bool) -> Vec<&'static str> {
    let mut paths = Vec::new();
    for path in row.unhides.iter().chain(row.sockets.iter()) {
        if exists(path) && !paths.contains(path) {
            paths.push(*path);
        }
    }
    paths
}

/// The present default hides that no grant opens, which only `--confine-unhide` can.
fn uncovered_default_hint(present_defaults: &[String]) -> String {
    let opened_by_a_grant = |default: &str| {
        let default = default.trim_end_matches('/');
        all().iter().any(|row| {
            row.unhides
                .iter()
                .chain(row.sockets.iter())
                .any(|path| path.trim_end_matches('/') == default)
        })
    };
    let uncovered = present_defaults
        .iter()
        .map(String::as_str)
        .filter(|default| !opened_by_a_grant(default))
        .collect::<Vec<_>>();
    if uncovered.is_empty() {
        return String::new();
    }
    format!(
        "  {}  --confine-unhide PATH (no grant opens it)\n",
        uncovered.join(", ")
    )
}

/// The session's explicit unhide and hide override lines.
fn session_overrides(info: &ConfineInfo) -> String {
    let mut output = String::new();
    if !info.unhide.is_empty() {
        output.push_str(&format!(
            "this session also unhides: {}\n",
            info.unhide.join(", ")
        ));
    }
    if !info.hide.is_empty() {
        output.push_str(&format!(
            "this session also hides: {}\n",
            info.hide.join(", ")
        ));
    }
    output
}

/// Render the grants in stable table order for `a2amx confine list`.
pub fn render_list() -> String {
    let mut output = String::new();
    let name_width = all()
        .iter()
        .map(|grant| grant.name.len())
        .max()
        .unwrap_or(0)
        + 1;
    for grant in all() {
        let scope = if grant.team_default_ok {
            "team or session"
        } else {
            "session only"
        };
        output.push_str(&format!(
            "{:<name_width$}{:<15}{}\n",
            grant.name, scope, grant.exposes
        ));
        if let Some(escape) = grant.escape {
            output.push_str(&format!("  can escape: {escape}\n"));
        }
    }
    output.push_str(
        "Give a grant with --confine-grant NAME, or grants = [\"NAME\"] in [session.confine].",
    );
    output
}
