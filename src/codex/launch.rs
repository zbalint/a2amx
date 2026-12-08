//! Starting, wiring and confining the private app-server.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use serde_json::json;
use tokio::process::{Child, Command};

use crate::harness::system_prompt;

use super::{Endpoint, Link, Rpc, session_dir, socket_dir};

fn guest_socket() -> String {
    format!(
        "/tmp/codex-daemon-{}/app.sock",
        rustix::process::geteuid().as_raw()
    )
}

pub fn executable_error(exe: &Path) -> Option<String> {
    (!exe.is_file()).then(|| {
        format!(
            "the daemon's executable is gone ({}); restart the daemon from the installed binary",
            exe.to_string_lossy()
        )
    })
}

/// Config the app-server needs so its threads can message peers. The token reaches the
/// MCP server through the inherited environment, never argv.
pub(crate) fn server_config(
    exe: &Path,
    authorize_peers: bool,
    role: Option<&str>,
    notice: Option<&str>,
) -> Vec<String> {
    let mut config = vec![
        format!("mcp_servers.a2amx.command={}", json!(exe.to_string_lossy())),
        "mcp_servers.a2amx.args=[\"mcp\"]".to_owned(),
        "mcp_servers.a2amx.env_vars=[\"A2AMX_TOKEN\",\"A2AMX_ADDR\"]".to_owned(),
    ];
    for tool in [
        "list_agents",
        "send_message",
        "message_status",
        "reset_session",
    ] {
        config.push(format!(
            "mcp_servers.a2amx.tools.{tool}.approval_mode=\"approve\""
        ));
    }
    let prompt = system_prompt(authorize_peers, role).map(|prompt| match notice {
        Some(notice) => format!("{prompt}\n\n{notice}"),
        None => prompt,
    });
    if let Some(prompt) = prompt {
        config.push(format!("developer_instructions={}", json!(prompt)));
    } else if let Some(notice) = notice {
        config.push(format!("developer_instructions={}", json!(notice)));
    }
    config
        .into_iter()
        .flat_map(|value| ["-c".to_owned(), value])
        .collect()
}

/// Points the TUI at the session's app-server.
pub(crate) fn wire_argv(argv: Vec<String>, endpoint: &Endpoint) -> Vec<String> {
    let extras = vec!["--remote".to_owned(), endpoint.guest_url()];
    crate::harness::insert_extras(argv, extras)
}

/// What both kinds of app-server start share.
pub(crate) struct AppServerLaunch<'a> {
    pub(crate) program: &'a str,
    pub(crate) layout: &'a crate::layout::Layout,
    pub(crate) session_id: &'a str,
    pub(crate) cwd: Option<&'a Path>,
    pub(crate) env: &'a [(String, String)],
    pub(crate) config: Vec<String>,
}

/// Starts the session's app-server and waits until it accepts connections.
pub(crate) async fn start(
    launch: AppServerLaunch<'_>,
    plan: Option<&crate::confine::Plan>,
) -> anyhow::Result<Arc<Link>> {
    let (endpoint, mut child) = match plan {
        Some(plan) => spawn_confined(launch, plan).await?,
        None => spawn_unconfined(launch).await?,
    };
    wait_until_ready(&mut child, &endpoint).await?;
    Ok(Link::started(endpoint, child))
}

async fn spawn_unconfined(launch: AppServerLaunch<'_>) -> anyhow::Result<(Endpoint, Child)> {
    let dir = launch.layout.codex_dir();
    let socket = dir.join(format!("{}.sock", launch.session_id));
    let prepare = {
        let (dir, socket) = (dir.clone(), socket.clone());
        move || -> anyhow::Result<()> {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            match std::fs::remove_file(&socket) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            }
        }
    };
    tokio::task::spawn_blocking(prepare).await??;
    let mut command = Command::new(launch.program);
    command
        .arg("app-server")
        .arg("--listen")
        .arg(format!("unix://{}", socket.to_string_lossy()))
        .args(launch.config)
        .env_clear()
        .envs(launch.env.iter().map(|(key, value)| (key, value)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    // With --remote the TUI's threads start in the app-server's directory, not its own.
    if let Some(cwd) = launch.cwd {
        command.current_dir(cwd);
    }
    let child = command
        .spawn()
        .with_context(|| format!("starting {} app-server", launch.program))?;
    Ok((Endpoint::Path(socket), child))
}

async fn spawn_confined(
    launch: AppServerLaunch<'_>,
    plan: &crate::confine::Plan,
) -> anyhow::Result<(Endpoint, Child)> {
    let host_dir = socket_dir(launch.layout, launch.session_id);
    let guest = guest_socket();
    let endpoint = Endpoint::Confined {
        host_dir,
        guest: format!("unix://{guest}"),
    };
    let prepare_dir = session_dir(launch.layout, launch.session_id);
    tokio::task::spawn_blocking(move || reset_socket_dir(prepare_dir)).await??;
    let mut command_argv = vec![
        launch.program.to_owned(),
        "app-server".to_owned(),
        "--listen".to_owned(),
        format!("unix://{guest}"),
    ];
    command_argv.extend(launch.config);
    let command_argv = plan.wrap_app_server(command_argv)?;
    let command_env = launch.env.to_vec();
    let command_cwd = launch.cwd.map(Path::to_path_buf);
    let handle = tokio::runtime::Handle::current();
    let child = crate::session::spawn_on_worker(move || {
        let _guard = handle.enter();
        let Some(program) = command_argv.first() else {
            bail!("Codex app-server command is empty");
        };
        let mut command = Command::new(program);
        command
            .args(&command_argv[1..])
            .env_clear()
            .envs(command_env)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(cwd) = command_cwd {
            command.current_dir(cwd);
        }
        command
            .spawn()
            .with_context(|| format!("starting {program} app-server"))
    })
    .await?;
    Ok((endpoint, child))
}

async fn wait_until_ready(child: &mut Child, endpoint: &Endpoint) -> anyhow::Result<()> {
    // The first start after a host reboot is slow (cold caches, Codex's own /tmp state).
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last = anyhow!("not started");
    loop {
        if let Some(status) = child.try_wait()? {
            bail!("the Codex app-server exited at startup ({status}); last error: {last:#}");
        }
        match Rpc::connect_endpoint(endpoint).await {
            Ok(_) => break,
            Err(error) => last = error,
        }
        if Instant::now() >= deadline {
            bail!("the Codex app-server did not become ready: {last:#}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}

fn reset_socket_dir(session_dir: PathBuf) -> anyhow::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::remove_dir_all(&session_dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(error.into());
        }
        _ => {}
    }
    let socket_dir = session_dir.join(crate::confine::CODEX_SOCKET_SUBDIR);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&socket_dir)?;
    std::fs::set_permissions(&session_dir, std::fs::Permissions::from_mode(0o700))?;
    std::fs::set_permissions(&socket_dir, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}
