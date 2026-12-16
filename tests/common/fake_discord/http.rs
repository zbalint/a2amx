#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]

use a2amx::discord::{Discord, DiscordConfig};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
pub struct HttpReply {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
    pub silent: bool,
}

impl HttpReply {
    pub fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            body: body.to_string(),
            headers: Vec::new(),
            silent: false,
        }
    }

    pub fn text(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
            headers: Vec::new(),
            silent: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

pub struct HttpFake {
    pub base: String,
    pub requests: Arc<Mutex<Vec<HttpRequest>>>,
    stop: Option<std_mpsc::Sender<()>>,
    join: Option<thread::JoinHandle<()>>,
}

impl Drop for HttpFake {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(super) fn serve_until_stopped(
    listener: TcpListener,
    stop: std_mpsc::Receiver<()>,
    mut serve: impl FnMut(TcpStream),
) {
    loop {
        if stop.try_recv().is_ok() {
            break;
        }
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => break,
        };
        serve(stream);
    }
}

pub(super) fn write_reply(stream: &mut TcpStream, reply: &HttpReply) {
    let mut response = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        reply.status,
        if reply.status == 429 {
            "Too Many Requests"
        } else {
            "OK"
        },
        reply.body.len()
    );
    for (key, value) in &reply.headers {
        response.push_str(&format!("{key}: {value}\r\n"));
    }
    response.push_str("\r\n");
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.write_all(reply.body.as_bytes());
    let _ = stream.shutdown(Shutdown::Both);
}

pub fn http_fake(replies: Vec<HttpReply>) -> HttpFake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let records = Arc::clone(&requests);
    let (stop, stop_rx) = std_mpsc::channel();
    let join = thread::spawn(move || {
        let mut index = 0;
        serve_until_stopped(listener, stop_rx, |mut stream| {
            let request = read_http_request(&mut stream);
            if let Some(request) = request {
                records.lock().unwrap().push(request);
            }
            let reply = replies
                .get(index)
                .cloned()
                .unwrap_or_else(|| HttpReply::json(200, Value::Null));
            index += 1;
            if reply.silent {
                thread::sleep(Duration::from_secs(2));
                let _ = stream.shutdown(Shutdown::Both);
                return;
            }
            write_reply(&mut stream, &reply);
        });
    });
    HttpFake {
        base,
        requests,
        stop: Some(stop),
        join: Some(join),
    }
}

struct RequestHead {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    content_length: usize,
}

fn read_head(stream: &mut TcpStream) -> Option<(Vec<u8>, usize)> {
    let mut bytes = Vec::new();
    loop {
        let mut chunk = [0_u8; 4096];
        let count = stream.read(&mut chunk).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(position) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            return Some((bytes, position + 4));
        }
        if bytes.len() > 64 * 1024 {
            return None;
        }
    }
}

fn parse_head(head: &str) -> Option<RequestHead> {
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split_whitespace();
    let method = request_line.next()?.to_owned();
    let path = request_line.next()?.to_owned();
    let mut headers = HashMap::new();
    let mut content_length = 0;
    for line in lines.filter(|line| !line.is_empty()) {
        let (key, value) = line.split_once(':')?;
        let value = value.trim().to_owned();
        if key.eq_ignore_ascii_case("content-length") {
            content_length = value.parse().ok()?;
        }
        headers.insert(key.to_ascii_lowercase(), value);
    }
    Some(RequestHead {
        method,
        path,
        headers,
        content_length,
    })
}

fn read_body(
    stream: &mut TcpStream,
    mut bytes: Vec<u8>,
    head_end: usize,
    content_length: usize,
) -> Option<String> {
    while bytes.len() < head_end + content_length {
        let mut chunk = [0_u8; 4096];
        let count = stream.read(&mut chunk).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    String::from_utf8(bytes[head_end..head_end + content_length].to_vec()).ok()
}

pub fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    let (bytes, head_end) = read_head(stream)?;
    let head = std::str::from_utf8(&bytes[..head_end]).ok()?;
    let parsed = parse_head(head)?;
    let body = read_body(stream, bytes, head_end, parsed.content_length)?;
    Some(HttpRequest {
        method: parsed.method,
        path: parsed.path,
        headers: parsed.headers,
        body,
    })
}

pub fn discord_for_http(fake: &HttpFake) -> Discord {
    let mut config = DiscordConfig::new("test-token".into(), "123".into());
    config.api_base = fake.base.clone();
    config.request_timeout = Duration::from_secs(1);
    Discord::new(config)
}
