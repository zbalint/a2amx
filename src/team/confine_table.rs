//! The `[confine]` tables of a team file, their checks, and merging team and session tables.

use anyhow::bail;

use super::{ConfineTable, deduplicated_values};

#[derive(Clone, Copy)]
enum ListField {
    Write,
    Hide,
    Unhide,
    Grants,
    KeepEnv,
}

impl ListField {
    fn label(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Hide => "hide",
            Self::Unhide => "unhide",
            Self::Grants => "grants",
            Self::KeepEnv => "keep_env",
        }
    }

    fn values(self, table: &ConfineTable) -> &[String] {
        match self {
            Self::Write => &table.write,
            Self::Hide => &table.hide,
            Self::Unhide => &table.unhide,
            Self::Grants => &table.grants,
            Self::KeepEnv => &table.keep_env,
        }
    }

    fn merged(
        self,
        session_name: &str,
        team: Option<&ConfineTable>,
        own: Option<&ConfineTable>,
    ) -> anyhow::Result<Vec<String>> {
        let label = self.label();
        let values = deduplicated_values(
            team.map_or(&[][..], |table| self.values(table)),
            own.map_or(&[][..], |table| self.values(table)),
        );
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
        Ok(values)
    }
}

fn validate_confine_syntax(prefix: &str, table: &ConfineTable) -> anyhow::Result<()> {
    for field in [ListField::Write, ListField::Hide, ListField::Unhide] {
        let label = field.label();
        for value in field.values(table) {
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
    let write = ListField::Write.merged(session_name, team, own)?;
    let hide = ListField::Hide.merged(session_name, team, own)?;
    let unhide = ListField::Unhide.merged(session_name, team, own)?;
    let grants = ListField::Grants.merged(session_name, team, own)?;
    let keep_env = ListField::KeepEnv.merged(session_name, team, own)?;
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
