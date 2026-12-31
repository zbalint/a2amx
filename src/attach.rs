//! The interactive attach screen.

mod event_loop;
mod input;
pub mod model;
mod picker;
mod state;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::client::{AttachMode, Attachment, Client};
use crate::emulator::Size;
use crate::lookup::session_in_team;
use crate::terminal::{Output, OutputHandle, TerminalGuard, write_stderr};
use crate::wire::ClientFrame;

use self::event_loop::run_attachment_loop;
use self::model::{Geometry, Model, ModelConfig, Viewport};

const INPUT_CHUNK: usize = 8 * 1024;
#[derive(Clone, Copy)]
pub struct AttachOptions {
    pub prefix: u8,
    pub viewer_after: Option<Duration>,
}

/// What a client asks the daemon to attach: the session, whether to take it over from another client, whether to
/// attach as a read-only viewer, and the viewport. It mirrors the `Client::attach` call it ends in.
pub struct AttachRequest {
    session: String,
    force: bool,
    viewer: bool,
    viewport: Viewport,
}

impl AttachRequest {
    pub fn new(session: String, force: bool, cols: u16, rows: u16) -> Self {
        Self {
            session,
            force,
            // run never attaches as a viewer; a switch from the picker carries the model's mode.
            viewer: false,
            viewport: Viewport {
                cols,
                rows,
                status_visible: true,
            },
        }
    }
}

pub async fn run(
    client: Client,
    home: &Path,
    attach_options: AttachOptions,
    request: AttachRequest,
) -> anyhow::Result<()> {
    let AttachOptions {
        prefix,
        viewer_after,
    } = attach_options;
    let Opened {
        attachment,
        in_team,
        ..
    } = open_attachment(client, home, &request).await?;
    let AttachRequest {
        session, viewport, ..
    } = request;
    let output = Output::start()?;
    let mut terminal = TerminalGuard::enter(output.handle()?)?;
    output.send(b"\x1b[?1049h".to_vec())?;
    // shortcut: the outer terminal title is not restored on exit.
    output.send(format!("\x1b]2;a2amx: {session}\x07").into_bytes())?;

    let state = AttachmentState::new(
        attachment,
        AttachmentConfig {
            home: home.to_owned(),
            prefix,
            session,
            cols: viewport.cols,
            rows: viewport.rows,
            in_team,
            viewer_after,
            output: output.handle()?,
        },
    );
    let loop_result = run_attachment_loop(state).await;
    let restore_result = terminal.restore().await;
    let finish_result = tokio::task::spawn_blocking(move || output.finish()).await?;
    restore_result?;
    finish_result?;
    let outcome = loop_result?;
    write_stderr(format!("{}\n", outcome.message).into_bytes()).await
}

struct Opened {
    attachment: Attachment,
    top_rows: u16,
    in_team: bool,
}

async fn open_attachment(
    client: Client,
    home: &Path,
    request: &AttachRequest,
) -> anyhow::Result<Opened> {
    let in_team = session_in_team(home, &request.session).await?;
    let requested_top = request.viewport.desired_top(in_team);
    let mode = if request.viewer {
        AttachMode::Viewer {
            top_rows: requested_top,
        }
    } else {
        AttachMode::Status {
            top_rows: requested_top,
        }
    };
    let mut attachment = client
        .attach(
            &request.session,
            crate::client::AttachOptions {
                size: Size {
                    cols: request.viewport.cols,
                    rows: request.viewport.pty_rows(requested_top),
                },
                mode,
                force: request.force,
            },
        )
        .await?;
    let top_rows = attachment.top_rows();
    // shortcut: top_rows is fixed at attach, switch and toggle; resize keeps the negotiated origin until another attach.
    if requested_top > 0 && top_rows == 0 {
        attachment
            .send(ClientFrame::Resize {
                cols: request.viewport.cols,
                rows: request.viewport.pty_rows(0),
            })
            .await?;
    }
    Ok(Opened {
        attachment,
        top_rows,
        in_team,
    })
}

struct AttachOutcome {
    message: String,
}

struct AttachmentConfig {
    home: PathBuf,
    prefix: u8,
    session: String,
    cols: u16,
    rows: u16,
    in_team: bool,
    viewer_after: Option<Duration>,
    output: OutputHandle,
}

struct AttachmentState {
    attachment: Option<Attachment>,
    home: PathBuf,
    model: Model,
    picker_control: Option<Client>,
    output: OutputHandle,
}

impl AttachmentState {
    fn new(attachment: Attachment, config: AttachmentConfig) -> Self {
        let AttachmentConfig {
            home,
            prefix,
            session,
            cols,
            rows,
            in_team,
            viewer_after,
            output,
        } = config;
        let top_rows = attachment.top_rows();
        let geometry = Geometry {
            viewport: Viewport {
                cols,
                rows,
                status_visible: true,
            },
            in_team,
            granted_top: top_rows,
        };
        Self {
            attachment: Some(attachment),
            home,
            model: Model::new(
                ModelConfig {
                    session,
                    geometry,
                    prefix,
                    viewer: false,
                    viewer_after,
                },
                Instant::now(),
            ),
            picker_control: None,
            output,
        }
    }

    pub(super) fn detached_outcome(&self) -> AttachOutcome {
        AttachOutcome {
            message: format!("[detached from {}]", self.model.session()),
        }
    }
}
