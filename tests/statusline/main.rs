#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

mod cli_modes;
mod composed_command;
mod daemon_reports;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use a2amx::wire::{Request, Response};
use serde_json::json;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn recv_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut header = [0; 4];
    stream.read_exact(&mut header).unwrap();
    let length = u32::from_be_bytes(header) as usize;
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).unwrap();
    payload
}

fn send_frame(stream: &mut TcpStream, payload: &[u8]) {
    let frame = a2amx::wire::encode_frame(payload).unwrap();
    stream.write_all(&frame).unwrap();
}

fn payload(reset: u64) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "rate_limits": {
            "five_hour": {"used_percentage": 23, "resets_at": reset},
            "seven_day": {"used_percentage": 41, "resets_at": reset}
        }
    }))
    .unwrap()
}

fn sized_payload(size: usize, reset: u64) -> Vec<u8> {
    let rate_limits = serde_json::to_vec(&json!({
        "rate_limits": {
            "five_hour": {"used_percentage": 23, "resets_at": reset},
            "seven_day": {"used_percentage": 41, "resets_at": reset}
        }
    }))
    .unwrap();
    let prefix_len = rate_limits.len() - 1 + b",\"padding\":\"".len();
    let suffix_len = b"\"}".len();
    assert!(size >= prefix_len + suffix_len);
    let mut input = rate_limits[..rate_limits.len() - 1].to_vec();
    input.extend_from_slice(b",\"padding\":\"");
    input.extend(std::iter::repeat_n(b'x', size - prefix_len - suffix_len));
    input.extend_from_slice(b"\"}");
    input
}

fn spawn_quota_report_server() -> (
    SocketAddr,
    std::sync::mpsc::Receiver<Instant>,
    std::thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (report_tx, report_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let hello: Request = serde_json::from_slice(&recv_frame(&mut stream)).unwrap();
        assert!(matches!(hello, Request::Hello { .. }));
        send_frame(&mut stream, &serde_json::to_vec(&Response::Ok).unwrap());
        let report: Request = serde_json::from_slice(&recv_frame(&mut stream)).unwrap();
        assert!(matches!(report, Request::ReportQuota { .. }));
        report_tx.send(Instant::now()).unwrap();
        send_frame(&mut stream, &serde_json::to_vec(&Response::Ok).unwrap());
    });
    (address, report_rx, server)
}

fn read_first_stdout_byte(
    mut child: std::process::Child,
    input: &[u8],
) -> (std::process::ExitStatus, Instant, Vec<u8>) {
    child.stdin.take().unwrap().write_all(input).unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let stdout_thread = std::thread::spawn(move || {
        let mut first = [0; 1];
        stdout.read_exact(&mut first).unwrap();
        let first_byte = Instant::now();
        let mut output = first.to_vec();
        stdout.read_to_end(&mut output).unwrap();
        (first_byte, output)
    });
    let status = child.wait().unwrap();
    let (first_output, output) = stdout_thread.join().unwrap();
    (status, first_output, output)
}
