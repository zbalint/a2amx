use super::*;

#[test]
fn mcp_dead_daemon_is_a_tool_failure_and_stdout_stays_json() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("dead-daemon listener");
    let addr = listener.local_addr().expect("dead-daemon address");
    drop(listener);

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(json!({
        "jsonrpc":"2.0", "id":1, "method":"tools/call",
        "params":{"name":"list_agents","arguments":{}}
    }));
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
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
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
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
    let failure = failed_tool_result(&response);
    assert_eq!(failure["code"], "internal");
    server.join().expect("parse-error server");
}

#[test]
fn mcp_send_never_retries_after_transport_loss() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("send daemon listener");
    let addr = listener.local_addr().expect("send daemon address");
    listener
        .set_nonblocking(true)
        .expect("set send listener mode");
    let (stop_sender, stop_receiver) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::yield_now();
                }
                Err(_) => panic!("accept send connection"),
            }
        };
        expect_hello(&mut stream);
        let request = read_request(&mut stream);
        assert!(matches!(request, Request::SendMessage { .. }));
        drop(stream);

        loop {
            match listener.accept() {
                Ok((mut retry, _)) => {
                    expect_hello(&mut retry);
                    let request = read_request(&mut retry);
                    assert!(matches!(request, Request::SendMessage { .. }));
                    write_response(
                        &mut retry,
                        &Response::Accepted {
                            id: "m_retry".to_owned(),
                            recipient_hold: None,
                            recipient_quota: None,
                            owner_present: None,
                        },
                    );
                    return;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    match stop_receiver.try_recv() {
                        Ok(()) | Err(TryRecvError::Disconnected) => return,
                        Err(TryRecvError::Empty) => thread::yield_now(),
                    }
                }
                Err(_) => return,
            }
        }
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "send_message",
            "arguments": {
                "to": "agent-review@host-a",
                "subject": "Parser issue",
                "message": "The daemon connection closed after the request."
            }
        }
    }));
    let _ = stop_sender.send(());
    server.join().expect("send retry server");
    let failure = failed_tool_result(&response);
    assert_eq!(failure["code"], "unknown_outcome");
    assert_eq!(
        failure["message"],
        "connection lost; the message may or may not have been accepted"
    );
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
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "message_status", "arguments": {"id": "m_1"}}
    }));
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
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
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

        if let Some(mut second) = accept_within(&listener, Duration::from_secs(5)) {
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
        let _ = done_rx.recv_timeout(Duration::from_secs(5));
        drop(first);
    });

    let mut mcp = McpProcess::spawn(addr, &"a".repeat(64));
    let first = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
    assert_eq!(failed_tool_result(&first)["code"], "internal");

    let second = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
    second_rx
        .recv_timeout(Duration::from_secs(5))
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
    let response = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": "list_agents", "arguments": {}}
    }));
    assert_eq!(failed_tool_result(&response)["code"], "daemon_unreachable");
    server.join().expect("closed listener server");
}
