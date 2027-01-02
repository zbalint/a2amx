#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;
#[path = "omp_smoke/fake_model.rs"]
mod fake_model;
#[path = "omp_smoke/replies.rs"]
mod replies;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use a2amx::client::Client;
use a2amx::harness::Deliver;
use a2amx::wire::{MessageInfo, Request, Response};
use anyhow::{Result, bail, ensure};
use fake_model::{FakeServer, RequestRecord, content_text, write_models};
use serde_json::{Value, json};

const ENVELOPE_TEXT: &str = "<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nI found the regression in parser.py.\n</a2amx-message>";
const WAIT: Duration = Duration::from_secs(60);

async fn omp_available() -> Result<bool> {
    let status = tokio::task::spawn_blocking(|| {
        Command::new("omp")
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    })
    .await?;
    match status {
        Ok(status) => {
            ensure!(
                status.success(),
                "omp --version failed with status {status}"
            );
            Ok(true)
        }
        Err(error) => {
            eprintln!("omp smoke: skipped (omp --version could not be launched: {error})");
            Ok(false)
        }
    }
}

async fn launch_omp(home: &Path, scratch: &Path, prompt: &str) -> Result<String> {
    let script = r#"exec omp -p --no-prewalk --no-session --no-title --no-lsp --model fake/fake-1 "$@" "$0" < /dev/null"#;
    let home = home.to_path_buf();
    let scratch = scratch.to_path_buf();
    let prompt = prompt.to_owned();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_a2amx"))
            .arg("--home")
            .arg(home)
            .args([
                "new",
                "--detach",
                "--name",
                "agent-review",
                "--harness",
                "omp",
                "--",
                "sh",
                "-c",
                script,
                &prompt,
            ])
            .env("PI_CODING_AGENT_DIR", scratch)
            .stdin(Stdio::null())
            .output()
    })
    .await??;
    ensure!(
        output.status.success(),
        "a2amx new --harness omp failed with status {}",
        output.status
    );
    let session = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    ensure!(!session.is_empty(), "a2amx new returned no session id");
    Ok(session)
}

