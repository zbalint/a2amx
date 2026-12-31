use super::FakeServer;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn send_http(port: u16, method: &str, path: &str, body: &[u8]) -> Result<(String, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let headers = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await?;
    let text = String::from_utf8(raw)?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| anyhow::anyhow!("missing HTTP header separator in response: {text:?}"))?;
    let status = head.lines().next().unwrap_or_default().to_owned();
    Ok((status, body.to_owned()))
}

async fn post_messages(port: u16, messages: Value) -> Result<Vec<Value>> {
    let payload = serde_json::to_vec(&json!({ "messages": messages }))?;
    let (status, body) = send_http(port, "POST", "/v1/chat/completions", &payload).await?;
    ensure!(status == "HTTP/1.1 200 OK", "unexpected status: {status:?}");
    let frames: Vec<&str> = body
        .split("\n\n")
        .filter_map(|block| block.strip_prefix("data: "))
        .collect();
    ensure!(
        frames.last() == Some(&"[DONE]"),
        "expected final [DONE] frame, got: {frames:?}"
    );
    frames[..frames.len() - 1]
        .iter()
        .map(|frame| Ok(serde_json::from_str::<Value>(frame)?))
        .collect()
}

fn assert_finish_frame(frame: &Value, expected_reason: &str) {
    let choice = &frame["choices"][0];
    assert_eq!(choice["delta"], json!({}));
    assert_eq!(choice["finish_reason"], json!(expected_reason));
}

/// The tool call the server answers with, as `{"id", "name", "args"}`.
async fn tool_call_reply(messages: Value) -> Result<Value> {
    let server = FakeServer::start().await?;
    let frames = post_messages(server.port(), messages).await?;
    server.shutdown().await?;

    assert_eq!(frames.len(), 2);
    assert_finish_frame(&frames[1], "tool_calls");
    let call = &frames[0]["choices"][0]["delta"]["tool_calls"][0];
    let arguments = call["function"]["arguments"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("tool call without arguments: {call}"))?;
    let args: Value = serde_json::from_str(arguments)?;
    Ok(json!({"id": call["id"], "name": call["function"]["name"], "args": args}))
}

#[tokio::test]
async fn call_request_returns_tool_call_with_args_and_fake_call_id() -> Result<()> {
    let call = tool_call_reply(json!([
        {"role": "user", "content": r#"please CALL {"name":"n","args":{"k":1}}"#}
    ]))
    .await?;
    assert_eq!(
        call,
        json!({"id": "fake-call", "name": "n", "args": {"k": 1}})
    );
    Ok(())
}

fn spawn_args(task: &str) -> Value {
    json!({
        "i": "Spawning probe",
        "context": "probe context",
        "tasks": [{"task": task, "solutionSpace": "none"}]
    })
}

#[tokio::test]
async fn spawn_request_returns_task_tool_call_with_fake_task_id() -> Result<()> {
    let call = tool_call_reply(json!([{"role": "user", "content": "SPAWN do it"}])).await?;
    assert_eq!(
        call,
        json!({"id": "fake-task", "name": "task", "args": spawn_args("do it")})
    );
    Ok(())
}

#[tokio::test]
async fn other_message_returns_ok_and_stop() -> Result<()> {
    let server = FakeServer::start().await?;
    let frames =
        post_messages(server.port(), json!([{"role": "user", "content": "hello"}])).await?;
    server.shutdown().await?;

    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0]["choices"][0]["delta"]["content"], json!("ok"));
    assert_finish_frame(&frames[1], "stop");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_and_spawn_tool_followup_stream_eight_chunks_concurrently() -> Result<()> {
    let server = FakeServer::start().await?;
    let port = server.port();
    let (slow_frames, followup_frames) = tokio::join!(
        post_messages(
            port,
            json!([{"role": "user", "content": "SLOW SPAWN do it"}])
        ),
        post_messages(
            port,
            json!([
                {"role": "user", "content": "SPAWN x"},
                {"role": "user", "content": "neutral"},
                {"role": "tool", "content": "done"}
            ]),
        ),
    );
    server.shutdown().await?;

    let expected_chunks: Vec<Value> = (0..8).map(|i| json!(format!("chunk-{i}"))).collect();
    for frames in [slow_frames?, followup_frames?] {
        assert_eq!(frames.len(), 9);
        let chunks: Vec<Value> = frames[..8]
            .iter()
            .map(|frame| frame["choices"][0]["delta"]["content"].clone())
            .collect();
        assert_eq!(chunks, expected_chunks);
        assert_finish_frame(&frames[8], "stop");
    }
    Ok(())
}

#[tokio::test]
async fn invalid_json_returns_400_and_fails_shutdown() -> Result<()> {
    let server = FakeServer::start().await?;
    let (status, _) = send_http(server.port(), "POST", "/v1/chat/completions", b"not json").await?;
    assert_eq!(status, "HTTP/1.1 400 Bad Request");
    let err = server.shutdown().await.unwrap_err().to_string();
    assert!(
        err.contains("connection: invalid completion JSON"),
        "unexpected shutdown error: {err}"
    );
    Ok(())
}

#[tokio::test]
async fn non_post_or_wrong_path_returns_404_and_shutdown_succeeds() -> Result<()> {
    let server = FakeServer::start().await?;
    let (get_status, _) = send_http(server.port(), "GET", "/v1/chat/completions", b"{}").await?;
    assert_eq!(get_status, "HTTP/1.1 404 Not Found");
    let (path_status, _) = send_http(server.port(), "POST", "/v1/models", b"{}").await?;
    assert_eq!(path_status, "HTTP/1.1 404 Not Found");
    server.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn spawn_wins_over_call_and_keeps_whole_tail() -> Result<()> {
    let call = tool_call_reply(json!([
        {"role": "user", "content": r#"SPAWN do it CALL {"name":"n"}"#}
    ]))
    .await?;
    let args = spawn_args(r#"do it CALL {"name":"n"}"#);
    assert_eq!(
        call,
        json!({"id": "fake-task", "name": "task", "args": args})
    );
    Ok(())
}

#[tokio::test]
async fn call_in_prior_user_before_tool_result_returns_ok() -> Result<()> {
    let server = FakeServer::start().await?;
    let frames = post_messages(
        server.port(),
        json!([
            {"role": "user", "content": r#"CALL {"name":"n"}"#},
            {"role": "tool", "content": "result"}
        ]),
    )
    .await?;
    server.shutdown().await?;

    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0]["choices"][0]["delta"]["content"], json!("ok"));
    assert_finish_frame(&frames[1], "stop");
    Ok(())
}
