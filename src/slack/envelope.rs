//! Decoding one Socket Mode `events_api` envelope into a `gateway::Event`, with the message filters.

use serde_json::Value;

use crate::config::AllowedBot;
use crate::gateway::Event;

use super::{valid_channel_id, valid_id};

fn channel_message(value: &Value) -> Option<(&serde_json::Map<String, Value>, &str)> {
    if value.get("type").and_then(Value::as_str) != Some("events_api") {
        return None;
    }
    let event = value.get("payload")?.get("event")?.as_object()?;
    if event.get("type").and_then(Value::as_str) != Some("message") {
        return None;
    }
    if event.contains_key("subtype") {
        return None;
    }
    if let Some(channel_type) = event.get("channel_type")
        && channel_type.as_str() != Some("channel")
    {
        return None;
    }
    let ts_raw = event.get("ts").and_then(Value::as_str)?;
    if let Some(thread_ts) = event.get("thread_ts")
        && thread_ts.as_str() != Some(ts_raw)
    {
        return None;
    }
    Some((event, ts_raw))
}

pub(super) fn decode_envelope(
    value: &Value,
    own_user_id: &str,
    allowed_bots: &[AllowedBot],
) -> Option<Event> {
    let (event, ts_raw) = channel_message(value)?;
    let user = event.get("user").and_then(Value::as_str)?;
    // Own-user check runs first for every event so the gateway cannot answer itself even if listed.
    if !valid_id(user) || user == own_user_id {
        return None;
    }
    let bot = if event.contains_key("bot_id") {
        let entry = allowed_bots.iter().find(|bot| bot.user_id == user)?;
        Some(entry.name.clone())
    } else {
        None
    };
    let channel = event.get("channel").and_then(Value::as_str)?;
    if !valid_channel_id(channel) {
        return None;
    }
    let text = event
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())?;
    let message_id = parse_ts(ts_raw)?;
    if mentions_only_others(text, own_user_id) {
        return None;
    }
    Some(Event {
        channel: channel.to_owned(),
        message_id,
        author: user.to_owned(),
        text: unescape(text),
        bot,
    })
}

fn mentions_only_others(text: &str, own_user_id: &str) -> bool {
    let mut saw_own = false;
    let mut saw_other = false;
    let mut rest = text;
    while let Some(start) = rest.find("<@") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('>') else {
            break;
        };
        let token = &after[..end];
        let id = token.split('|').next().unwrap_or("");
        if !id.is_empty() && !id.chars().any(char::is_whitespace) {
            if id == own_user_id {
                saw_own = true;
            } else {
                saw_other = true;
            }
        }
        rest = &after[end + 1..];
    }
    saw_other && !saw_own
}

fn parse_ts(raw: &str) -> Option<u64> {
    let (secs_str, micros_str) = raw.split_once('.')?;
    let all_digits =
        |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if secs_str.len() > 11 || !all_digits(secs_str) {
        return None;
    }
    if micros_str.len() != 6 || !all_digits(micros_str) {
        return None;
    }
    let secs = secs_str.parse::<u64>().ok()?;
    let micros = micros_str.parse::<u64>().ok()?;
    secs.checked_mul(1_000_000)?.checked_add(micros)
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(stripped) = after.strip_prefix("&lt;") {
            out.push('<');
            rest = stripped;
        } else if let Some(stripped) = after.strip_prefix("&gt;") {
            out.push('>');
            rest = stripped;
        } else if let Some(stripped) = after.strip_prefix("&amp;") {
            out.push('&');
            rest = stripped;
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}
