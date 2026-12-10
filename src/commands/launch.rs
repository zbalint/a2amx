//! Session launch request construction and session creation.

use crate::attach::{self, AttachOptions, AttachRequest};
use crate::cli::{Command, ConfineFlags};
use crate::client::Client;
use crate::confine::ConfineRequest;
use crate::daemon::{self};
use crate::harness::{Deliver, Harness};
use crate::messaging::{self, TeamScope};
use crate::names;
use crate::terminal::{stdin_is_terminal, terminal_size_with_default, write_stderr, write_stdout};
use crate::wire::NewSession;
use anyhow::anyhow;
use std::path::{Path, PathBuf};

pub(super) fn parse_activity_watch(
    working_after: Option<&str>,
    idle_after: Option<&str>,
) -> anyhow::Result<Option<crate::wire::ActivityWatch>> {
    let working_after = working_after
        .map(|value| crate::messaging::parse_interval(value, "activity working_after"))
        .transpose()?
        .map(|duration| duration.as_secs());
    let idle_after = idle_after
        .map(|value| crate::messaging::parse_interval(value, "activity idle_after"))
        .transpose()?
        .map(|duration| duration.as_secs());
    Ok(match (working_after, idle_after) {
        (None, None) => None,
        (working_after, idle_after) => Some(crate::wire::ActivityWatch {
            working_after,
            idle_after,
        }),
    })
}

/// A heartbeat or an activity watch needs a non-empty watch, and the heartbeat must be 1s to 24h.
pub(super) fn validate_watch_options(
    watch: &[String],
    activity: Option<&crate::wire::ActivityWatch>,
    heartbeat: Option<u64>,
) -> anyhow::Result<()> {
    if let Some(seconds) = heartbeat {
        if watch.is_empty() {
            return Err(anyhow!("heartbeat needs a non-empty watch"));
        }
        crate::messaging::interval_from_seconds(seconds, "heartbeat")?;
    }
    if let Some(activity) = activity {
        activity.validate(!watch.is_empty())?;
    }
    Ok(())
}

/// What `a2amx new` decided from its flags before it touches the daemon.
struct NewPlan {
    detach: bool,
    name: Option<String>,
    harness: Option<Harness>,
    deliver: Option<Deliver>,
    no_authorize_peers: bool,
    no_channel: bool,
    remote: Option<messaging::RemoteMode>,
    confine: Option<ConfineRequest>, // flags only; relative paths are resolved against the cwd in `run_new`
    reset: Vec<String>,
    control_from: Vec<String>,
    watch: Vec<String>,
    activity: Option<crate::wire::ActivityWatch>,
    heartbeat: Option<u64>,
    command: Vec<String>,
}

fn plan_new(command: Command) -> anyhow::Result<NewPlan> {
    let Command::New {
        detach,
        name,
        harness,
        deliver,
        no_authorize_peers,
        no_channel,
        confine,
        remote,
        confine_flags,
        reset,
        control_from,
        watch,
        activity_working_after,
        activity_idle_after,
        heartbeat,
        command,
    } = command
    else {
        return Err(anyhow!("expected new session options"));
    };
    let confine = confine_request(confine, confine_flags)?;

    let remote = remote
        .map(|value| messaging::RemoteMode::parse(&value))
        .transpose()?;
    let activity = parse_activity_watch(
        activity_working_after.as_deref(),
        activity_idle_after.as_deref(),
    )?;
    let heartbeat = heartbeat
        .as_deref()
        .map(|value| crate::messaging::parse_interval(value, "heartbeat"))
        .transpose()?
        .map(|duration| duration.as_secs());
    validate_watch_options(&watch, activity.as_ref(), heartbeat)?;
    Ok(NewPlan {
        detach,
        name,
        harness,
        deliver,
        no_authorize_peers,
        no_channel,
        remote,
        confine,
        reset,
        control_from,
        watch,
        activity,
        heartbeat,
        command,
    })
}

