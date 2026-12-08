//! Call `validate_message` before rendering untrusted content: envelope rendering
//! preserves the body rather than silently sanitizing or truncating it.
//! Envelope rendering and validation live in the `envelope` and `validation` submodules.

use std::fmt;
use std::time::Duration;

use anyhow::bail;
use serde::{Deserialize, Serialize};
pub const MAX_SUBJECT_BYTES: usize = 200;
pub const SYSTEM_SENDER: &str = "a2amx-daemon";
pub const SYSTEM_SESSION: &str = "daemon";
pub const HUMAN_SESSION: &str = "human:owner";
pub const BOT_SESSION_PREFIX: &str = "bot:";
pub const HUMAN_SUBJECT: &str = "remote message";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Agent,
    Human,
    Bot,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    ToAgent,
    ToHuman,
}

pub fn origin_of(sender_session: &str) -> Origin {
    if sender_session == HUMAN_SESSION {
        Origin::Human
    } else if sender_session == SYSTEM_SESSION {
        Origin::System
    } else if sender_session.starts_with(BOT_SESSION_PREFIX) {
        Origin::Bot
    } else {
        Origin::Agent
    }
}

pub fn is_remote_sender(sender_session: &str) -> bool {
    sender_session == HUMAN_SESSION || sender_session.starts_with(BOT_SESSION_PREFIX)
}

pub const HEARTBEAT_SUBJECT: &str = "heartbeat";
pub const ACTIVITY_SUBJECT: &str = "activity";
pub const PRESENCE_SUBJECT: &str = "owner away";
pub const OWNER_AWAY_BODY: &str = "The owner is away from the computer. You may message them with send_message(to=\"human:owner\").";
pub const MAX_MESSAGE_BYTES: usize = 32 * 1024;
pub const MAX_HUMAN_BODY_BYTES: usize = 8000;
pub const HEARTBEAT_MAX: Duration = Duration::from_secs(24 * 60 * 60);
pub const LEASE_MAX: Duration = Duration::from_secs(24 * 60 * 60);
pub const CODE_TTL: Duration = Duration::from_secs(10 * 60);
pub const MAX_WRONG_CODES: u32 = 5;
// shortcut: delivery uses one fixed 400 ms paste gap; the threshold was not bisected below 300 ms.
pub const PASTE_GAP: Duration = Duration::from_millis(400);
pub const COOLDOWN: Duration = Duration::from_secs(1);
pub const MAX_CORRUPTED_SUBMISSIONS: u32 = 3;
pub const MAX_MESSAGE_REJECTIONS: u32 = 2;
pub const UNMATCHABLE_SUBMISSION_REASON: &str = "A2AMX blocked this prompt because it did not match the message it delivered. The message will not be retried.";
pub const MAX_RESTORE_BYTES: usize = 64 * 1024;
pub const CORRUPTED_SUBMISSION_REASON: &str = "A2AMX blocked this prompt because it mixed your text with a peer message. The message will be delivered again.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteMode {
    Send,
    Both,
}

