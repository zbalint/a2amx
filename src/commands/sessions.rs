//! Commands operating on existing sessions and messages.

use crate::attach::{self, AttachOptions, AttachRequest};
use crate::client::Client;
use crate::lookup::{find, resolve_session};
use crate::messaging;
use crate::table::{
    format_explain, format_messages_table, format_session_table, session_confinement_mode,
};
use crate::terminal::confirm;
use crate::terminal::{stdin_is_terminal, terminal_size_with_default, write_stderr, write_stdout};
use crate::wire::SessionSummary;
use anyhow::{anyhow, bail};
use std::path::{Path, PathBuf};

pub(super) async fn run_list(
    home: PathBuf,
    details: bool,
    team_filter: Option<String>,
    viewer: Option<String>,
) -> anyhow::Result<()> {
    let mut client = Client::connect(&home).await?;
    let mut sessions = client.sessions().await?;
    let viewer_info = viewer.map(|name| {
        let session = find(&sessions, &name).ok_or_else(|| anyhow!("unknown session {name}"))?;
        Ok::<_, anyhow::Error>((
            session.id.clone(),
            session.name.clone(),
            session.team.clone(),
        ))
    });
    let viewer_info = viewer_info.transpose()?;
    sessions.retain(|session| {
        let in_team = team_filter.as_deref().is_none_or(|team| {
            session
                .team
                .as_ref()
                .is_some_and(|scope| scope.name == team)
        });
        let visible_to_viewer =
            viewer_info
                .as_ref()
                .is_none_or(|(viewer_id, viewer_name, viewer_scope)| {
                    session.id == *viewer_id
                        || messaging::visible(
                            messaging::Party {
                                name: viewer_name.as_deref(),
                                team: viewer_scope.as_ref(),
                            },
                            messaging::Party {
                                name: session.name.as_deref(),
                                team: session.team.as_ref(),
                            },
                        )
                });
        in_team && visible_to_viewer
    });
    write_stdout(format_session_table(&sessions, details).into_bytes()).await
}

pub(super) async fn run_confine_show(
    home: PathBuf,
    reference: Option<String>,
) -> anyhow::Result<()> {
    let mut client = Client::connect(&home).await?;
    let sessions = client.sessions().await?;
    if sessions.is_empty() {
        if let Some(reference) = reference {
            bail!("unknown session {reference}");
        }
        write_stdout(b"no sessions\n".to_vec()).await?;
        return Ok(());
    }
    let selected = match reference.as_deref() {
        Some(reference) => {
            let session =
                find(&sessions, reference).ok_or_else(|| anyhow!("unknown session {reference}"))?;
            vec![session]
        }
        None => sessions.iter().collect(),
    };
    let mut output = String::new();
    for session in selected {
        output.push_str(&confine_block(session));
    }
    write_stdout(output.into_bytes()).await
}

fn confine_block(session: &SessionSummary) -> String {
    let name = session.name.as_deref().unwrap_or("-");
    let mode = session_confinement_mode(session);
    let mut block = format!(
        "{name} {} {} confine {mode}\n",
        session.id,
        session.harness.as_str()
    );
    let Some(info) = &session.confine else {
        return block;
    };
    block.push_str("GRANT  SOURCE\n");
    for grant in &info.grants {
        let source = info
            .reasons
            .iter()
            .find(|reason| reason.grant == *grant)
            .map_or_else(
                || "set".to_owned(),
                |reason| format!("auto: {}", reason.reason),
            );
        block.push_str(&format!("{grant}  {source}\n"));
    }
    if !info.write.is_empty() {
        block.push_str(&format!("write: {}\n", info.write.join(", ")));
    }
    block
}

/// How a kill goes: whether to skip the confirmation prompt and whether to skip the graceful exit.
pub(super) struct KillOptions {
    pub(super) yes: bool,
    pub(super) now: bool,
}

pub(super) async fn run_kill(
    home: PathBuf,
    reference: Option<String>,
    exited: bool,
    options: KillOptions,
) -> anyhow::Result<()> {
    let mut client = Client::connect(&home).await?;
    let sessions = client.sessions().await?;
    if exited {
        return kill_exited(&mut client, &sessions).await;
    }

    let reference = reference.ok_or_else(|| anyhow!("kill requires a session or --exited"))?;
    kill_one(&mut client, &sessions, &reference, options).await
}

