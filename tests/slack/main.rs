#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use std::time::{Duration, Instant};

use a2amx::gateway::MAX_CHAT_CHARS;
use a2amx::slack::{
    AppToken, BotToken, ChannelProblem, Identity, Slack, SlackConfig, SlackError, valid_channel_id,
    valid_id,
};
use common::fake_discord::{HttpFake, HttpReply, http_fake};
use serde_json::{Value, json};

mod bots;
mod provider;
mod rest;
mod watch;
mod watch_envelopes;

fn channel_entry(id: &str, name: &str, archived: bool, member: bool) -> Value {
    json!({
        "id": id,
        "name": name,
        "is_archived": archived,
        "is_member": member,
    })
}

fn channels_reply(entries: Vec<Value>, next_cursor: Option<&str>) -> HttpReply {
    let mut body = json!({"ok": true, "channels": entries});
    if let Some(cursor) = next_cursor {
        body["response_metadata"] = json!({"next_cursor": cursor});
    }
    HttpReply::json(200, body)
}

fn rate_limited(retry_after: Option<&str>) -> HttpReply {
    HttpReply {
        status: 429,
        body: String::new(),
        headers: retry_after
            .map(|value| vec![("Retry-After".into(), value.into())])
            .unwrap_or_default(),
        silent: false,
    }
}

fn slack_config(fake: &HttpFake) -> SlackConfig {
    let mut config = SlackConfig::new(
        BotToken::new("test-token".into()),
        AppToken::new("xapp-test-token".into()),
        "T12345678".into(),
    );
    config.api_base = fake.base.clone();
    config.request_timeout = Duration::from_secs(1);
    config
}

fn slack_for_http(fake: &HttpFake) -> Slack {
    Slack::new(slack_config(fake))
}

fn decode_form_component(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let raw_bytes = raw.as_bytes();
    let mut index = 0;
    while index < raw_bytes.len() {
        match raw_bytes[index] {
            b'+' => {
                bytes.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < raw_bytes.len() => {
                let hex = std::str::from_utf8(&raw_bytes[index + 1..index + 3]).unwrap();
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                index += 3;
            }
            byte => {
                bytes.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(bytes).unwrap()
}

fn form_fields(body: &str) -> Vec<(String, String)> {
    if body.is_empty() {
        return Vec::new();
    }
    body.split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_form_component(key), decode_form_component(value))
        })
        .collect()
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn single_request_fields(fake: &HttpFake) -> Vec<(String, String)> {
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    form_fields(&requests[0].body)
}
