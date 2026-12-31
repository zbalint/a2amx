//! Resolving the names a session refers to.

use std::collections::HashSet;

use anyhow::bail;

use crate::messaging::{TeamScope, validate_name};

use super::TeamSession;

pub(super) fn resolve_team_sessions(
    sessions: &mut [TeamSession],
    scope: &TeamScope,
) -> anyhow::Result<()> {
    let base_names: HashSet<String> = sessions
        .iter()
        .map(|session| session.name.clone())
        .collect();
    for session in sessions {
        let original_name = session.name.clone();
        session.name = format!("{}-{original_name}", scope.name);
        let mut session_scope = scope.clone();
        session_scope.agents = resolve_agent_allow(&session.allow_agents, scope, &session.name)?;
        session.team = Some(session_scope);
        let context = ReferenceContext {
            base_names: &base_names,
            scope: session.team.as_ref(),
            session_name: &session.name,
        };
        resolve_references(&mut session.watch, &context, ReferenceKind::Watch)?;
        resolve_references(
            &mut session.control_from,
            &context,
            ReferenceKind::ControlFrom,
        )?;
    }
    Ok(())
}

fn validate_allow_agent_part(value: &str, session_name: &str, entry: &str) -> anyhow::Result<()> {
    validate_name(value).map_err(|error| {
        anyhow::anyhow!("session {session_name}: allow_agents entry {entry:?}: {error}")
    })
}

fn resolve_agent_allow_entry(
    entry: &str,
    own_team: &str,
    session_name: &str,
) -> anyhow::Result<String> {
    let Some((team, agent)) = entry.split_once('/') else {
        bail!("session {session_name}: allow_agents entry {entry:?} must be TEAM/AGENT");
    };
    if !is_single_segment(team) || !is_single_segment(agent) {
        bail!("session {session_name}: allow_agents entry {entry:?} must be TEAM/AGENT");
    }
    validate_allow_agent_part(team, session_name, entry)?;
    validate_allow_agent_part(agent, session_name, entry)?;
    if team == own_team {
        bail!("session {session_name}: allow_agents entry {entry:?} must name another team");
    }
    let resolved = format!("{team}-{agent}");
    validate_allow_agent_part(&resolved, session_name, entry)?;
    Ok(resolved)
}

fn resolve_agent_allow(
    entries: &[String],
    scope: &TeamScope,
    session_name: &str,
) -> anyhow::Result<Vec<String>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    if !scope.private {
        bail!("session {session_name}: allow_agents needs a private team");
    }
    if entries.len() > 16 {
        bail!("session {session_name}: allow_agents has at most 16 entries");
    }
    let mut seen = HashSet::with_capacity(entries.len());
    let mut agents = Vec::with_capacity(entries.len());
    for entry in entries {
        let resolved = resolve_agent_allow_entry(entry, &scope.name, session_name)?;
        if !seen.insert(resolved.clone()) {
            bail!("session {session_name}: allow_agents entry {entry:?} is repeated");
        }
        agents.push(resolved);
    }
    Ok(agents)
}

struct ReferenceContext<'a> {
    base_names: &'a HashSet<String>,
    scope: Option<&'a TeamScope>,
    session_name: &'a str,
}

#[derive(Clone, Copy)]
enum ReferenceKind {
    Watch,
    ControlFrom,
}

impl std::fmt::Display for ReferenceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Watch => "watch",
            Self::ControlFrom => "control_from",
        };
        f.write_str(name)
    }
}

fn is_single_segment(segment: &str) -> bool {
    !segment.is_empty() && !segment.contains('/')
}

fn resolve_explicit_reference(
    reference: &str,
    session_name: &str,
    kind: ReferenceKind,
) -> Option<anyhow::Result<String>> {
    if let Some(name) = reference.strip_prefix('/') {
        if !is_single_segment(name) {
            return Some(Err(anyhow::anyhow!(
                "invalid {kind} reference {reference:?} in {session_name}"
            )));
        }
        return Some(validate_name(name).map(|()| name.to_owned()));
    }
    let (team, name) = reference.split_once('/')?;
    if !is_single_segment(team) || !is_single_segment(name) {
        return Some(Err(anyhow::anyhow!(
            "invalid {kind} reference {reference:?} in {session_name}"
        )));
    }
    if let Err(err) = validate_name(team).and_then(|()| validate_name(name)) {
        return Some(Err(err));
    }
    Some(Ok(format!("{team}-{name}")))
}

fn resolve_reference(
    reference: &str,
    context: &ReferenceContext<'_>,
    kind: ReferenceKind,
) -> anyhow::Result<String> {
    let session_name = context.session_name;
    let resolved = if let Some(explicit) = resolve_explicit_reference(reference, session_name, kind)
    {
        explicit?
    } else if let Some(scope) = context.scope {
        if !context.base_names.contains(reference) {
            bail!("unknown session {reference} in {kind} of {session_name}");
        }
        format!("{}-{reference}", scope.name)
    } else {
        reference.to_owned()
    };
    if reference.contains('/') {
        validate_name(&resolved).map_err(|error| {
            anyhow::anyhow!("session {session_name} {kind} entry {reference:?}: {error}")
        })?;
    }
    Ok(resolved)
}

fn resolve_references(
    references: &mut [String],
    context: &ReferenceContext<'_>,
    kind: ReferenceKind,
) -> anyhow::Result<()> {
    for reference in references {
        *reference = resolve_reference(reference, context, kind)?;
    }
    Ok(())
}
