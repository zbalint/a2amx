use super::*;

#[test]
fn a_tools_call_notification_runs_the_tool_and_sends_no_reply() {
    let (tx, rx) = mpsc::channel();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut stream, _) = listener
            .accept()
            .expect("accept notification tool connection");
        expect_hello(&mut stream);
        let request = read_request(&mut stream);
        tx.send(request.clone()).expect("forward daemon request");
        if let Request::MessageStatus { id } = request {
            write_response(
                &mut stream,
                &Response::Status {
                    message: MessageInfo {
                        id,
                        from: "agent-plan@host-a".into(),
                        to: "agent-review@host-a".into(),
                        subject: "Notification check".into(),
                        state: "submitted".into(),
                        detail: None,
                        hold_reason: None,
                        evidence: None,
                        hold_explanation: None,
                        accepted_at: None,
                        updated_at: None,
                    },
                },
            );
        }
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    mcp.send_raw(
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"message_status","arguments":{"id":"m_notif"}}}"#,
    );
    let forwarded = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("notification must still execute tool");
    assert_eq!(
        forwarded,
        Request::MessageStatus {
            id: "m_notif".into()
        }
    );

    mcp.send_raw(r#"{"jsonrpc":"2.0","id":"after-notif","method":"ping"}"#);
    let ping = mcp.read();
    assert_eq!(ping["id"], "after-notif");
    assert_eq!(ping["result"], json!({}));
    server.join().expect("notification server");
}

#[test]
fn ping_initialize_and_tools_list_without_an_id_send_no_reply() {
    let (addr, _server) = spawn_scripted_server(|_listener| {});
    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));

    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"ping"}"#);
    mcp.send_raw(
        r#"{"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
    );
    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"tools/list"}"#);

    mcp.send_raw(r#"{"jsonrpc":"2.0","id":"after-notifs","method":"ping"}"#);
    let ping = mcp.read();
    assert_eq!(ping["id"], "after-notifs");
    assert_eq!(ping["result"], json!({}));
}

#[test]
fn a_null_id_is_an_id_and_gets_a_reply() {
    let (addr, _server) = spawn_scripted_server(|_listener| {});
    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));

    let reply = mcp.send(json!({"jsonrpc":"2.0","id":null,"method":"ping"}));
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], Value::Null);
    assert_eq!(reply["result"], json!({}));
}

#[test]
fn a_request_with_a_missing_or_non_string_jsonrpc_is_invalid() {
    let (addr, _server) = spawn_scripted_server(|_listener| {});
    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));

    for request in [
        json!({"jsonrpc": 2.0, "id": 1, "method": "ping"}),
        json!({"id": 2, "method": "ping"}),
    ] {
        let reply = mcp.send(request);
        assert_eq!(reply["error"]["code"], -32600);
        assert_eq!(reply["id"], Value::Null);
    }
}