/// The `--confine` request the flags describe; the `--confine-*` flags are an error without `--confine`.
fn confine_request(confine: bool, flags: ConfineFlags) -> anyhow::Result<Option<ConfineRequest>> {
    let grants = crate::team::deduplicated_values(&[], &flags.confine_grant);
    let has_confine_options = [
        !flags.confine_write.is_empty(),
        !flags.confine_hide.is_empty(),
        !flags.confine_unhide.is_empty(),
        flags.confine_default_hides.is_some(),
        !grants.is_empty(),
        !flags.confine_keep_env.is_empty(),
    ]
    .contains(&true);
    if has_confine_options && !confine {
        return Err(anyhow!("--confine-* flags require --confine"));
    }
    if !confine {
        return Ok(None);
    }
    crate::grant::validate(&grants)?;
    Ok(Some(ConfineRequest {
        write: flags.confine_write,
        hide: flags.confine_hide,
        unhide: flags.confine_unhide,
        no_default_hides: flags.confine_default_hides == Some(false),
        grants,
        keep_env: flags.confine_keep_env,
        auto: false,
        reasons: Vec::new(),
        team_file: None,
    }))
}

async fn pick_session_name(
    client: &mut Client,
    name: Option<String>,
) -> anyhow::Result<(String, bool)> {
    match name {
        Some(name) => Ok((name, false)),
        None => {
            let taken = client
                .sessions()
                .await?
                .into_iter()
                .filter_map(|session| session.name)
                .collect::<Vec<_>>();
            let random = tokio::task::spawn_blocking(daemon::random_hex::<8>).await??;
            let seed = u64::from_str_radix(&random, 16)?;
            // shortcut: ceiling is concurrent `new` on one daemon and very churned registry;
            // upgrade trigger is daemon-side generation if either is reported.
            let generated = names::pick(&taken, seed)
                .ok_or_else(|| anyhow!("no free generated session name; pass --name"))?;
            Ok((generated, true))
        }
    }
}

pub(super) async fn run_new(
    home: PathBuf,
    attach_options: AttachOptions,
    options: Command,
) -> anyhow::Result<()> {
    let plan = plan_new(options)?;
    let mut client = Client::connect(&home).await?;
    let (name, generated) = pick_session_name(&mut client, plan.name).await?;
    let (cols, rows) = terminal_size_with_default()?;
    let cwd = std::env::current_dir()?;
    let confine = plan
        .confine
        .as_ref()
        .map(|request| resolved_confine_request(request, &cwd, None))
        .transpose()?;
    let session = create_session(
        &home,
        &mut client,
        NewOptions {
            name: Some(name.clone()),
            harness: plan.harness,
            role: None,
            remote: plan.remote,
            team: None,
            deliver: plan.deliver,
            no_authorize_peers: plan.no_authorize_peers,
            no_channel: plan.no_channel,
            confine,
            reset: plan.reset,
            control_from: plan.control_from,
            watch: plan.watch,
            activity: plan.activity,
            heartbeat: plan.heartbeat,
            command: plan.command,
            cwd,
            cols,
            rows,
        },
    )
    .await?;
    if generated {
        write_stderr(format!("name: {name}\n").into_bytes()).await?;
    }
    if plan.detach {
        write_stdout(format!("{session}\n").into_bytes()).await?;
        return Ok(());
    }
    if !stdin_is_terminal() {
        return Err(anyhow!("attach needs a terminal on stdin"));
    }
    attach::run(
        client,
        &home,
        attach_options,
        AttachRequest::new(session, false, cols, rows),
    )
    .await
}

pub(super) struct NewOptions {
    pub(super) name: Option<String>,
    pub(super) role: Option<String>,
    pub(super) remote: Option<messaging::RemoteMode>,
    pub(super) team: Option<TeamScope>,
    pub(super) harness: Option<Harness>,
    pub(super) deliver: Option<Deliver>,
    pub(super) no_authorize_peers: bool,
    pub(super) no_channel: bool,
    pub(super) confine: Option<ConfineRequest>,
    pub(super) reset: Vec<String>,
    pub(super) control_from: Vec<String>,
    pub(super) watch: Vec<String>,
    pub(super) activity: Option<crate::wire::ActivityWatch>,
    pub(super) heartbeat: Option<u64>,
    pub(super) command: Vec<String>,
    pub(super) cwd: PathBuf,
    pub(super) cols: u16,
    pub(super) rows: u16,
}

