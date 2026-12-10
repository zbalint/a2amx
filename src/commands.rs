//! Command dispatch over the CLI.

mod config;
mod daemon;
mod gateway;
mod grants;
mod home;
mod launch;
mod sessions;
mod team;

use self::{
    daemon::{run_daemon, run_daemon_background, run_daemon_status, run_stop},
    gateway::{
        run_gateway, run_gateway_status, run_gateway_stop, run_gateway_token, run_gateway_up,
    },
    grants::run_confine_suggest,
    home::resolve_home,
    launch::run_new,
    sessions::{
        KillOptions, run_attach_command, run_cancel, run_confine_show, run_explain, run_kill,
        run_list, run_messages, run_reset, run_screen,
    },
    team::{ResetArgs, UpOptions, run_team_down, run_team_reset, run_team_status, run_team_up},
};
use crate::attach::AttachOptions;
use crate::bridge;
use crate::cli::{
    Cli, Command, ConfigAction, ConfineAction, DaemonAction, GatewayAction, TeamAction,
};
use crate::hook;
use crate::mcp;
use crate::statusline;
use crate::terminal::write_stdout;
use anyhow::Result;
use std::path::PathBuf;
use std::process::ExitCode;

fn succeeded(result: Result<()>) -> Result<ExitCode> {
    result.map(|()| ExitCode::SUCCESS)
}

pub async fn run(cli: Cli) -> Result<ExitCode> {
    if let Some(outcome) = run_without_home(&cli.command).await {
        return outcome;
    }

    let home = resolve_home(cli.home)?;
    let client_overrides = crate::config::ClientOverrides {
        prefix: cli.prefix,
        viewer_after_secs: cli.viewer_after,
    };
    let show_client_overrides = client_overrides.clone();
    let client_layout = crate::layout::Layout::new(home.clone());
    let loaded_client = tokio::task::spawn_blocking(move || {
        crate::config::load_client(&client_layout, &client_overrides)
    })
    .await??;
    let attach_options = AttachOptions {
        prefix: loaded_client.settings.prefix,
        viewer_after: loaded_client.settings.viewer_after,
    };

    match cli.command {
        Command::Gateway { action } => run_gateway_action(home, action).await,
        Command::Config {
            action: ConfigAction::Show,
        } => succeeded(config::run_config_show(home, show_client_overrides).await),
        Command::Daemon { action } => run_daemon_action(home, action).await,
        options @ Command::New { .. } => succeeded(run_new(home, attach_options, options).await),
        Command::List {
            details,
            team,
            viewer,
        } => succeeded(run_list(home, details, team, viewer).await),
        Command::Team { action } => run_team_action(home, attach_options, action).await,
        Command::Attach { session, force } => {
            succeeded(run_attach_command(home, attach_options, session, force).await)
        }
        Command::Kill {
            session,
            exited,
            yes,
            now,
        } => succeeded(run_kill(home, session, exited, KillOptions { yes, now }).await),
        Command::Reset { session } => succeeded(run_reset(home, session).await),
        Command::Explain { session } => succeeded(run_explain(home, session).await),
        Command::Screen { session, rows } => succeeded(run_screen(home, session, rows).await),
        Command::Messages { session, state } => succeeded(run_messages(home, session, state).await),
        Command::Cancel { message } => succeeded(run_cancel(home, message).await),
        Command::Confine {
            action: ConfineAction::Show { session },
        } => succeeded(run_confine_show(home, session).await),
        Command::Confine { .. }
        | Command::Mcp { .. }
        | Command::Hook
        | Command::Statusline { .. }
        | Command::OmpBridge => {
            unreachable!("run_without_home returned before resolving home")
        }
    }
}

/// The commands that need no a2amx home: `None` means the command needs one.
async fn run_without_home(command: &Command) -> Option<Result<ExitCode>> {
    let result = match command {
        Command::Mcp { channel, optional } => mcp::run(*channel, *optional).await,
        Command::Hook => hook::run().await,
        Command::Statusline { report, harness } => statusline::run(*report, *harness).await,
        Command::OmpBridge => bridge::run().await,
        Command::Confine {
            action: ConfineAction::List,
        } => write_stdout(crate::grant::render_list().into_bytes()).await,
        Command::Confine {
            action: ConfineAction::Suggest { dir },
        } => run_confine_suggest(dir.clone()).await,
        _ => return None,
    };
    Some(succeeded(result))
}

async fn run_gateway_action(home: PathBuf, action: GatewayAction) -> Result<ExitCode> {
    match action {
        GatewayAction::Token { app } => succeeded(run_gateway_token(&home, app).await),
        GatewayAction::Up { pair, foreground } => {
            succeeded(run_gateway_up(home, pair, foreground).await)
        }
        GatewayAction::Stop => run_gateway_stop(&home).await,
        GatewayAction::Status => run_gateway_status(&home).await,
        GatewayAction::Run { pair, pair_only } => {
            succeeded(run_gateway(home, pair, pair_only).await)
        }
    }
}

async fn run_daemon_action(home: PathBuf, action: DaemonAction) -> Result<ExitCode> {
    match action {
        DaemonAction::Start {
            listen,
            host_name,
            foreground,
            owner_away_secs,
        } => {
            if foreground {
                succeeded(run_daemon(home, listen, host_name, owner_away_secs).await)
            } else {
                succeeded(run_daemon_background(home, listen, host_name, owner_away_secs).await)
            }
        }
        DaemonAction::Status => run_daemon_status(home).await,
        DaemonAction::Stop { yes, now } => succeeded(run_stop(home, yes, now).await),
    }
}

async fn run_team_action(
    home: PathBuf,
    attach_options: AttachOptions,
    action: TeamAction,
) -> Result<ExitCode> {
    match action {
        TeamAction::Status { file } => run_team_status(home, file).await,
        TeamAction::Up {
            file,
            detach,
            dry_run,
            yes,
            items,
        } => succeeded(
            run_team_up(
                home,
                UpOptions {
                    attach_options,
                    file,
                    detach,
                    dry_run,
                    yes,
                    items,
                },
            )
            .await,
        ),
        TeamAction::Down { file, names, now } => {
            succeeded(run_team_down(home, file, names, now).await)
        }
        TeamAction::Reset {
            file,
            names,
            except,
            include_attached,
            yes,
        } => succeeded(
            run_team_reset(
                home,
                ResetArgs {
                    file,
                    names,
                    except,
                    include_attached,
                    yes,
                },
            )
            .await,
        ),
    }
}
