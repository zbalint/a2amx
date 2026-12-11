//! Claude Code `UserPromptSubmit` hook adapter.

use std::io::{self, Read, Write};
use std::time::Duration;

use serde_json::Value;

use crate::client::Client;
use crate::mcp;
use crate::wire::{Request, Response};

const HOOK_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_STDIN_BYTES: usize = 2 * 1024 * 1024;
const MAX_HOOK_PROMPT_BYTES: usize = 512 * 1024;

const STDIN_READ_FAILED: &str = "cannot read hook input";
const STDIN_TOO_LARGE: &str = "hook input is too large";
const INVALID_PAYLOAD: &str = "invalid hook payload";
const PROMPT_MISSING: &str = "hook payload has no prompt";
const PROMPT_TOO_LARGE: &str = "hook prompt is too large";
const CONFIGURATION_FAILED: &str = "daemon credentials are unavailable";
const REQUEST_TIMED_OUT: &str = "daemon request timed out";
const REQUEST_FAILED: &str = "daemon request failed";
const UNEXPECTED_RESPONSE: &str = "unexpected daemon response";
const STDOUT_WRITE_FAILED: &str = "cannot write hook decision";

/// Read the harness payload, report it to the daemon, and fail open on every
/// error. Hook stdout is part of the harness conversation, so it stays empty
/// unless the daemon explicitly blocks the prompt.
pub async fn run() -> anyhow::Result<()> {
    let outcome = async {
        let input = read_stdin().await?;
        let Some(prompt) = prompt_of(&input)? else {
            return Ok(());
        };
        if let Some(reason) = block_reason(prompt).await? {
            write_block(reason).await?;
        }
        Ok::<(), &'static str>(())
    }
    .await;
    if let Err(text) = outcome {
        note(text);
    }
    Ok(())
}

fn prompt_of(input: &[u8]) -> Result<Option<String>, &'static str> {
    let mut payload: Value = serde_json::from_slice(input).map_err(|_| INVALID_PAYLOAD)?;
    let object = payload.as_object_mut().ok_or(INVALID_PAYLOAD)?;
    if let Some(event) = object.get("hook_event_name")
        && event.as_str() != Some("UserPromptSubmit")
    {
        return Ok(None);
    }
    let Value::String(prompt) = object.remove("prompt").ok_or(PROMPT_MISSING)? else {
        return Err(PROMPT_MISSING);
    };
    // shortcut: larger prompts are allowed unexamined; envelopes are about 33 KiB.
    // Raise the cap if huge human prompts need this same safety net.
    if prompt.len() > MAX_HOOK_PROMPT_BYTES {
        return Err(PROMPT_TOO_LARGE);
    }
    Ok(Some(prompt))
}

async fn block_reason(prompt: String) -> Result<Option<String>, &'static str> {
    let (address, token) = mcp::configuration().map_err(|_| CONFIGURATION_FAILED)?;
    let response = tokio::time::timeout(HOOK_TIMEOUT, async move {
        let mut client = Client::connect_addr(address, &token).await?;
        client.request(Request::ReportPrompt { prompt }).await
    })
    .await
    .map_err(|_| REQUEST_TIMED_OUT)?
    .map_err(|_| REQUEST_FAILED)?;
    match response {
        Response::PromptVerdict { verdict, reason } => match verdict.as_str() {
            "allow" => Ok(None),
            "block" => Ok(Some(reason.unwrap_or_default())),
            _ => Err(UNEXPECTED_RESPONSE),
        },
        _ => Err(UNEXPECTED_RESPONSE),
    }
}

async fn write_block(reason: String) -> Result<(), &'static str> {
    tokio::task::spawn_blocking(move || -> io::Result<()> {
        let stdout = io::stdout();
        let mut output = stdout.lock();
        serde_json::to_writer(
            &mut output,
            &serde_json::json!({
                "decision": "block", "reason": reason,
            }),
        )?;
        output.write_all(b"\n")?;
        output.flush()?;
        Ok(())
    })
    .await
    .map_err(|_| STDOUT_WRITE_FAILED)?
    .map_err(|_| STDOUT_WRITE_FAILED)
}

async fn read_stdin() -> Result<Vec<u8>, &'static str> {
    tokio::task::spawn_blocking(|| {
        let stdin = io::stdin();
        let stdin = stdin.lock();
        let mut input = Vec::new();
        let limit = u64::try_from(MAX_STDIN_BYTES + 1).map_err(|_| STDIN_READ_FAILED)?;
        stdin
            .take(limit)
            .read_to_end(&mut input)
            .map_err(|_| STDIN_READ_FAILED)?;
        if input.len() > MAX_STDIN_BYTES {
            return Err(STDIN_TOO_LARGE);
        }
        Ok(input)
    })
    .await
    .map_err(|_| STDIN_READ_FAILED)?
}

fn note(reason: &str) {
    // Hook diagnostics are best effort: a broken stderr must not turn fail-open
    // handling into a non-zero hook exit.
    let _ = writeln!(io::stderr().lock(), "a2amx hook: {reason}");
}
