//! Pure team configuration and session planning.

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::{Context, bail};
use serde::Deserialize;

use crate::grant::{self, Grant};
use crate::messaging::{RemoteMode, TeamScope};
use crate::wire::SessionSummary;

mod confine_table;
mod directory;
mod file;
mod resolve;
mod validate;

pub use directory::{check_global_allowed, team_name_for};
pub use file::parse;
pub use validate::validate_session_confine;
use validate::validate_sessions;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamActivity {
    #[serde(default)]
    pub working_after: Option<String>,
    #[serde(default)]
    pub idle_after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamSession {
    pub name: String,
    pub command: Vec<String>,
    /// Relative paths are resolved by the caller against the team file's directory.
    pub cwd: Option<String>,
    #[serde(default)]
    pub attach: bool,
    #[serde(default)]
    pub reset: Option<Vec<String>>,
    #[serde(default)]
    pub control_from: Vec<String>,
    #[serde(default)]
    pub watch: Vec<String>,
    #[serde(default)]
    pub activity: Option<TeamActivity>,
    #[serde(default)]
    pub heartbeat: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub remote: Option<RemoteMode>,
    #[serde(default)]
    pub allow_agents: Vec<String>,
    #[serde(skip)]
    pub confine: Option<crate::confine::ConfineRequest>,
    #[serde(skip)]
    pub auto: bool,
    #[serde(skip)]
    pub team: Option<TeamScope>,
}

impl TeamSession {
    pub fn auto_confine(&self) -> Option<&crate::confine::ConfineRequest> {
        self.auto.then_some(self.confine.as_ref()).flatten()
    }

    pub fn auto_confine_mut(&mut self) -> Option<&mut crate::confine::ConfineRequest> {
        self.auto.then_some(self.confine.as_mut()).flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfineTable {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    write: Vec<String>,
    #[serde(default)]
    hide: Vec<String>,
    #[serde(default)]
    unhide: Vec<String>,
    #[serde(default)]
    auto: Option<bool>,
    #[serde(default)]
    grants: Vec<String>,
    #[serde(default)]
    keep_env: Vec<String>,
    #[serde(default)]
    default_hides: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Start(Box<TeamSession>),
    AlreadyRunning { name: String, id: String },
}

/// Collect newly detected auto grants in action order, keeping their first reason.
pub fn new_auto_grants(actions: &[Action], accepted: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut new_grants = Vec::new();
    let mut seen = BTreeSet::new();
    for action in actions {
        let Action::Start(session) = action else {
            continue;
        };
        let Some(confine) = session.auto_confine() else {
            continue;
        };
        for reason in &confine.reasons {
            if !accepted.contains(&reason.grant) && seen.insert(reason.grant.clone()) {
                new_grants.push((reason.grant.clone(), reason.reason.clone()));
            }
        }
    }
    new_grants
}

/// Render one newline-terminated escape-notice entry for each started session.
/// One block per session is intentional to keep one stderr write per session (same bytes as before).
pub fn escape_notices(actions: &[Action], rows: &[Grant]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|action| {
            let Action::Start(session) = action else {
                return None;
            };
            let confine = session.confine.as_ref()?;
            let notices = grant::escape_notice(&session.name, &confine.explicit_grants(), rows);
            (!notices.is_empty()).then(|| {
                notices
                    .into_iter()
                    .map(|notice| format!("{notice}\n"))
                    .collect::<String>()
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictReason {
    Exited,
    TeamMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub name: String,
    pub id: String,
    pub reason: ConflictReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub state: EntryState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryState {
    Missing,
    Running { id: String },
    Conflict { id: String, reason: ConflictReason },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetTarget {
    pub name: String,
    pub state: ResetState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResetState {
    Reset { id: String },
    Missing,
    Exited { id: String },
    SkippedAttached { id: String },
}

#[derive(Debug, Clone, Copy)]
pub struct ResetOptions<'a> {
    pub explicit: bool,
    pub except: &'a [String],
    pub include_attached: bool,
}

impl ResetOptions<'_> {
    fn protects_attached(self) -> bool {
        !self.explicit && !self.include_attached
    }
}

/// Classify selected session names for an ordered team reset.
pub fn reset_targets(
    names: &[String],
    options: ResetOptions<'_>,
    existing: &[SessionSummary],
) -> Vec<ResetTarget> {
    let except: HashSet<_> = options.except.iter().map(String::as_str).collect();
    names
        .iter()
        .filter(|name| !except.contains(name.as_str()))
        .map(|name| {
            let state = match existing
                .iter()
                .find(|session| session.name.as_deref() == Some(name.as_str()))
            {
                None => ResetState::Missing,
                Some(session) if session.exit_code.is_some() => ResetState::Exited {
                    id: session.id.clone(),
                },
                Some(session) if session.attached && options.protects_attached() => {
                    ResetState::SkippedAttached {
                        id: session.id.clone(),
                    }
                }
                Some(session) => ResetState::Reset {
                    id: session.id.clone(),
                },
            };
            ResetTarget {
                name: name.clone(),
                state,
            }
        })
        .collect()
}

/// Inspect wanted sessions in file order; this is the single place where
/// exited-session and team-scope conflicts are classified.
pub fn inspect(wanted: &[TeamSession], existing: &[SessionSummary]) -> Vec<Entry> {
    let by_name: HashMap<_, _> = existing
        .iter()
        .filter_map(|session| session.name.as_deref().map(|name| (name, session)))
        .collect();
    wanted
        .iter()
        .map(|session| {
            let Some(existing) = by_name.get(session.name.as_str()) else {
                return Entry {
                    name: session.name.clone(),
                    state: EntryState::Missing,
                };
            };
            let state = if existing.exit_code.is_some() {
                EntryState::Conflict {
                    id: existing.id.clone(),
                    reason: ConflictReason::Exited,
                }
            } else if existing.team.as_ref() != session.team.as_ref() {
                EntryState::Conflict {
                    id: existing.id.clone(),
                    reason: ConflictReason::TeamMismatch,
                }
            } else {
                EntryState::Running {
                    id: existing.id.clone(),
                }
            };
            Entry {
                name: session.name.clone(),
                state,
            }
        })
        .collect()
}

pub(crate) fn deduplicated_values(team: &[String], own: &[String]) -> Vec<String> {
    let mut values = Vec::with_capacity(team.len() + own.len());
    for value in team.iter().chain(own) {
        if !values.contains(value) {
            values.push(value.clone());
        }
    }
    values
}

pub fn flag_sessions(specs: &[String]) -> anyhow::Result<Vec<TeamSession>> {
    let mut sessions = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let (name, executable) = spec
            .split_once('=')
            .with_context(|| format!("session {}: expected NAME=EXECUTABLE", index + 1))?;
        if executable.is_empty() || executable.chars().any(char::is_whitespace) {
            bail!(
                "session {name}: use a bare executable; a command with arguments needs a team file"
            );
        }
        sessions.push(TeamSession {
            name: name.to_owned(),
            command: vec![executable.to_owned()],
            cwd: None,
            attach: index == 0,
            reset: None,
            control_from: Vec::new(),
            watch: Vec::new(),
            activity: None,
            heartbeat: None,
            role: None,
            remote: None,
            allow_agents: Vec::new(),
            confine: None,
            auto: false,
            team: None,
        });
    }
    validate_sessions(&sessions)?;
    Ok(sessions)
}

pub fn plan(
    wanted: &[TeamSession],
    existing: &[SessionSummary],
) -> Result<Vec<Action>, Vec<Conflict>> {
    let entries = inspect(wanted, existing);
    let conflicts: Vec<_> = entries
        .iter()
        .filter_map(|entry| match &entry.state {
            EntryState::Conflict { id, reason } => Some(Conflict {
                name: entry.name.clone(),
                id: id.clone(),
                reason: reason.clone(),
            }),
            EntryState::Missing | EntryState::Running { .. } => None,
        })
        .collect();
    if !conflicts.is_empty() {
        return Err(conflicts);
    }
    Ok(wanted
        .iter()
        .zip(entries)
        .map(|(session, entry)| match entry.state {
            EntryState::Missing => Action::Start(Box::new(session.clone())),
            EntryState::Running { id } => Action::AlreadyRunning {
                name: session.name.clone(),
                id,
            },
            EntryState::Conflict { .. } => unreachable!("conflicts returned above"),
        })
        .collect())
}

#[cfg(test)]
mod tests;
