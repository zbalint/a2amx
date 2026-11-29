use std::collections::HashSet;
use std::time::Duration;

use crate::confine;
use crate::messaging;
use crate::wire::Request;

pub(super) struct Admitted {
    pub(super) confine: Option<confine::ConfineRequest>,
    pub(super) request: Request,
    pub(super) heartbeat: Option<Duration>,
}

struct NewSessionValidation<'a> {
    argv: &'a [String],
    cols: u16,
    rows: u16,
    cwd: Option<&'a str>,
    reset: &'a [String],
    control_from: &'a [String],
    watch: &'a [String],
    activity: Option<&'a crate::wire::ActivityWatch>,
    heartbeat: Option<u64>,
    name: Option<&'a str>,
    team: Option<&'a messaging::TeamScope>,
    role: Option<&'a str>,
    remote: Option<messaging::RemoteMode>,
    confined: bool,
}

pub(super) fn admit(request: Request) -> Result<Admitted, String> {
    let (confine, request) = split_confine(request)?;
    let heartbeat = validate_new_session_request(&request, confine.is_some())?;
    Ok(Admitted {
        confine,
        request,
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

fn has_valid_geometry(params: &NewSessionValidation<'_>) -> bool {
    !params.argv.is_empty() && params.cols > 0 && params.rows > 0
}

fn validate_session_inputs(params: &NewSessionValidation<'_>) -> Result<Option<Duration>, String> {
    if !has_valid_geometry(params) {
        return Err("command and nonzero dimensions are required".into());
    }
    messaging::validate_reset_steps(params.reset).map_err(|error| error.to_string())?;
    if let Some(message) = validate_watch_lists(params.control_from, params.watch, params.name) {
        return Err(message);
    }
    let heartbeat = params
        .heartbeat
        .map(|seconds| messaging::interval_from_seconds(seconds, "heartbeat"))
        .transpose()
        .map_err(|error| error.to_string())?;
    let unnamed = params.name.unwrap_or("unnamed");
    if heartbeat.is_some() && params.watch.is_empty() {
        return Err(format!(
            "session {unnamed}: heartbeat needs a non-empty watch"
        ));
    }
    if let Some(activity) = params.activity
        && let Err(error) = activity.validate(!params.watch.is_empty())
    {
        return Err(format!("session {unnamed}: {error}"));
    }
    Ok(heartbeat)
}

fn validate_team_and_role(params: &NewSessionValidation<'_>) -> Result<(), String> {
    if let Some(scope) = params.team
        && let Some(message) = validate_team_scope(scope, params.name)
    {
        return Err(message);
    }
    if let Some(role) = params.role
        && let Err(error) = messaging::validate_role(role)
    {
        return Err(error.to_string());
    }
    Ok(())
}

fn validate_confinement_preconditions(params: &NewSessionValidation<'_>) -> Result<(), String> {
    if params.remote.is_some() && !params.confined {
        return Err("remote messaging needs a confined session".into());
    }
    if params.confined && params.cwd.is_none() {
        return Err("confinement requires an explicit cwd".into());
    }
    Ok(())
}

fn validate_new_session_params(
    params: &NewSessionValidation<'_>,
) -> Result<Option<Duration>, String> {
    let heartbeat = validate_session_inputs(params)?;
    validate_team_and_role(params)?;
    validate_confinement_preconditions(params)?;
    Ok(heartbeat)
}

fn validate_new_session_request(
    request: &Request,
    confined: bool,
) -> Result<Option<Duration>, String> {
    let Request::NewSession {
        argv,
        cols,
        rows,
        cwd,
        reset,
        control_from,
        watch,
        activity,
        heartbeat,
        name,
        team,
        role,
        remote,
        ..
    } = request
    else {
        return Err("expected new_session".into());
    };
    validate_new_session_params(&NewSessionValidation {
        argv,
        cols: *cols,
        rows: *rows,
        cwd: cwd.as_deref(),
        reset,
        control_from,
        watch,
        activity: activity.as_ref(),
        heartbeat: *heartbeat,
        name: name.as_deref(),
        team: team.as_ref(),
        role: role.as_deref(),
        remote: *remote,
        confined,
    })
}

fn validate_watch_entries(watch: &[String], name: Option<&str>) -> Option<String> {
    for watcher in watch {
        if let Err(error) = messaging::validate_name(watcher) {
            return Some(format!("watch entry {watcher:?}: {error}"));
        }
        if name == Some(watcher.as_str()) {
            return Some(format!("session {watcher} watches itself"));
        }
    }
    None
}

fn validate_watch_lists(
    control_from: &[String],
    watch: &[String],
    name: Option<&str>,
) -> Option<String> {
    for controller in control_from {
        if let Err(error) = messaging::validate_name(controller) {
            return Some(format!("control_from entry {controller:?}: {error}"));
        }
    }
    validate_watch_entries(watch, name)
}

fn validate_allow_entries(
    entries: &[String],
    prefix: &str,
    self_name: Option<&str>,
    self_message: &str,
) -> Option<String> {
    let mut seen = HashSet::with_capacity(entries.len());
    for entry in entries {
        if let Err(error) = messaging::validate_name(entry) {
            return Some(format!("{prefix} {entry:?}: {error}"));
        }
        if self_name == Some(entry.as_str()) {
            return Some(self_message.to_owned());
        }
        if !seen.insert(entry) {
            return Some(format!("{prefix} {entry:?} is repeated"));
        }
    }
    None
}

fn validate_team_allow_scope(scope: &messaging::TeamScope) -> Option<String> {
    if let Err(error) = messaging::validate_name(&scope.name) {
        return Some(format!("team: {error}"));
    }
    if scope.name.ends_with('-') {
        return Some("team must not end in '-'".into());
    }
    if !scope.private && !scope.allow.is_empty() {
        return Some("allow needs a private team".into());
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
) -> Option<String> {
    if !scope.private && !scope.agents.is_empty() {
        return Some("allow needs a private team".into());
    }
    if scope.agents.len() > 16 {
        return Some("session allow has at most 16 entries".into());
    }
    validate_allow_entries(
        &scope.agents,
        "session allow entry",
        name,
        "session allow entry must not name itself",
    )
}

fn validate_team_scope(scope: &messaging::TeamScope, name: Option<&str>) -> Option<String> {
    if let Some(message) = validate_team_allow_scope(scope) {
        return Some(message);
    }
    validate_session_agent_allow_scope(scope, name)
}
