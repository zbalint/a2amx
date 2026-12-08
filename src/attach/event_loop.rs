//! The select loop over stdin, resize, the viewer tick and daemon frames.

use std::io::{self, Read};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use tokio::sync::mpsc;

use crate::client::Attachment;
use crate::terminal::terminal_size_with_default;
use crate::wire::{ClientFrame, ServerFrame};

use super::{AttachOutcome, AttachmentState, INPUT_CHUNK};

pub(super) async fn run_attachment_loop(
    mut state: AttachmentState,
) -> anyhow::Result<AttachOutcome> {
    let (input_tx, mut input_rx) = mpsc::channel::<Option<Vec<u8>>>(8);
    spawn_stdin_reader(input_tx)?;
    let mut sigwinch =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change())?;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        let has_attachment = state.attachment.is_some();
        let outcome = tokio::select! {
            input = input_rx.recv() => handle_input(&mut state, input.flatten()).await?,
            _ = sigwinch.recv() => handle_resize(&mut state).await?,
            _ = tick.tick() => handle_tick(&mut state).await?,
            Some(frame) = recv_attachment(&mut state.attachment), if has_attachment => {
                handle_frame(&mut state, frame).await?
            }
        };
        if let Some(outcome) = outcome {
            return Ok(outcome);
        }
        let output = state.output.clone();
        tokio::task::spawn_blocking(move || output.flush()).await??;
    }
}

/// Handles one stdin chunk, or `None` when stdin reached EOF or errored.
async fn handle_input(
    state: &mut AttachmentState,
    input: Option<Vec<u8>>,
) -> anyhow::Result<Option<AttachOutcome>> {
    let Some(bytes) = input else {
        if let Some(attached) = state.attachment.as_mut() {
            let _ = attached.send(ClientFrame::Detach).await;
        }
        return Ok(Some(state.detached_outcome()));
    };
    let now = Instant::now();
    let mut offset = 0;
    while offset < bytes.len() {
        let step = state.model.step(&bytes, offset, now);
        offset += step.consumed;
        if let Some(outcome) = state.perform_intents(step.intents).await? {
            return Ok(Some(outcome));
        }
    }
    Ok(None)
}

async fn handle_resize(state: &mut AttachmentState) -> anyhow::Result<Option<AttachOutcome>> {
    let Ok((new_cols, new_rows)) = terminal_size_with_default() else {
        return Ok(None);
    };
    let intents = state.model.resize(new_cols, new_rows, Instant::now());
    state.perform_intents(intents).await
}

async fn handle_tick(state: &mut AttachmentState) -> anyhow::Result<Option<AttachOutcome>> {
    let intents = state.model.on_tick(Instant::now());
    state.perform_intents(intents).await
}

async fn handle_frame(
    state: &mut AttachmentState,
    frame: anyhow::Result<Option<ServerFrame>>,
) -> anyhow::Result<Option<AttachOutcome>> {
    let Some(frame) = frame? else {
        return Ok(Some(state.detached_outcome()));
    };
    match frame {
        ServerFrame::Data(data) => {
            let intents = state.model.on_output(data, Instant::now());
            state.perform_intents(intents).await
        }
        ServerFrame::Status(info) => {
            let intents = state.model.on_status(info, Instant::now());
            state.perform_intents(intents).await
        }
        ServerFrame::Exit(code) => Ok(Some(AttachOutcome {
            message: format!(
                "[session {} exited with code {code}]",
                state.model.session()
            ),
        })),
        ServerFrame::Detached(reason) => Ok(Some(AttachOutcome {
            message: format!("[detached: {reason}]"),
        })),
    }
}

async fn recv_attachment(
    attachment: &mut Option<Attachment>,
) -> Option<anyhow::Result<Option<ServerFrame>>> {
    let attachment = attachment.as_mut()?;
    Some(attachment.recv().await)
}

fn spawn_stdin_reader(sender: mpsc::Sender<Option<Vec<u8>>>) -> anyhow::Result<()> {
    thread::Builder::new()
        .name("a2amx-stdin-reader".to_owned())
        .spawn(move || {
            let stdin = io::stdin();
            let mut stdin = stdin.lock();
            let mut buf = [0u8; INPUT_CHUNK];
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) => {
                        let _ = sender.blocking_send(None);
                        return;
                    }
                    Ok(len) => {
                        if sender.blocking_send(Some(buf[..len].to_vec())).is_err() {
                            return;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        let _ = sender.blocking_send(None);
                        return;
                    }
                }
            }
        })
        .context("start stdin reader")?;
    Ok(())
}