impl RemoteMode {
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        match value {
            "send" => Ok(Self::Send),
            "both" => Ok(Self::Both),
            _ => bail!("invalid remote mode {value:?}: expected send or both"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamScope {
    pub name: String,
    pub private: bool,
    pub allow: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct Party<'a> {
    pub name: Option<&'a str>,
    pub team: Option<&'a TeamScope>,
}

pub fn display_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds >= 60 * 60 {
        format!("{}h", seconds / (60 * 60))
    } else if seconds >= 60 {
        format!("{}m", seconds / 60)
    } else {
        format!("{}s", seconds.max(1))
    }
}

pub fn hold_explanation(reason: &str) -> Option<&'static str> {
    match reason {
        "deliver_hold" => Some(
            "The recipient session only holds messages; a person must deliver by hand or restart it with automatic delivery.",
        ),
        "unsubmitted_envelope" => {
            Some("A message was pasted into the recipient's prompt box and not submitted yet.")
        }
        "corrupted_submissions" => Some(
            "Three submissions in a row were blocked. A person must release the recipient session (prefix, then r).",
        ),
        "human_draft" => Some(
            "A person typed in the recipient session. Delivery resumes when they submit or release it (prefix, then r).",
        ),
        "queued" => Some("An earlier message to this recipient is still open."),
        "not_ready" => {
            Some("The recipient's prompt box is not ready, for example a dialog is open.")
        }
        "cooldown" => Some("A message was submitted less than a second ago."),
        "channel_down" => Some(
            "The recipient's A2AMX extension is not connected; the message waits until it connects.",
        ),
        "channel_refused" => Some(
            "The recipient's A2AMX extension refused to connect (a version mismatch or an OMP feature it needs is missing); a person must update A2AMX or OMP.",
        ),
        "draft_present" => Some(
            "A person has unsent text in the recipient's prompt box; delivery resumes when it is sent or cleared.",
        ),
        "app_server_down" => Some(
            "The recipient's Codex app-server is not reachable; the message waits until it is.",
        ),
        "no_thread" => Some(
            "The recipient's Codex has no conversation loaded yet, for example while it shows a startup dialog; the message waits until it does.",
        ),
        "waiting_on_approval" => Some(
            "The recipient's Codex is waiting for a person to answer an approval or question dialog.",
        ),
        "thread_error" => Some("The recipient's Codex conversation is in an error state."),
        "in_flight" => Some(
            "An earlier message is queued in the recipient and has not entered its conversation yet.",
        ),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_pending_per_recipient: u32,
    pub rate_per_minute: u32,
    pub human_inbound_per_minute: u32,
    pub human_outbound_per_minute: u32,
    pub bot_inbound_per_minute: u32,
    pub bot_inbound_per_hour: u32,
    pub max_stored_messages: u32,
    pub retention_secs: u64,
    pub lease_secs: u64,
    pub code_secs: u64,
    pub away_secs: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_pending_per_recipient: 50,
            rate_per_minute: 20,
            human_inbound_per_minute: 20,
            human_outbound_per_minute: 30,
            bot_inbound_per_minute: 6,
            bot_inbound_per_hour: 60,
            max_stored_messages: 10_000,
            retention_secs: 7 * 24 * 3600,
            lease_secs: LEASE_MAX.as_secs(),
            code_secs: CODE_TTL.as_secs(),
            away_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    away_secs: u64,
    interactive: u32,
    last_interactive: Option<std::time::Instant>,
    last_announced: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceCause {
    Attached,
    Grace,
}

impl Presence {
    pub fn new(away_secs: u64) -> Self {
        Self {
            away_secs,
            interactive: 0,
            last_interactive: None,
            last_announced: false,
        }
    }

    pub fn attach_started(&mut self, _now: std::time::Instant, viewer: bool) {
        if !viewer {
            self.interactive += 1;
        }
    }

    pub fn mode_changed(&mut self, now: std::time::Instant, viewer: bool) {
        if viewer {
            if self.interactive > 0 {
                self.interactive -= 1;
                if self.interactive == 0 {
                    self.last_interactive = Some(now);
                }
            }
        } else {
            self.interactive += 1;
        }
    }

    pub fn attach_ended(&mut self, now: std::time::Instant, was_viewer: bool) {
        if !was_viewer && self.interactive > 0 {
            self.interactive -= 1;
            if self.interactive == 0 {
                self.last_interactive = Some(now);
            }
        }
    }

    pub fn cause(&self, now: std::time::Instant) -> Option<PresenceCause> {
        if self.interactive > 0 {
            Some(PresenceCause::Attached)
        } else if self
            .last_interactive
            .is_some_and(|last| now < last + Duration::from_secs(self.away_secs))
        {
            Some(PresenceCause::Grace)
        } else {
            None
        }
    }

    pub fn present(&self, now: std::time::Instant) -> bool {
        self.cause(now).is_some()
    }

    pub fn away_secs(&self) -> u64 {
        self.away_secs
    }

    pub fn poll(&mut self, now: std::time::Instant) -> bool {
        let present = self.present(now);
        let away_transition = self.last_announced && !present;
        self.last_announced = present;
        away_transition
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageState {
    Pending,
    Delivering,
    Submitted,
    Unsubmitted,
    Cancelled,
    Undeliverable,
}

impl MessageState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Delivering => "delivering",
            Self::Submitted => "submitted",
            Self::Unsubmitted => "unsubmitted",
            Self::Cancelled => "cancelled",
            Self::Undeliverable => "undeliverable",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "pending" => Some(Self::Pending),
            "delivering" => Some(Self::Delivering),
            "submitted" => Some(Self::Submitted),
            "unsubmitted" => Some(Self::Unsubmitted),
            "cancelled" => Some(Self::Cancelled),
            "undeliverable" => Some(Self::Undeliverable),
            _ => None,
        }
    }

    pub fn is_open(self) -> bool {
        matches!(self, Self::Pending | Self::Delivering)
    }
}

pub mod code {
    pub const UNKNOWN_RECIPIENT: &str = "unknown_recipient";
    pub const RECIPIENT_EXITED: &str = "recipient_exited";
    pub const TOO_LARGE: &str = "too_large";
    pub const QUEUE_FULL: &str = "queue_full";
    pub const RATE_LIMITED: &str = "rate_limited";
    pub const INVALID_CONTENT: &str = "invalid_content";
    pub const UNKNOWN_MESSAGE: &str = "unknown_message";
    pub const INTERNAL: &str = "internal";
    pub const NOT_PERMITTED: &str = "not_permitted";
    pub const UNKNOWN_SESSION: &str = "unknown_session";
    pub const EXITED: &str = "exited";
    pub const HELD: &str = "held";
    pub const NOT_READY: &str = "not_ready";
    pub const DRAFT_PRESENT: &str = "draft_present";
    pub const BUSY: &str = "busy";
    pub const STEP_TIMEOUT: &str = "step_timeout";
    pub const WRITE_FAILED: &str = "write_failed";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageError {
    pub code: &'static str,
    pub message: String,
}

impl MessageError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for MessageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for MessageError {}

fn is_label_char(ch: char) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'
}

fn valid_dns_label(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    value.len() <= 63 && chars.all(is_label_char)
}

pub fn valid_bot_name(name: &str) -> bool {
    name.len() <= 32 && valid_dns_label(name)
}

pub fn parse_bot_address(to: &str) -> Option<&str> {
    let name = to.strip_prefix(BOT_SESSION_PREFIX)?;
    valid_bot_name(name).then_some(name)
}

fn team_visible(a: Party<'_>, b: Party<'_>) -> bool {
    match (a.team, b.team) {
        (Some(a), Some(b)) if a.name == b.name => true,
        (Some(a), Some(b)) if a.private && b.private => {
            a.allow.iter().any(|name| name == &b.name) && b.allow.iter().any(|name| name == &a.name)
        }
        _ => true,
    }
}

fn agent_visible(a: Party<'_>, b: Party<'_>) -> bool {
    match (a.name, a.team, b.name, b.team) {
        (Some(a_name), Some(a_team), Some(b_name), Some(b_team)) => {
            a_team.agents.iter().any(|name| name == b_name)
                && b_team.agents.iter().any(|name| name == a_name)
        }
        _ => false,
    }
}

/// Visible when both parties share a team, either side is ungrouped/public, or mutual team allow.
/// It is also visible for two named parties when each session-level agents list contains the other.
/// The result is symmetric and requires mutual consent for both allow forms.
pub fn visible(a: Party<'_>, b: Party<'_>) -> bool {
    team_visible(a, b) || agent_visible(a, b)
}

pub fn default_host_name() -> String {
    let Ok(raw) = std::fs::read_to_string("/proc/sys/kernel/hostname") else {
        return "localhost".to_owned();
    };

    let mut normalized = String::new();
    for character in raw.trim().chars().flat_map(char::to_lowercase) {
        normalized.push(if is_label_char(character) {
            character
        } else {
            '-'
        });
    }

    let without_leading_hyphens = normalized.trim_start_matches('-');
    if without_leading_hyphens.is_empty() {
        return "localhost".to_owned();
    }
    let mut host = without_leading_hyphens.to_owned();
    host.truncate(host.len().min(63));
    if host.is_empty() {
        "localhost".to_owned()
    } else {
        host
    }
}

pub fn address(name: Option<&str>, id: &str, host: &str) -> String {
    let local = name.unwrap_or(id);
    let mut result = String::with_capacity(local.len() + host.len() + 1);
    result.push_str(local);
    result.push('@');
    result.push_str(host);
    result
}

pub fn local_part<'a>(to: &'a str, host: &str) -> Option<&'a str> {
    let Some((local, target_host)) = to.rsplit_once('@') else {
        return Some(to);
    };
    (target_host == host).then_some(local)
}

// shortcut: a report split across input frames may hold the session; upgrade only if it proves noisy.
pub fn input_is_typing(bytes: &[u8]) -> bool {
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != 0x1b || bytes.get(index + 1) != Some(&b'[') {
            return true;
        }

        match bytes.get(index + 2) {
            Some(b'I' | b'O') => index += 3,
            Some(b'<') => {
                let Some(end) = crate::mouse::sgr_mouse_report_len(bytes, index) else {
                    return true;
                };
                index = end;
            }
            Some(b'M') if bytes.len().saturating_sub(index) >= 6 => index += 6,
            _ => return true,
        }
    }
    false
}

mod envelope;
mod validation;

pub use envelope::{
    channel_view, envelope_ids, paste_bytes, render_envelope, unwrap_channel, unwrap_pastes,
};
pub use validation::{
    interval_from_seconds, parse_interval, sanitize_draft, validate_host, validate_message,
    validate_name, validate_reset_steps, validate_role,
};
