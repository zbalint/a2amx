//! The `[confine]` tables of a team file, their checks, and merging team and session tables.

use anyhow::bail;

use super::{ConfineTable, deduplicated_values};

fn validate_confine_list(session_name: &str, label: &str, values: &[String]) -> anyhow::Result<()> {
    if values.len() > crate::confine::MAX_LIST_ENTRIES {
        bail!(
            "session {session_name}: {label} has at most {} entries",
            crate::confine::MAX_LIST_ENTRIES
        );
    }
    if let Some(value) = values
        .iter()
        .find(|value| value.len() > crate::confine::MAX_PATH_BYTES)
    {
        bail!(
            "session {session_name}: {label} entry exceeds {} bytes: {value:?}",
            crate::confine::MAX_PATH_BYTES
        );
    }
    Ok(())
}

fn validate_confine_syntax(prefix: &str, table: &ConfineTable) -> anyhow::Result<()> {
    for (label, values) in [
        ("write", &table.write),
        ("hide", &table.hide),
        ("unhide", &table.unhide),
    ] {
        for value in values {
            crate::confine::check_entry_syntax(label, value)
                .map_err(|error| anyhow::anyhow!("{prefix}{error}"))?;
        }
    }
    Ok(())
}

fn validate_team_grants(team_grants: &[String]) -> anyhow::Result<()> {
    for name in team_grants {
        let grant = crate::grant::lookup(name)?;
        if !grant.team_default_ok {
            bail!(
                "[confine] grants: {name:?} exposes {}; grant it in the session that needs it, not team-wide",
                grant.exposes
            );
        }
    }
    Ok(())
}

fn validate_confine_tables(
    session_name: &str,
    team: Option<&ConfineTable>,
    own: Option<&ConfineTable>,
) -> anyhow::Result<()> {
    if let Some(table) = team {
        validate_confine_syntax("[confine] ", table)?;
        if table.auto == Some(true) && table.enabled == Some(false) {
            bail!("[confine] auto needs confinement; remove enabled = false");
        }
    }
    if own.is_some_and(|table| table.auto.is_some()) {
        bail!(
            "session {session_name}: auto belongs in the team's [confine] table, not [session.confine]"
        );
    }
    if team.is_some_and(|table| !table.keep_env.is_empty()) {
        bail!(
            "[confine] keep_env: a credential variable is returned per session, not team-wide; put keep_env in [session.confine]"
        );
    }
    if let Some(table) = own {
        validate_confine_syntax(&format!("session {session_name}: "), table)?;
    }
    if let Some(team_grants) = team.map(|table| &table.grants) {
        validate_team_grants(team_grants)?;
    }
    Ok(())
}

fn own_has_options(own: Option<&ConfineTable>) -> bool {
    own.is_some_and(|table| {
        !table.write.is_empty()
            || !table.hide.is_empty()
            || !table.unhide.is_empty()
            || !table.grants.is_empty()
            || !table.keep_env.is_empty()
            || table.default_hides.is_some()
    })
}

fn merge_confine_list(
    team: Option<&ConfineTable>,
    own: Option<&ConfineTable>,
    field: fn(&ConfineTable) -> &[String],
) -> Vec<String> {
    deduplicated_values(team.map_or(&[][..], field), own.map_or(&[][..], field))
}

pub(super) fn merge_confine(
    session_name: &str,
    team: Option<&ConfineTable>,
    own: Option<&ConfineTable>,
) -> anyhow::Result<Option<crate::confine::ConfineRequest>> {
    validate_confine_tables(session_name, team, own)?;
    let enabled = own
        .map(|table| table.enabled.unwrap_or(true))
        .or_else(|| team.map(|table| table.enabled.unwrap_or(true)))
        .unwrap_or(false);
    if own.is_some_and(|table| table.enabled == Some(false)) && own_has_options(own) {
        bail!(
            "session {session_name}: [confine] options are set but enabled = false; remove the options or the enabled = false"
        );
    }
    if !enabled {
        return Ok(None);
    }
    let write = merge_confine_list(team, own, |table| &table.write);
    let hide = merge_confine_list(team, own, |table| &table.hide);
    let unhide = merge_confine_list(team, own, |table| &table.unhide);
    let grants = merge_confine_list(team, own, |table| &table.grants);
    let keep_env = deduplicated_values(&[], own.map_or(&[][..], |table| &table.keep_env));
    validate_confine_list(session_name, "write", &write)?;
    validate_confine_list(session_name, "hide", &hide)?;
    validate_confine_list(session_name, "unhide", &unhide)?;
    validate_confine_list(session_name, "grants", &grants)?;
    validate_confine_list(session_name, "keep_env", &keep_env)?;
    crate::grant::validate(&grants)?;
    let default_hides = own
        .and_then(|table| table.default_hides)
        .or_else(|| team.and_then(|table| table.default_hides))
        .unwrap_or(true);
    Ok(Some(crate::confine::ConfineRequest {
        write,
        hide,
        unhide,
        no_default_hides: !default_hides,
        grants,
        keep_env,
        auto: false,
        reasons: Vec::new(),
        team_file: None,
    }))
}
