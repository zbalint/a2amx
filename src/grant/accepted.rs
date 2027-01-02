//! Accepted auto-grants file format.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail};

use super::table::all;

pub type Accepted = BTreeMap<String, BTreeSet<String>>;

/// Parse accepted auto-grants.toml entries by canonical project path.
pub fn parse_accepted(text: &str) -> Result<Accepted> {
    if text.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let root: toml::Table =
        toml::from_str(text).context("invalid accepted auto-grants.toml TOML")?;
    let (1, Some(projects)) = (
        root.len(),
        root.get("projects").and_then(toml::Value::as_table),
    ) else {
        bail!("accepted auto-grants.toml must contain only a projects table");
    };
    let mut accepted = BTreeMap::new();
    for (project, value) in projects {
        if !project.starts_with('/') {
            bail!("accepted auto-grants.toml project key is not absolute: {project}");
        }
        let names = known_grant_names(project, value)?;
        if !names.is_empty() {
            accepted.insert(project.clone(), names);
        }
    }
    Ok(accepted)
}

/// The recognised grant names of one project entry; unknown names are dropped.
fn known_grant_names(project: &str, value: &toml::Value) -> Result<BTreeSet<String>> {
    let table = value.as_table().ok_or_else(|| {
        anyhow::anyhow!("accepted auto-grants.toml project {project} is not a table")
    })?;
    if table.len() != 1 || !table.contains_key("grants") {
        bail!("accepted auto-grants.toml project {project} must contain only grants");
    }
    let grants = table["grants"].as_array().ok_or_else(|| {
        anyhow::anyhow!("accepted auto-grants.toml project {project} grants is not a list")
    })?;
    let mut names = BTreeSet::new();
    for grant in grants {
        let name = grant.as_str().ok_or_else(|| {
            anyhow::anyhow!("accepted auto-grants.toml project {project} has a non-string grant")
        })?;
        if all().iter().any(|row| row.name == name) {
            names.insert(name.to_owned());
        }
    }
    Ok(names)
}

/// Render accepted auto-grants.toml entries by canonical project path.
pub fn render_accepted(accepted: &Accepted) -> String {
    let mut projects = toml::Table::new();
    for (project, grants) in accepted {
        if grants.is_empty() {
            continue;
        }
        let grants = grants
            .iter()
            .cloned()
            .map(toml::Value::String)
            .collect::<Vec<_>>();
        let mut table = toml::Table::new();
        table.insert("grants".to_owned(), toml::Value::Array(grants));
        projects.insert(project.clone(), toml::Value::Table(table));
    }
    if projects.is_empty() {
        return String::new();
    }
    let mut root = toml::Table::new();
    root.insert("projects".to_owned(), toml::Value::Table(projects));
    match toml::to_string(&toml::Value::Table(root)) {
        Ok(rendered) => rendered,
        Err(error) => unreachable!("generated accepted auto-grants.toml are serializable: {error}"),
    }
}