async fn kill_exited(client: &mut Client, sessions: &[SessionSummary]) -> anyhow::Result<()> {
    let mut found = false;
    let mut failed = false;
    for summary in sessions
        .iter()
        .filter(|summary| summary.exit_code.is_some())
    {
        found = true;
        let label = summary.name.as_deref().unwrap_or(&summary.id);
        match client.kill(summary.id.clone(), false).await {
            Ok(()) => write_stdout(format!("removed {label}\n").into_bytes()).await?,
            Err(error) => {
                write_stderr(format!("{label}: {error}\n").into_bytes()).await?;
                failed = true;
            }
        }
    }
    if !found {
        return write_stdout(b"no exited sessions\n".to_vec()).await;
    }
    if failed {
        return Err(anyhow!("one or more exited sessions could not be removed"));
    }
    Ok(())
}

async fn kill_one(
    client: &mut Client,
    sessions: &[SessionSummary],
    reference: &str,
    options: KillOptions,
) -> anyhow::Result<()> {
    let target = find(sessions, reference);
    let id = target.map_or_else(|| reference.to_owned(), |session| session.id.clone());
    let running = target.is_some_and(|session| session.exit_code.is_none());
    if running && !options.yes {
        let prompt = format!("Killing {id} ends a running session. Continue? [y/N] ");
        if !confirm(
            &prompt,
            &format!("refusing to kill: session {id} is running; pass --yes to end it"),
        )
        .await?
        {
            return write_stdout(b"not killed\n".to_vec()).await;
        }
    }
    client.kill(id, options.now).await
}

pub(super) async fn run_reset(home: PathBuf, reference: String) -> anyhow::Result<()> {
    let session = resolve_session(&home, &reference).await?;
    let mut client = Client::connect(&home).await?;
    let steps = client.reset(&session).await?;
    let noun = if steps == 1 { "step" } else { "steps" };
    write_stdout(format!("reset {session}: {steps} {noun}\n").into_bytes()).await?;
    Ok(())
}

pub(super) async fn run_explain(home: PathBuf, reference: String) -> anyhow::Result<()> {
    let session = resolve_session(&home, &reference).await?;
    let mut client = Client::connect(&home).await?;
    let info = client.explain(session.clone()).await?;
    let mut output = format_explain(&info);

    let sessions = client.sessions().await?;
    if let Some(summary) = sessions.into_iter().find(|summary| summary.id == session)
        && let Some(confine) = summary.confine
    {
        let default_hides = crate::confine::default_hide_names(summary.harness);
        let cwd = summary.cwd;
        let user_home = std::env::var_os("HOME").map(PathBuf::from);
        let help = tokio::task::spawn_blocking(move || {
            let exists = |path: &str| {
                if path == "~" {
                    return user_home.as_ref().is_some_and(|home| home.exists());
                }
                if let Some(relative) = path.strip_prefix("~/") {
                    return user_home
                        .as_ref()
                        .is_some_and(|home| home.join(relative).exists());
                }
                Path::new(path).exists()
            };
            crate::grant::denial_help(&confine, cwd.as_deref(), &default_hides, &exists)
        })
        .await?;
        output.push_str(&help);
    }
    write_stdout(output.into_bytes()).await
}

pub(super) async fn run_screen(
    home: PathBuf,
    session: String,
    rows: Option<usize>,
) -> anyhow::Result<()> {
    let session = resolve_session(&home, &session).await?;
    let mut client = Client::connect(&home).await?;
    let lines = client.screen(session).await?;
    let lines = if let Some(rows) = rows {
        let start = lines.len().saturating_sub(rows);
        lines.into_iter().skip(start).collect::<Vec<_>>()
    } else {
        lines
    };
    if lines.is_empty() {
        return write_stdout(Vec::new()).await;
    }
    write_stdout(format!("{}\n", lines.join("\n")).into_bytes()).await
}

pub(super) async fn run_messages(
    home: PathBuf,
    session: Option<String>,
    state: Option<String>,
) -> anyhow::Result<()> {
    let session = match session {
        Some(reference) => Some(resolve_session(&home, &reference).await?),
        None => None,
    };
    let mut client = Client::connect(&home).await?;
    let messages = client.messages(session, state).await?;
    write_stdout(format_messages_table(&messages).into_bytes()).await
}

pub(super) async fn run_cancel(home: PathBuf, message: String) -> anyhow::Result<()> {
    let mut client = Client::connect(&home).await?;
    client.cancel_message(message).await
}

pub(super) async fn run_attach_command(
    home: PathBuf,
    attach_options: AttachOptions,
    session: String,
    force: bool,
) -> anyhow::Result<()> {
    if !stdin_is_terminal() {
        return Err(anyhow!("attach needs a terminal on stdin"));
    }
    let session = resolve_session(&home, &session).await?;
    let client = Client::connect(&home).await?;
    let (cols, rows) = terminal_size_with_default()?;
    attach::run(
        client,
        &home,
        attach_options,
        AttachRequest::new(session, force, cols, rows),
    )
    .await
}
