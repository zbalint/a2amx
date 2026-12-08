//! Reading a team file into sessions.

use std::collections::HashSet;

use anyhow::{Context, bail};
use serde::Deserialize;

use crate::messaging::{TeamScope, validate_name};

use super::confine_table::merge_confine;
use super::directory::team_name_for;
use super::resolve::resolve_team_sessions;
use super::validate::validate_sessions;
use super::{ConfineTable, TeamSession};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TeamFile {
    #[serde(default)]
    team: Option<String>,
    #[serde(default)]
    private: Option<bool>,
    #[serde(default)]
    allow_teams: Option<Vec<String>>,
    #[serde(default)]
    confine: Option<ConfineTable>,
    #[serde(default)]
    session: Vec<toml::Table>,
}

pub fn parse(text: &str, dir: &std::path::Path, global: bool) -> anyhow::Result<Vec<TeamSession>> {
    reject_renamed_allow(text)?;
    let file: TeamFile = toml::from_str(text).context("invalid team file")?;
    let TeamFile {
        team,
        private,
        allow_teams,
        confine,
        session,
    } = file;
    if team.is_some() && global {
        bail!("the global team file must not set team; the team is named after the directory");
    }
    let remedy = if global {
        "create an a2amx.toml here, or pass --file"
    } else {
        "set team in the file"
    };
    let team = match team {
        Some(team) => team,
        None => team_name_for(dir, remedy)?,
    };
    let scope = build_scope(team, private, allow_teams)?;
    let mut sessions = parse_raw_sessions(session, confine.as_ref())?;
    resolve_team_sessions(&mut sessions, &scope)?;
    validate_sessions(&sessions)?;
    Ok(sessions)
}

fn parse_raw_sessions(
    tables: Vec<toml::value::Table>,
    team_confine: Option<&ConfineTable>,
) -> anyhow::Result<Vec<TeamSession>> {
    let auto = team_confine.is_some_and(|table| table.auto == Some(true));
    let mut sessions = Vec::with_capacity(tables.len());
    for (index, mut table) in tables.into_iter().enumerate() {
        let own_confine = table
            .remove("confine")
            .map(|value| {
                value
                    .try_into()
                    .with_context(|| format!("session {}", index + 1))
            })
            .transpose()?;
        let mut session = session_from_table(index, table)?;
        session.confine = merge_confine(&session.name, team_confine, own_confine.as_ref())?;
        session.auto = auto;
        sessions.push(session);
    }
    Ok(sessions)
}

fn reject_renamed_allow(text: &str) -> anyhow::Result<()> {
    let Ok(root) = toml::from_str::<toml::Table>(text) else {
        return Ok(());
    };
    if root.contains_key("allow") {
        bail!("allow was renamed to allow_teams");
    }
    let Some(toml::Value::Array(sessions)) = root.get("session") else {
        return Ok(());
    };
    for (index, value) in sessions.iter().enumerate() {
        if value
            .as_table()
            .is_some_and(|table| table.contains_key("allow"))
        {
            bail!("session {}: allow was renamed to allow_agents", index + 1);
        }
    }
    Ok(())
}

fn build_scope(
    name: String,
    private: Option<bool>,
    allow_teams: Option<Vec<String>>,
) -> anyhow::Result<TeamScope> {
    if name.is_empty() {
        bail!("team must not be empty");
    }
    validate_name(&name).map_err(|error| anyhow::anyhow!("team {name:?}: {error}"))?;
    if name.ends_with('-') {
        bail!("team {name:?} must not end in '-'; the dash is added for you");
    }
    let private = private.unwrap_or(true);
    let allow_given = allow_teams.is_some();
    let allow = allow_teams.unwrap_or_default();
    if !private && allow_given {
        bail!("allow_teams needs a private team");
    }
    let mut seen = HashSet::with_capacity(allow.len());
    for entry in &allow {
        validate_name(entry)
            .map_err(|error| anyhow::anyhow!("allow_teams entry {entry:?}: {error}"))?;
        if entry == &name {
            bail!("allow_teams entry must not be the team itself");
        }
        if !seen.insert(entry) {
            bail!("allow_teams entry {entry:?} is repeated");
        }
    }
    Ok(TeamScope {
        name,
        private,
        allow,
        agents: Vec::new(),
    })
}

fn session_from_table(index: usize, mut table: toml::value::Table) -> anyhow::Result<TeamSession> {
    // A role-only session uses its role as the configuration name.
    if !table.contains_key("name") {
        match table.get("role") {
            Some(toml::Value::String(role)) => {
                if let Err(error) = validate_name(role) {
                    bail!(
                        "session {}: name taken from role {role:?}: {error}; set name explicitly",
                        index + 1
                    );
                }
                let name = role.clone();
                table.insert("name".into(), toml::Value::String(name));
            }
            Some(_) => {}
            None => bail!("session {}: name or role is required", index + 1),
        }
    }
    toml::Value::Table(table)
        .try_into()
        .with_context(|| format!("session {}", index + 1))
}