async fn wait_for_record<F>(
    server: &FakeServer,
    label: &str,
    timeout: Duration,
    predicate: F,
) -> Result<RequestRecord>
where
    F: Fn(&RequestRecord) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        server.ensure_healthy().await?;
        let records = server.snapshot().await;
        if let Some(record) = records.iter().find(|record| predicate(record)) {
            return Ok(record.clone());
        }
        if Instant::now() >= deadline {
            bail!(
                "timed out waiting for {label}; fake-server records: {}",
                records_summary(&records)
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn query_status(home: &Path, id: &str) -> Option<MessageInfo> {
    let mut client = Client::connect(home).await.ok()?;
    match client
        .request(Request::MessageStatus { id: id.to_owned() })
        .await
        .ok()?
    {
        Response::Status { message } => Some(message),
        _ => None,
    }
}

async fn wait_native_receipt(home: &Path, id: &str, server: &FakeServer) -> Result<MessageInfo> {
    let deadline = Instant::now() + WAIT;
    let mut last = String::from("no status response");
    loop {
        server.ensure_healthy().await?;
        if let Some(message) = query_status(home, id).await {
            last = status_summary(&message);
            if message.state == "submitted" && message.evidence.as_deref() == Some("native_receipt")
            {
                return Ok(message);
            }
        }
        if Instant::now() >= deadline {
            bail!("timed out waiting for native_receipt for {id}; last status: {last}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn status_summary(message: &MessageInfo) -> String {
    format!(
        "state={}, evidence={}, hold_reason={}",
        message.state,
        message.evidence.as_deref().unwrap_or("-"),
        message.hold_reason.as_deref().unwrap_or("-")
    )
}

fn records_summary(records: &[RequestRecord]) -> String {
    records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let user = record
                .last_user
                .as_deref()
                .map(summary_text)
                .unwrap_or_else(|| "-".to_owned());
            let text = record.last_user.as_deref().unwrap_or("");
            let tail = &text[text.char_indices().rev().nth(159).map_or(0, |(index, _)| index)..];
            let tool_text: Vec<String> = record.tool_messages.iter().map(|text| text.chars().take(512).collect()).collect();
            format!(
                "r{index}: user={user:?}, tail={tail:?}, exact_envelope={}, contains_envelope={}, role={:?}, tools={:?}, tool_messages={tool_text:?}",
                record.last_user.as_deref() == Some(ENVELOPE_TEXT),
                record.last_user.as_deref().is_some_and(|text| text.contains(ENVELOPE_TEXT)),
                record.last_role,
                record.tools,
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn summary_text(text: &str) -> String {
    let mut summary = text
        .chars()
        .map(|character| {
            if matches!(character, '\n' | '\r') {
                ' '
            } else {
                character
            }
        })
        .take(96)
        .collect::<String>();
    if text.chars().count() > 96 {
        summary.push_str("...");
    }
    summary
}

async fn send_and_expect_queued(home: &Path, sender: &mut Client) -> Result<String> {
    let response = sender
        .request(Request::SendMessage {
            to: "agent-review@host-a".to_owned(),
            subject: "Parser issue".to_owned(),
            message: "I found the regression in parser.py.".to_owned(),
        })
        .await?;
    let Response::Accepted { id, .. } = response else {
        bail!("generic sender did not accept the message");
    };

    let initial = Client::connect(home)
        .await?
        .request(Request::MessageStatus { id: id.clone() })
        .await?;
    let Response::Status { message } = initial else {
        bail!("message status was unavailable immediately after acceptance");
    };
    ensure!(
        message.evidence.as_deref() != Some("native_receipt")
            && matches!(
                message.state.as_str(),
                "pending" | "delivering" | "submitted"
            ),
        "message was not queued mid-turn before the slow turn completed: {}",
        status_summary(&message)
    );
    Ok(id)
}

async fn expect_native_receipt_and_envelope(
    home: &Path,
    id: &str,
    server: &FakeServer,
) -> Result<()> {
    let delivered = wait_native_receipt(home, id, server).await?;
    ensure!(
        delivered.evidence.as_deref() == Some("native_receipt"),
        "message did not receive native receipt: {}",
        status_summary(&delivered)
    );
    wait_for_record(server, "the exact native envelope", WAIT, |record| {
        record.last_user.as_deref() == Some(ENVELOPE_TEXT)
    })
    .await?;
    let records = server.snapshot().await;
    ensure!(
        records.iter().all(|record| {
            record
                .last_user
                .as_deref()
                .is_none_or(|text| !text.contains("User interjection"))
        }),
        "fake-server request contained an unexpected User interjection: {}",
        records_summary(&records)
    );
    Ok(())
}

async fn native_message_case(home: &Path, server: &FakeServer, scratch: &Path) -> Result<()> {
    write_models(scratch, server.port())?;
    let mut admin = Client::connect(home).await?;
    let common::Agent {
        token: sender_token,
        addr: sender_addr,
        ..
    } = common::TeamAgent {
        deliver: Deliver::Auto,
        ..common::TeamAgent::named("agent-plan")
    }
    .spawn(&mut admin, home)
    .await;
    launch_omp(home, scratch, "SLOW work").await?;
    wait_for_record(
        server,
        "the initial SLOW request",
        Duration::from_secs(30),
        |record| {
            record
                .last_user
                .as_deref()
                .is_some_and(|text| text.contains("SLOW"))
        },
    )
    .await?;
    let mut sender = Client::connect_addr(sender_addr, &sender_token).await?;
    let id = send_and_expect_queued(home, &mut sender).await?;
    expect_native_receipt_and_envelope(home, &id, server).await
}

const SUBAGENT_TASK_PREFIX: &str = "Reply with the word ok after CALL ";
const MESSAGING_TOOLS: &[&str] = &["list_agents", "send_message", "message_status"];

struct ToolRoute {
    label: &'static str,
    name: &'static str,
    args: Value,
    subagent_expected: &'static [&'static str],
}

impl ToolRoute {
    fn call_json(&self) -> Value {
        json!({"name": self.name, "args": self.args})
    }
}

fn tool_routes() -> [ToolRoute; 2] {
    [
        ToolRoute {
            label: "bash",
            name: "bash",
            args: json!({"command": "list_agents -j '{}'"}),
            subagent_expected: &["list_agents: command not found"],
        },
        ToolRoute {
            label: "eval",
            name: "eval",
            args: json!({"language": "py", "code": "print(await tool.list_agents({}))"}),
            subagent_expected: &["Unknown tool", "list_agents"],
        },
    ]
}

fn tool_name(tool: &Value) -> Option<&str> {
    tool.get("function")
        .and_then(|function| function.get("name"))
        .and_then(Value::as_str)
        .or_else(|| tool.get("name").and_then(Value::as_str))
}

fn tool_array(record: &RequestRecord) -> Result<&Vec<Value>> {
    let tools = record
        .request
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("request[\"tools\"] was not an array"))?;
    let has = |name: &str| tools.iter().any(|tool| tool_name(tool) == Some(name));
    ensure!(
        has("bash") && has("eval"),
        "request tools must contain bash and eval; got {:?}",
        record.tools
    );
    Ok(tools)
}

fn system_message(record: &RequestRecord, label: &str) -> Result<String> {
    let first = record
        .request
        .get("messages")
        .and_then(Value::as_array)
        .and_then(|messages| messages.first())
        .ok_or_else(|| anyhow::anyhow!("{label}: request[\"messages\"][0] missing"))?;
    ensure!(
        first.get("role").and_then(Value::as_str) == Some("system"),
        "{label}: request[\"messages\"][0] role was not system"
    );
    Ok(content_text(first.get("content").unwrap_or(&Value::Null)))
}

fn ensure_main_lists_tools(record: &RequestRecord, label: &str, names: &[&str]) -> Result<()> {
    let tools = tool_array(record)?;
    let system = system_message(record, label)?;
    for name in names {
        let prefix = format!("- `{name}`");
        ensure!(
            system.lines().any(|line| line.starts_with(&prefix)),
            "{label}: system message omitted {prefix}"
        );
    }
    let eval_description = tools
        .iter()
        .find(|tool| tool_name(tool) == Some("eval"))
        .and_then(|tool| tool.get("function"))
        .and_then(|function| function.get("description"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("{label}: eval tool had no function.description"))?;
    let session_tools = eval_description
        .lines()
        .find(|line| line.starts_with("Session tool names:"))
        .ok_or_else(|| {
            anyhow::anyhow!("{label}: eval tool description omitted \"Session tool names:\"")
        })?;
    for name in MESSAGING_TOOLS {
        ensure!(
            session_tools.contains(name),
            "{label}: eval Session tool names line omitted {name}: {session_tools}"
        );
    }
    Ok(())
}

async fn native_tools_case(
    home: &Path,
    server: &FakeServer,
    scratch: &Path,
    route: &ToolRoute,
) -> Result<()> {
    write_models(scratch, server.port())?;
    launch_omp(home, scratch, &format!("CALL {}", route.call_json())).await?;
    let first = wait_for_record(server, "the messaging-tool request", WAIT, |record| {
        record
            .last_user
            .as_deref()
            .is_some_and(|text| text.contains("CALL "))
    })
    .await?;
    ensure_main_lists_tools(&first, route.label, MESSAGING_TOOLS)?;
    let tool_result = wait_for_record(
        server,
        &format!("the {} list_agents tool result", route.label),
        WAIT,
        |record| record.last_role.as_deref() == Some("tool"),
    )
    .await?;
    ensure!(
        tool_result
            .tool_messages
            .iter()
            .any(|message| message.contains("agent-review@host-a")),
        "{} list_agents result did not contain agent-review@host-a: {:?}",
        route.label,
        tool_result.tool_messages
    );
    Ok(())
}

fn ensure_subagent_hides_tools(record: &RequestRecord, label: &str) -> Result<()> {
    let serialized_tools = serde_json::to_string(tool_array(record)?)?;
    let system = system_message(record, &format!("{label} subagent"))?;
    for name in MESSAGING_TOOLS {
        ensure!(
            !serialized_tools.contains(name),
            "{label} subagent request tools mentioned {name}"
        );
        let prefix = format!("- `{name}`");
        ensure!(
            !system.lines().any(|line| line.starts_with(&prefix)),
            "{label} subagent system message listed {prefix}"
        );
    }
    Ok(())
}

async fn subagent_tools_case(
    home: &Path,
    server: &FakeServer,
    scratch: &Path,
    route: &ToolRoute,
) -> Result<()> {
    write_models(scratch, server.port())?;
    let task = format!("{SUBAGENT_TASK_PREFIX}{}", route.call_json());
    launch_omp(home, scratch, &format!("SPAWN {task}")).await?;
    let first = wait_for_record(server, "the main SPAWN request", WAIT, |record| {
        record
            .last_user
            .as_deref()
            .is_some_and(|text| text.contains("SPAWN"))
    })
    .await?;
    ensure_main_lists_tools(&first, "main OMP request", &["send_message"])?;
    let is_subagent = |record: &RequestRecord| {
        record
            .last_user
            .as_deref()
            .is_some_and(|text| text.contains(SUBAGENT_TASK_PREFIX) && !text.contains("SPAWN"))
    };
    let subagent = wait_for_record(
        server,
        &format!("the {} subagent request", route.label),
        Duration::from_secs(30),
        is_subagent,
    )
    .await?;
    ensure_subagent_hides_tools(&subagent, route.label)?;
    let result = wait_for_record(
        server,
        &format!("the {} subagent tool result", route.label),
        Duration::from_secs(30),
        |record| record.last_role.as_deref() == Some("tool") && is_subagent(record),
    )
    .await?;
    let text = result.tool_messages.join("\n");
    for expected in route.subagent_expected {
        ensure!(
            text.contains(expected),
            "{} subagent tool result omitted {expected:?}: {text:?}",
            route.label
        );
    }
    ensure!(
        !text.contains("agent-review@host-a"),
        "{} subagent tool result unexpectedly contained agent-review@host-a: {text:?}",
        route.label
    );
    Ok(())
}
fn merge_cleanup_results(
    outcome: Result<()>,
    server_outcome: Result<()>,
    daemon_outcome: Result<()>,
) -> Result<()> {
    let mut errors = Vec::new();
    if let Err(error) = outcome {
        errors.push(error.to_string());
    }
    if let Err(error) = server_outcome {
        errors.push(format!("fake-server cleanup: {error}"));
    }
    if let Err(error) = daemon_outcome {
        errors.push(format!("daemon cleanup: {error}"));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        bail!("{}", errors.join("; "))
    }
}

struct SmokeFixture {
    home: tempfile::TempDir,
    daemon: a2amx::daemon::Daemon,
    server: FakeServer,
    scratch: tempfile::TempDir,
}

impl SmokeFixture {
    async fn start() -> Result<Self> {
        let (home, daemon) = common::start_daemon().await;
        let server = FakeServer::start().await?;
        let scratch = tempfile::tempdir()?;
        Ok(Self {
            home,
            daemon,
            server,
            scratch,
        })
    }

    async fn finish(self, outcome: Result<()>) -> Result<()> {
        let outcome = self.server.with_request_dump(outcome).await;
        let server_outcome = self.server.shutdown().await;
        let daemon_outcome = self.daemon.shutdown().await;
        merge_cleanup_results(outcome, server_outcome, daemon_outcome)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the omp binary; run with cargo test -- --ignored"]
async fn a_native_message_reaches_real_omp_and_is_receipted() -> Result<()> {
    if !omp_available().await? {
        return Ok(());
    }
    let fixture = SmokeFixture::start().await?;
    let outcome =
        native_message_case(fixture.home.path(), &fixture.server, fixture.scratch.path()).await;
    fixture.finish(outcome).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the omp binary; run with cargo test -- --ignored"]
async fn real_omp_calls_the_messaging_tools_natively() -> Result<()> {
    if !omp_available().await? {
        return Ok(());
    }
    for route in tool_routes() {
        let fixture = SmokeFixture::start().await?;
        let outcome = native_tools_case(
            fixture.home.path(),
            &fixture.server,
            fixture.scratch.path(),
            &route,
        )
        .await;
        fixture.finish(outcome).await?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the omp binary; run with cargo test -- --ignored"]
async fn a_subagent_gets_no_messaging_tools() -> Result<()> {
    if !omp_available().await? {
        return Ok(());
    }
    for route in tool_routes() {
        let fixture = SmokeFixture::start().await?;
        let outcome = subagent_tools_case(
            fixture.home.path(),
            &fixture.server,
            fixture.scratch.path(),
            &route,
        )
        .await;
        fixture.finish(outcome).await?;
    }
    Ok(())
}
