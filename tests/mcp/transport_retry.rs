use super::*;

#[test]
fn mcp_dead_daemon_is_a_tool_failure_and_stdout_stays_json() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("dead-daemon listener");
    let addr = listener.local_addr().expect("dead-daemon address");
    drop(listener);

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "list_agents", json!({})));
    let failure = failed_tool_result(&response);
    assert_eq!(failure["code"], "daemon_unreachable");
    assert!(response.is_object());
}
#[test]
fn mcp_retries_read_once_after_transport_io() {
    let (addr, server) = spawn_scripted_server(|listener| {
        let (mut first, _) = listener.accept().expect("accept first read connection");
        expect_hello(&mut first);
        let first_request = read_request(&mut first);
        assert!(matches!(first_request, Request::ListAgents));
        drop(first);

        let (mut second, _) = listener.accept().expect("accept retried read connection");
        expect_hello(&mut second);
        let second_request = read_request(&mut second);
        assert!(matches!(second_request, Request::ListAgents));
        write_response(
            &mut second,
            &Response::Agents {
                agents: Vec::new(),
                owner: None,
            },
        );
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "list_agents", json!({})));
    assert_eq!(tool_result(&response), json!({"agents": []}));
    server.join().expect("read retry server");
}

#[test]
fn mcp_does_not_retry_read_parse_errors() {
    let (addr, server) = spawn_scripted_server(|listener| {
        let (mut stream, _) = listener.accept().expect("accept parse-error connection");
        expect_hello(&mut stream);
        let request = read_request(&mut stream);
        assert!(matches!(request, Request::ListAgents));
        write_raw_frame(&mut stream, b"not json");
        drop(stream);
        drop(listener);
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "list_agents", json!({})));
    let failure = failed_tool_result(&response);
    assert_eq!(failure["code"], "internal");
    server.join().expect("parse-error server");
}

#[test]
fn mcp_send_never_retries_after_transport_loss() {
    let (addr, server) = spawn_scripted_server(|listener| {
        let (mut stream, _) = listener.accept().expect("accept send connection");
        expect_hello(&mut stream);
        let request = read_request(&mut stream);
        assert!(matches!(request, Request::SendMessage { .. }));
        drop(stream);

        assert!(
            accept_within(&listener, Duration::from_millis(200)).is_none(),
            "a send must never be retried"
        );
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(
        1,
        "send_message",
        json!({
            "to": "agent-review@host-a",
            "subject": "Parser issue",
            "message": "The daemon connection closed after the request."
        }),
    ));
    let failure = failed_tool_result(&response);
    assert_eq!(failure["code"], "unknown_outcome");
    assert_eq!(
        failure["message"],
        "connection lost; the message may or may not have been accepted"
    );
    server.join().expect("send retry server");
}

#[test]
fn mcp_retries_message_status_once_after_transport_io() {
    let (addr, server) = spawn_scripted_server(|listener| {
        let (mut first, _) = listener.accept().expect("accept first status connection");
        expect_hello(&mut first);
        assert_eq!(
            read_request(&mut first),
            Request::MessageStatus { id: "m_1".into() }
        );
        drop(first);

        let (mut second, _) = listener.accept().expect("accept retried status connection");
        expect_hello(&mut second);
        assert_eq!(
            read_request(&mut second),
            Request::MessageStatus { id: "m_1".into() }
        );
        write_response(
            &mut second,
            &Response::Status {
                message: MessageInfo {
                    id: "m_1".into(),
                    from: "agent-plan@host-a".into(),
                    to: "agent-review@host-a".into(),
                    subject: "Retry check".into(),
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
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "message_status", json!({"id": "m_1"})));
    let payload = tool_result(&response);
    assert_eq!(payload["id"], "m_1");
    assert_eq!(payload["state"], "submitted");
    server.join().expect("status retry server");
}

#[test]
fn mcp_gives_up_after_one_retry_of_a_read() {
    let (addr, server) = spawn_scripted_server(|listener| {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept read connection");
            expect_hello(&mut stream);
            assert!(matches!(read_request(&mut stream), Request::ListAgents));
            drop(stream);
        }
        assert!(
            accept_within(&listener, Duration::from_millis(200)).is_none(),
            "read must not retry more than once"
        );
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "list_agents", json!({})));
    assert_eq!(failed_tool_result(&response)["code"], "daemon_unreachable");
    server.join().expect("single retry server");
}

#[test]
fn mcp_reconnects_after_an_unparseable_daemon_reply() {
    let (second_tx, second_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut first, _) = listener.accept().expect("accept first connection");
        expect_hello(&mut first);
        assert!(matches!(read_request(&mut first), Request::ListAgents));
        write_raw_frame(&mut first, b"not json");

        if let Some(mut second) = accept_within(&listener, Duration::from_secs(30)) {
            let _ = second_tx.send(());
            expect_hello(&mut second);
            assert!(matches!(read_request(&mut second), Request::ListAgents));
            write_response(
                &mut second,
                &Response::Agents {
                    agents: Vec::new(),
                    owner: None,
                },
            );
        }
        // Keep the first stream open until done_rx: dropping it would let the not-cleared mutant see an I/O error, retry, and survive.
        let _ = done_rx.recv_timeout(Duration::from_secs(30));
        drop(first);
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let first = mcp.send(call_tool(1, "list_agents", json!({})));
    assert_eq!(failed_tool_result(&first)["code"], "internal");

    let second = mcp.send(call_tool(2, "list_agents", json!({})));
    second_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("second call must open a new connection");
    assert_eq!(tool_result(&second), json!({"agents": []}));
    drop(done_tx);
    server.join().expect("reconnect server");
}

#[test]
fn mcp_reports_unreachable_when_the_retry_cannot_reconnect() {
    let (addr, server) = spawn_scripted_server(|listener| {
        let (mut first, _) = listener.accept().expect("accept initial connection");
        expect_hello(&mut first);
        assert!(matches!(read_request(&mut first), Request::ListAgents));
        drop(listener);
        drop(first);
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(call_tool(1, "list_agents", json!({})));
    assert_eq!(failed_tool_result(&response)["code"], "daemon_unreachable");
    server.join().expect("closed listener server");
}