/// What a session's harness command is wired with.
pub(super) struct Wiring<'a> {
    pub(super) harness: Harness,
    pub(super) cwd: &'a Path,
    pub(super) role: Option<&'a str>,
    pub(super) authorize_peers: bool,
    pub(super) channel: bool,
    pub(super) install_extension: bool,
}

pub(super) async fn wired_command(
    home: &Path,
    command: Vec<String>,
    wiring: &Wiring<'_>,
) -> anyhow::Result<Vec<String>> {
    match wiring.harness {
        Harness::Claude => wire_claude(command, wiring).await,
        Harness::Agy => wire_agy(home, command, wiring).await,
        Harness::Omp if !wiring.install_extension => Ok(command),
        Harness::Omp => wire_omp(home, command, wiring).await,
        Harness::Generic | Harness::Codex => Ok(command),
    }
}

async fn wire_claude(command: Vec<String>, wiring: &Wiring<'_>) -> anyhow::Result<Vec<String>> {
    let exe = std::env::current_exe()?;
    let wire_cwd = wiring.cwd.to_owned();
    let wire_config_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))
        .unwrap_or_default();
    let wire_role = wiring.role.map(str::to_owned);
    let authorize_peers = wiring.authorize_peers;
    let wire = if wiring.channel {
        crate::harness::wire_claude_channel_argv
    } else {
        crate::harness::wire_claude_argv
    };
    tokio::task::spawn_blocking(move || {
        wire(
            command,
            &exe,
            &wire_cwd,
            &wire_config_dir,
            authorize_peers,
            wire_role.as_deref(),
        )
    })
    .await?
}

async fn wire_agy(
    home: &Path,
    command: Vec<String>,
    wiring: &Wiring<'_>,
) -> anyhow::Result<Vec<String>> {
    let exe = std::env::current_exe()?;
    let wire_cwd = wiring.cwd.to_owned();
    let gemini_dir = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".gemini"))
        .unwrap_or_default();
    if wiring.install_extension {
        let layout = crate::layout::Layout::new(home.to_owned());
        // shortcut: relative command[0] resolves from the launcher's directory; canonicalizing against cwd would change the install API.
        let agy_program = std::ffi::OsString::from(
            command
                .first()
                .cloned()
                .ok_or_else(|| anyhow!("empty command"))?,
        );
        tokio::task::spawn_blocking(move || crate::agy::install(&layout, &agy_program)).await??;
    }
    tokio::task::spawn_blocking(move || {
        crate::harness::wire_agy_argv(command, &exe, &wire_cwd, &gemini_dir)
    })
    .await?
}

async fn wire_omp(
    home: &Path,
    command: Vec<String>,
    wiring: &Wiring<'_>,
) -> anyhow::Result<Vec<String>> {
    let install_layout = crate::layout::Layout::new(home.to_owned());
    let installed =
        tokio::task::spawn_blocking(move || crate::omp::install(&install_layout)).await??;
    Ok(crate::harness::wire_omp_argv(
        command,
        &installed.extension,
        &installed.overlay,
        wiring.authorize_peers,
        wiring.role,
    ))
}

