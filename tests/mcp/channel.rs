use super::*;
use a2amx::wire::BridgeDown;

#[test]
fn the_clients_version_reaches_the_channel_hello() {
    let (tx, rx) = mpsc::channel();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut stream, _) = listener.accept().expect("accept channel connection");
        if let BridgeUp::Hello { omp_version, .. } = expect_bridge_hello(&mut stream) {
            let _ = tx.send(omp_version);
        }
    });

    let mut mcp = McpProcess::spawn_with(&["--channel"], Some((addr, &"a".repeat(64))));
    let init = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "clientInfo": {"name": "claude-code", "version": "2.1.288"}
        }
    }));
    assert_eq!(init["id"], 1);
    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let version = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("channel hello with client version");
    assert_eq!(version, "claude-code 2.1.288");
    server.join().expect("channel version server");
}

#[test]
fn the_channel_starts_once() {
    let (tx, rx) = mpsc::channel();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut stream, _) = listener.accept().expect("accept single channel connection");
        let _ = expect_bridge_hello(&mut stream);
        let _ = tx.send(());
        assert!(
            accept_within(&listener, Duration::from_millis(300)).is_none(),
            "channel task must start only once"
        );
    });

    let mut mcp = McpProcess::spawn_with(&["--channel"], Some((addr, &"a".repeat(64))));
    mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}
    }));
    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    rx.recv_timeout(Duration::from_secs(30))
        .expect("initial channel start");

    let ping = mcp.send(json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}));
    assert_eq!(ping["id"], 2);
    server.join().expect("single channel server");
}

#[test]
fn an_optional_channel_server_without_environment_stays_inert() {
    let mut mcp = McpProcess::spawn_with(&["--optional", "--channel"], None);
    let init = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}
    }));
    assert!(init["error"].is_null());
    assert_eq!(init["result"]["capabilities"]["tools"], json!({}));
    assert!(init["result"]["capabilities"]["experimental"].is_null());
}

fn saw_bridge_ack(stream: &mut TcpStream) -> bool {
    let mut header = [0; 4];
    while stream.read_exact(&mut header).is_ok() {
        let len = u32::from_be_bytes(header) as usize;
        let mut body = vec![0; len];
        if stream.read_exact(&mut body).is_err() {
            break;
        }
        if let Ok(BridgeUp::Ack { .. }) = serde_json::from_slice::<BridgeUp>(&body) {
            return true;
        }
    }
    false
}

fn wait_for_exit(child: &mut Child, timeout: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("poll mcp exit") {
            return status;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("mcp did not exit within {timeout:?}");
}

#[test]
fn a_channel_delivery_that_cannot_be_written_stops_the_server_with_an_error() {
    let (ack_tx, ack_rx) = mpsc::channel();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut stream, _) = listener.accept().expect("accept delivery connection");
        let _ = expect_bridge_hello(&mut stream);
        let _state: BridgeUp = serde_json::from_slice(&read_frame(&mut stream)).expect("state");
        let payload = serde_json::to_vec(&BridgeDown::Deliver {
            id: "d_1".into(),
            envelope: "hello".into(),
        })
        .expect("encode deliver");
        write_raw_frame(&mut stream, &payload);
        let _ = ack_tx.send(saw_bridge_ack(&mut stream));
    });

    let mut mcp = McpProcess::spawn_with(&["--channel"], Some((addr, &"a".repeat(64))));
    let init = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}
    }));
    assert_eq!(init["id"], 1);
    mcp.stdout = None;
    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let status = wait_for_exit(&mut mcp.child, Duration::from_secs(30));
    assert!(!status.success(), "expected non-zero exit, got {status:?}");
    mcp.close_stdin();
    assert!(
        !ack_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("daemon saw delivery outcome"),
        "daemon must not receive BridgeUp::Ack on failed stdout write"
    );
    server.join().expect("delivery failure server");
}

fn read_ack_within(stream: &mut TcpStream, timeout: Duration) -> Option<String> {
    stream
        .set_read_timeout(Some(timeout))
        .expect("set stream read timeout");
    let mut header = [0; 4];
    loop {
        match stream.read_exact(&mut header) {
            Ok(()) => {
                let len = u32::from_be_bytes(header) as usize;
                let mut body = vec![0; len];
                stream.read_exact(&mut body).expect("read bridge body");
                if let Ok(BridgeUp::Ack { id }) = serde_json::from_slice::<BridgeUp>(&body) {
                    return Some(id);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return None;
            }
            Err(error) => panic!("read bridge frame: {error}"),
        }
    }
}

#[test]
fn a_delivery_is_not_acknowledged_until_it_is_written() {
    let (early_tx, early_rx) = mpsc::channel();
    let (ack_tx, ack_rx) = mpsc::channel();
    let (addr, server) = spawn_scripted_server(move |listener| {
        let (mut stream, _) = listener.accept().expect("accept blocked-write connection");
        let _ = expect_bridge_hello(&mut stream);
        let _state: BridgeUp = serde_json::from_slice(&read_frame(&mut stream)).expect("state");
        // Linux pipe default is 64 KiB; the stdout write blocks until the test drains.
        // On a platform with a larger pipe, the early no-Ack check would pass vacuously for the R3 mutant.
        let payload = serde_json::to_vec(&BridgeDown::Deliver {
            id: "d_pipe".into(),
            envelope: "x".repeat(256 * 1024),
        })
        .expect("encode large deliver");
        write_raw_frame(&mut stream, &payload);

        let early_ack = read_ack_within(&mut stream, Duration::from_secs(2));
        let early_none = early_ack.is_none();
        let _ = early_tx.send(early_ack);
        if early_none {
            let late_ack = read_ack_within(&mut stream, Duration::from_secs(30));
            let _ = ack_tx.send(late_ack);
        }
    });

    let mut mcp = McpProcess::spawn_with(&["--channel"], Some((addr, &"a".repeat(64))));
    let init = mcp.send(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}
    }));
    assert_eq!(init["id"], 1);
    mcp.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let early_ack = early_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("early ack check");
    assert!(
        early_ack.is_none(),
        "daemon received BridgeUp::Ack before stdout was drained: {early_ack:?}"
    );

    let delivery = mcp.read();
    assert_eq!(delivery["method"], "notifications/claude/channel");

    let late_ack = ack_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("ack after stdout drain");
    assert_eq!(late_ack.as_deref(), Some("d_pipe"));

    mcp.close_stdin();
    let status = wait_for_exit(&mut mcp.child, Duration::from_secs(30));
    assert!(status.success(), "expected clean exit, got {status:?}");
    server.join().expect("blocked-write server");
}
