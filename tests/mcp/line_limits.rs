use super::*;

#[track_caller]
fn assert_request_too_large(response: &Value) {
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(response["id"], Value::Null);
    assert_eq!(response["error"]["message"], "request too large");
}

#[track_caller]
fn assert_exits_cleanly(mcp: &mut McpProcess) {
    let trailing = mcp.read_to_eof();
    assert!(trailing.is_empty());
    assert_eq!(mcp.child.wait().expect("wait for MCP").code(), Some(0));
}

#[track_caller]
fn assert_pong(response: &Value) {
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"], json!({}));
}

#[tokio::test]
async fn mcp_rejects_oversized_line_and_resumes() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        let mut line = vec![b'x'; MAX_FRAME_LEN + 1];
        line.push(b'\n');
        mcp.send_bytes(&line);
        assert_request_too_large(&mcp.read());
        assert_pong(&mcp.send(rpc(1, "ping", json!({}))));
        mcp.close_stdin();
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}

#[tokio::test]
async fn mcp_discards_the_rest_of_an_oversized_line() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        let line = vec![b'x'; 2 * MAX_FRAME_LEN];
        for chunk in line.chunks(300_000) {
            mcp.send_bytes(chunk);
        }
        mcp.send_bytes(b"\n");
        assert_request_too_large(&mcp.read());
        assert_pong(&mcp.send(rpc(1, "ping", json!({}))));
        mcp.close_stdin();
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}

#[tokio::test]
async fn mcp_accepts_a_line_at_the_inclusive_limit() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        let mut line = vec![b'x'; MAX_FRAME_LEN];
        line.push(b'\n');
        mcp.send_bytes(&line);
        let parse_error = mcp.read();
        assert_eq!(parse_error["error"]["code"], -32700);
        assert_eq!(parse_error["id"], Value::Null);
        mcp.close_stdin();
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}

#[tokio::test]
async fn mcp_reports_an_oversized_line_terminated_by_eof() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        mcp.send_bytes(&vec![b'x'; MAX_FRAME_LEN + 1]);
        mcp.close_stdin();
        assert_request_too_large(&mcp.read());
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}

#[tokio::test]
async fn mcp_accepts_an_unterminated_ping_at_eof() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        mcp.send_bytes(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
        mcp.close_stdin();
        assert_pong(&mcp.read());
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}

#[tokio::test]
async fn mcp_rejects_oversized_send_message_before_daemon_write() {
    mcp_scenario(&["agent-plan"], |mut mcp| {
        let response = mcp.send(call_tool(
            1,
            "send_message",
            json!({
                "to": "a".repeat(2 * 1024 * 1024),
                "subject": "Subject",
                "message": "Body",
            }),
        ));
        assert_request_too_large(&response);
        let response = mcp.send(call_tool(2, "list_agents", json!({})));
        assert_eq!(
            tool_result(&response),
            json!({"agents":[
                {"address":"agent-plan@host-a","state":"running","activity":"working","attached":false,"harness":"generic","you":true}
            ]})
        );
        mcp.close_stdin();
        assert_exits_cleanly(&mut mcp);
    })
    .await;
}
