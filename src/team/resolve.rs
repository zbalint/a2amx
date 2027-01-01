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
        let names = SessionNames {
            base_names: &base_names,
            team: scope,
            session: &session.name,
        };
        let mut session_scope = scope.clone();
        session_scope.agents = names.allow_agents(&session.allow_agents)?;
        session.team = Some(session_scope);
        names.resolve_all(ReferenceKind::Watch, &mut session.watch)?;
        names.resolve_all(ReferenceKind::ControlFrom, &mut session.control_from)?;
    }
    Ok(())
}

/// The names one team session may refer to.
struct SessionNames<'a> {
    base_names: &'a HashSet<String>,
    team: &'a TeamScope,
    session: &'a str,
}

impl SessionNames<'_> {
    fn allow_agents(&self, entries: &[String]) -> anyhow::Result<Vec<String>> {
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        if !self.team.private {
            bail!(
                "session {}: allow_agents needs a private team",
                self.session
            );
        }
        if entries.len() > 16 {
            bail!(
                "session {}: allow_agents has at most 16 entries",
                self.session
            );
        }
        let mut seen = HashSet::with_capacity(entries.len());
        let mut agents = Vec::with_capacity(entries.len());
        for entry in entries {
            let resolved = self.allow_agent(entry)?;
            if !seen.insert(resolved.clone()) {
                bail!(
                    "session {}: allow_agents entry {entry:?} is repeated",
                    self.session
                );
            }
            agents.push(resolved);
        }
        Ok(agents)
    }

    fn allow_agent(&self, entry: &str) -> anyhow::Result<String> {
        let validate_part = |value: &str| {
            validate_name(value).map_err(|error| {
                anyhow::anyhow!(
                    "session {}: allow_agents entry {entry:?}: {error}",
                    self.session
                )
            })
        };
        let Some((team, agent)) = entry
            .split_once('/')
            .filter(|(team, agent)| is_single_segment(team) && is_single_segment(agent))
        else {
            bail!(
                "session {}: allow_agents entry {entry:?} must be TEAM/AGENT",
                self.session
            );
        };
        validate_part(team)?;
        validate_part(agent)?;
        if team == self.team.name {
            bail!(
                "session {}: allow_agents entry {entry:?} must name another team",
                self.session
            );
        }
        let resolved = format!("{team}-{agent}");
        validate_part(&resolved)?;
        Ok(resolved)
    }

    fn resolve_all(&self, kind: ReferenceKind, references: &mut [String]) -> anyhow::Result<()> {
        for reference in references {
            *reference = self.resolve(kind, reference)?;
        }
        Ok(())
    }

    fn resolve(&self, kind: ReferenceKind, reference: &str) -> anyhow::Result<String> {
        let resolved = if let Some(explicit) = self.resolve_explicit(kind, reference) {
            explicit?
        } else {
            if !self.base_names.contains(reference) {
                bail!("unknown session {reference} in {kind} of {}", self.session);
            }
            format!("{}-{reference}", self.team.name)
        };
        if reference.contains('/') {
            validate_name(&resolved).map_err(|error| {
                anyhow::anyhow!(
                    "session {} {kind} entry {reference:?}: {error}",
                    self.session
                )
            })?;
        }
        Ok(resolved)
    }

    /// `/name` and `team/name` name a session outright; `None` means a teammate.
    fn resolve_explicit(
        &self,
        kind: ReferenceKind,
        reference: &str,
    ) -> Option<anyhow::Result<String>> {
        if let Some(name) = reference.strip_prefix('/') {
            if !is_single_segment(name) {
                return Some(Err(anyhow::anyhow!(
                    "invalid {kind} reference {reference:?} in {}",
                    self.session
                )));
            }
            return Some(validate_name(name).map(|()| name.to_owned()));
        }
        let (team, name) = reference.split_once('/')?;
        if !is_single_segment(team) || !is_single_segment(name) {
            return Some(Err(anyhow::anyhow!(
                "invalid {kind} reference {reference:?} in {}",
                self.session
            )));
        }
        if let Err(err) = validate_name(team).and_then(|()| validate_name(name)) {
            return Some(Err(err));
        }
        Some(Ok(format!("{team}-{name}")))
    }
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
