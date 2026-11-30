use std::collections::HashSet;
use std::time::Duration;

use crate::confine;
use crate::messaging;
use crate::wire::{NewSession, Request};

pub(super) struct Admitted {
    pub(super) confine: Option<confine::ConfineRequest>,
    pub(super) session: NewSession,
    pub(super) heartbeat: Option<Duration>,
}

pub(super) fn admit(request: Request) -> Result<Admitted, String> {
    let (confine, request) = split_confine(request)?;
    let Request::NewSession(session) = request else {
        return Err("expected new_session".into());
    };
    let heartbeat = validate_new_session_request(&session, confine.is_some())?;
    Ok(Admitted {
        confine,
        session,
        heartbeat,
    })
}

fn split_confine(request: Request) -> Result<(Option<confine::ConfineRequest>, Request), String> {
    match request {
        Request::Confine { confine, request } => {
            if matches!(request.as_ref(), Request::Confine { .. }) {
                return Err("nested confinement requests are not allowed".into());
            }
            Ok((Some(confine), *request))
        }
        request => Ok((None, request)),
    }
}

fn validate_session_inputs(session: &NewSession) -> Result<Option<Duration>, String> {
    if session.argv.is_empty() || session.cols == 0 || session.rows == 0 {
        return Err("command and nonzero dimensions are required".into());
    }
    if let Some(name) = session.name.as_deref() {
        messaging::validate_name(name).map_err(|error| error.to_string())?;
    }
    messaging::validate_reset_steps(&session.reset).map_err(|error| error.to_string())?;
    validate_watch_lists(
        &session.control_from,
        &session.watch,
        session.name.as_deref(),
    )?;
    let heartbeat = session
        .heartbeat
        .map(|seconds| messaging::interval_from_seconds(seconds, "heartbeat"))
        .transpose()
        .map_err(|error| error.to_string())?;
    let unnamed = session.name.as_deref().unwrap_or("unnamed");
    if heartbeat.is_some() && session.watch.is_empty() {
        return Err(format!(
            "session {unnamed}: heartbeat needs a non-empty watch"
        ));
    }
    if let Some(activity) = session.activity.as_ref() {
        activity
            .validate(!session.watch.is_empty())
            .map_err(|error| format!("session {unnamed}: {error}"))?;
    }
    Ok(heartbeat)
}

fn validate_team_and_role(session: &NewSession) -> Result<(), String> {
    if let Some(scope) = session.team.as_ref() {
        validate_team_allow_scope(scope)?;
        validate_session_agent_allow_scope(scope, session.name.as_deref())?;
    }
    if let Some(role) = session.role.as_deref() {
        messaging::validate_role(role).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn validate_confinement_preconditions(session: &NewSession, confined: bool) -> Result<(), String> {
    if session.remote.is_some() && !confined {
        return Err("remote messaging needs a confined session".into());
    }
    if confined && session.cwd.is_none() {
        return Err("confinement requires an explicit cwd".into());
    }
    Ok(())
}

fn validate_new_session_request(
    session: &NewSession,
    confined: bool,
) -> Result<Option<Duration>, String> {
    let heartbeat = validate_session_inputs(session)?;
    validate_team_and_role(session)?;
    validate_confinement_preconditions(session, confined)?;
    Ok(heartbeat)
}

fn validate_watch_lists(
    control_from: &[String],
    watch: &[String],
    name: Option<&str>,
) -> Result<(), String> {
    for controller in control_from {
        messaging::validate_name(controller)
            .map_err(|error| format!("control_from entry {controller:?}: {error}"))?;
    }
    for watcher in watch {
        messaging::validate_name(watcher)
            .map_err(|error| format!("watch entry {watcher:?}: {error}"))?;
        if name == Some(watcher.as_str()) {
            return Err(format!("session {watcher} watches itself"));
        }
    }
    Ok(())
}

fn validate_allow_entries(
    entries: &[String],
    prefix: &str,
    self_name: Option<&str>,
    self_message: &str,
) -> Result<(), String> {
    let mut seen = HashSet::with_capacity(entries.len());
    for entry in entries {
        messaging::validate_name(entry).map_err(|error| format!("{prefix} {entry:?}: {error}"))?;
        if self_name == Some(entry.as_str()) {
            return Err(self_message.to_owned());
        }
        if !seen.insert(entry) {
            return Err(format!("{prefix} {entry:?} is repeated"));
        }
    }
    Ok(())
}

fn validate_team_allow_scope(scope: &messaging::TeamScope) -> Result<(), String> {
    messaging::validate_name(&scope.name).map_err(|error| format!("team: {error}"))?;
    if scope.name.ends_with('-') {
        return Err("team must not end in '-'".into());
    }
    if !scope.private && !scope.allow.is_empty() {
        return Err("allow needs a private team".into());
    }
    validate_allow_entries(
        &scope.allow,
        "team allow entry",
        Some(&scope.name),
        "team allow entry must not be the team itself",
    )
}

fn validate_session_agent_allow_scope(
    scope: &messaging::TeamScope,
    name: Option<&str>,
) -> Result<(), String> {
    if !scope.private && !scope.agents.is_empty() {
        // Kept as "allow needs a private team" because it is client-visible and existing tests freeze this text.
        return Err("allow needs a private team".into());
    }
    if scope.agents.len() > 16 {
        return Err("session allow has at most 16 entries".into());
    }
    validate_allow_entries(
        &scope.agents,
        "session allow entry",
        name,
        "session allow entry must not name itself",
    )
}
