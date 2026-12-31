use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, ExitStatus};

use super::*;

struct ChildGuard {
    child: Child,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

async fn wait_for_exit(process: &mut BridgeProcess) -> ExitStatus {
    tokio::time::timeout(Duration::from_secs(30), process.exit())
        .await
        .expect("bridge should exit within 30 seconds")
}

fn take_stderr(child: &mut Child) -> String {
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("bridge stderr")
        .read_to_string(&mut stderr)
        .expect("read bridge stderr");
    stderr
}

async fn assert_nonzero_stderr(process: &mut BridgeProcess, expected: &str) {
    let status = wait_for_exit(process).await;
    assert!(!status.success(), "expected non-zero exit, got {status}");
    let stderr = take_stderr(&mut process.child);
    assert!(
        stderr.contains(expected),
        "expected stderr to contain {expected:?}, got:\n{stderr}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_invalid_extension_line_exits_nonzero_and_says_so() {
    let case = Case::start().await;
    let mut process = BridgeProcess::spawn(&case);
    process.ready().await;
    process.send_raw(b"not-json\n");
    assert_nonzero_stderr(&mut process, "invalid bridge line").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_mcp_line_without_a_request_is_invalid() {
    let case = Case::start().await;
    let mut process = BridgeProcess::spawn(&case);
    process.ready().await;
    process.send(json!({"type":"mcp"}));
    assert_nonzero_stderr(&mut process, "invalid bridge line").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_mcp_request_that_grows_past_the_frame_limit_when_reserialised_is_rejected() {
    let case = Case::start().await;
    let mut process = BridgeProcess::spawn(&case);
    process.ready().await;

    // Each `1E2` (3 bytes + comma = 4 bytes) re-serialises as `100.0` (5 bytes + comma = 6 bytes).
    let count = (MAX_FRAME_LEN / 5) + 1;
    let mut line = String::from("{\"type\":\"mcp\",\"request\":[");
    for i in 0..count {
        if i > 0 {
            line.push(',');
        }
        line.push_str("1E2");
    }
    line.push_str("]}\n");
    assert!(
        line.len() - 1 <= MAX_FRAME_LEN,
        "input line {} exceeds MAX_FRAME_LEN {}",
        line.len() - 1,
        MAX_FRAME_LEN
    );

    process.send_raw(line.as_bytes());
    assert_nonzero_stderr(&mut process, "frame exceeds maximum length").await;
}

async fn assert_refused(mut process: BridgeProcess, reason: &str) {
    let frame = tokio::time::timeout(Duration::from_secs(30), process.read())
        .await
        .expect("refused frame within 30 seconds");
    assert_eq!(frame, json!({"type":"refused","reason":reason}));
    assert_eq!(wait_for_exit(&mut process).await.code(), Some(0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_bridge_process_is_refused_and_exits_zero() {
    let case = Case::start().await;
    let _first = case.attach().await;

    assert_refused(
        BridgeProcess::spawn(&case),
        "a bridge is already attached to this session",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bridge_for_a_non_omp_session_is_refused_and_exits_zero() {
    let case = Case::start().await;
    assert_refused(
        BridgeProcess::spawn_as(&case, &case.sender_token),
        "session is not an omp session",
    )
    .await;
}

fn wait_child_exit(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().expect("poll bridge exit") {
            return status;
        }
        assert!(Instant::now() < deadline, "bridge did not exit within 30s");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn read_daemon_request(stream: &mut TcpStream) -> Request {
    let mut header = [0; 4];
    stream
        .read_exact(&mut header)
        .expect("read daemon frame header");
    let length = u32::from_be_bytes(header) as usize;
    let mut payload = vec![0; length];
    stream
        .read_exact(&mut payload)
        .expect("read daemon frame body");
    serde_json::from_slice(&payload).expect("decode daemon request")
}

fn write_daemon_response(stream: &mut TcpStream, response: &Response) {
    let payload = serde_json::to_vec(response).expect("encode daemon response");
    let frame = a2amx::wire::encode_frame(&payload).expect("frame daemon response");
    stream.write_all(&frame).expect("write daemon response");
    stream.flush().expect("flush daemon response");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_stdout_ends_the_bridge_with_a_worker_error() {
    let case = Case::start().await;
    let mut guard = ChildGuard {
        child: bridge_command(case.addr, &case.recipient_token)
            .spawn()
            .expect("spawn omp-bridge"),
    };
    drop(guard.child.stdout.take());
    let mut stdin = guard.child.stdin.take().expect("bridge stdin");
    writeln!(
        stdin,
        "{}",
        json!({"type":"hello","protocol":1,"omp_version":"18.4.5","missing":[]})
    )
    .expect("write hello");
    stdin.flush().expect("flush hello");

    // Keep stdin open until the bridge has exited: an early end of input would stop the relay
    // with Ok(()) before the writer's error is seen.
    let status = wait_child_exit(&mut guard.child);
    drop(stdin);
    assert!(!status.success(), "expected non-zero exit, got {status}");

    let stderr = take_stderr(&mut guard.child);
    assert!(
        stderr.contains("bridge worker: "),
        "expected stderr to contain \"bridge worker: \", got:\n{stderr}"
    );
}

#[test]
fn a_clean_close_of_the_daemon_link_ends_the_bridge_with_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind scripted daemon");
    let addr = listener.local_addr().expect("scripted daemon address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept bridge");
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .expect("set read timeout");
        assert!(matches!(
            read_daemon_request(&mut stream),
            Request::Hello { .. }
        ));
        write_daemon_response(&mut stream, &Response::Ok);
        assert!(matches!(
            read_daemon_request(&mut stream),
            Request::BridgeAttach
        ));
        write_daemon_response(&mut stream, &Response::Attached);
        let _ = stream.shutdown(Shutdown::Write);
    });

    let token = "a".repeat(64);
    let mut guard = ChildGuard {
        child: bridge_command(addr, &token)
            .spawn()
            .expect("spawn omp-bridge"),
    };
    let status = wait_child_exit(&mut guard.child);
    server.join().expect("scripted daemon thread");
    assert!(!status.success(), "expected non-zero exit, got {status}");

    let stderr = take_stderr(&mut guard.child);
    assert!(
        stderr.contains("daemon bridge connection closed"),
        "expected stderr to contain \"daemon bridge connection closed\", got:\n{stderr}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_mcp_response_over_the_frame_limit_stops_the_bridge() {
    let case = Case::start().await;
    let mut process = BridgeProcess::spawn(&case);
    process.ready().await;

    let id = "x".repeat(MAX_FRAME_LEN - 200);
    let line = json!({
        "type": "mcp",
        "request": {
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/list"
        }
    });
    let encoded = serde_json::to_vec(&line).expect("serialize mcp request");
    assert!(
        encoded.len() <= MAX_FRAME_LEN,
        "encoded request {} exceeds MAX_FRAME_LEN {}",
        encoded.len(),
        MAX_FRAME_LEN
    );

    process.send(line);
    assert_nonzero_stderr(
        &mut process,
        "bridge worker: MCP response exceeds maximum length",
    )
    .await;
}