/// Build the session environment from the process environment and wiring.
///
/// Drops any inherited `A2AMX_ROLE`: the daemon takes the last one in the
/// environment, so a session launched from inside a role-labelled session
/// would otherwise inherit the launcher's role. Adds the client half of the
/// three daemon carriers (`A2AMX_NO_AUTHORIZE_PEERS` read by `prepare_codex`,
/// `A2AMX_ROLE` read by `apply_session_identity_env`, and
/// `A2AMX_CLAUDE_CHANNEL` read by `prepare_session_identity`). `A2AMX_BIN` is
/// a child variable passed through to the OMP child for its extension, not a
/// daemon carrier.
fn session_env(wiring: &Wiring<'_>) -> anyhow::Result<Vec<(String, String)>> {
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    env.retain(|(key, _)| key != crate::codex::ROLE_ENV);
    if wiring.harness == Harness::Omp {
        env.push((
            "A2AMX_BIN".to_owned(),
            std::env::current_exe()?.to_string_lossy().into_owned(),
        ));
    }
    if wiring.harness == Harness::Codex && !wiring.authorize_peers {
        env.push((crate::codex::NO_AUTHORIZE_ENV.to_owned(), "1".to_owned()));
    }
    if wiring.harness == Harness::Codex
        && let Some(role) = wiring.role
    {
        env.push((crate::codex::ROLE_ENV.to_owned(), role.to_owned()));
    }
    if wiring.harness == Harness::Claude && wiring.channel {
        env.push((crate::harness::CHANNEL_ENV.to_owned(), "1".to_owned()));
    }
    Ok(env)
}

fn resolve_confine_paths(
    base: &Path,
    option: &str,
    paths: &[String],
) -> anyhow::Result<Vec<String>> {
    paths
        .iter()
        .map(|entry| {
            crate::confine::check_entry_syntax(option, entry)?;
            let path = if entry == "~" || entry.starts_with("~/") {
                PathBuf::from(entry)
            } else {
                let path = Path::new(entry);
                if path.is_absolute() {
                    path.to_owned()
                } else {
                    base.join(path)
                }
            };
            Ok(path.to_string_lossy().into_owned())
        })
        .collect()
}

/// Resolve a confinement request's relative paths and attach its team file.
pub(super) fn resolved_confine_request(
    request: &ConfineRequest,
    cwd: &Path,
    team_file: Option<&Path>,
) -> anyhow::Result<ConfineRequest> {
    Ok(ConfineRequest {
        write: resolve_confine_paths(cwd, "write", &request.write)?,
        hide: resolve_confine_paths(cwd, "hide", &request.hide)?,
        unhide: resolve_confine_paths(cwd, "unhide", &request.unhide)?,
        no_default_hides: request.no_default_hides,
        grants: request.grants.clone(),
        auto: request.auto,
        reasons: request.reasons.clone(),
        keep_env: request.keep_env.clone(),
        team_file: team_file
            .map(|path| path.to_string_lossy().into_owned())
            .or_else(|| request.team_file.clone()),
    })
}

pub(super) async fn create_session(
    home: &Path,
    client: &mut Client,
    options: NewOptions,
) -> anyhow::Result<String> {
    let NewOptions {
        name,
        harness,
        deliver,
        role,
        remote,
        team,
        no_authorize_peers,
        no_channel,
        confine,
        reset,
        control_from,
        watch,
        activity,
        heartbeat,
        command,
        cwd,
        cols,
        rows,
    } = options;
    crate::messaging::validate_reset_steps(&reset)?;
    for controller in &control_from {
        crate::messaging::validate_name(controller)?;
    }
    for name in &watch {
        crate::messaging::validate_name(name)?;
    }
    validate_watch_options(&watch, activity.as_ref(), heartbeat)?;
    let harness = harness.unwrap_or_else(|| Harness::infer(&command));
    let wiring = Wiring {
        harness,
        cwd: &cwd,
        role: role.as_deref(),
        authorize_peers: !no_authorize_peers,
        channel: !no_channel,
        install_extension: true,
    };
    let command = wired_command(home, command, &wiring).await?;
    let cwd = cwd.to_string_lossy().into_owned();
    let env = session_env(&wiring)?;
    let session = NewSession {
        argv: command,
        cols,
        rows,
        cwd: Some(cwd),
        env,
        reset,
        control_from,
        watch,
        activity,
        heartbeat,
        name,
        harness,
        deliver,
        team,
        role,
        remote,
    };
    client.create_session(session, confine).await
}
