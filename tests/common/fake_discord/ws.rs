#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]

use a2amx::discord::{Discord, DiscordConfig, Token};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpListener as TokioTcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

pub struct WsFake {
    pub url: String,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for WsFake {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn ws_fake<F, Fut>(connections: usize, handler: F) -> WsFake
where
    F: Fn(usize, WebSocketStream<tokio::net::TcpStream>) -> Fut + Send + Sync + Clone + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let listener = TokioTcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("ws://{addr}");
    let task = tokio::spawn(async move {
        for index in 0..connections {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let Ok(socket) = accept_async(stream).await else {
                return;
            };
            let handler = handler.clone();
            tokio::spawn(async move {
                handler(index, socket).await;
            });
        }
    });
    WsFake { url, task }
}

pub async fn send_json<S>(socket: &mut WebSocketStream<S>, value: Value)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

pub async fn next_json<S>(socket: &mut WebSocketStream<S>) -> Option<Value>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    while let Some(message) = socket.next().await {
        match message.ok()? {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Close(_) => return None,
            _ => {}
        }
    }
    None
}

pub async fn next_close_code<S>(socket: &mut WebSocketStream<S>) -> Option<u16>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    while let Some(message) = socket.next().await {
        if let Message::Close(frame) = message.ok()? {
            return frame.map(|close| u16::from(close.code));
        }
    }
    None
}

pub async fn next_raw_frame<S>(socket: &mut WebSocketStream<S>) -> Option<Message>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    socket.next().await?.ok()
}

pub fn ws_config(url: &str, guild: &str) -> DiscordConfig {
    let mut config = DiscordConfig::new(Token::new("bot-token".into()), guild.into());
    config.gateway_url = url.into();
    config.reconnect_base = Duration::from_millis(1);
    config.identify_gap = Duration::from_millis(1);
    config.stable_after = Duration::from_secs(30);
    config
}

pub fn discord_for_ws(url: &str, guild: &str) -> Discord {
    Discord::new(ws_config(url, guild))
}

pub async fn hello<S>(socket: &mut WebSocketStream<S>, interval: u64)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    send_json(socket, json!({"op":10,"d":{"heartbeat_interval":interval}})).await;
}
