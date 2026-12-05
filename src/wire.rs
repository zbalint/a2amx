//! Wire format: `u32` big-endian length followed by the payload.
//!
//! The control channel carries JSON. An attach opens a new connection that
//! switches to binary stream frames (server: `Data`, `Exit`; client: `Input`,
//! `Resize`, `Detach`).

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::emulator::Scroll;
use crate::harness::{Deliver, Harness};
use crate::messaging::{RemoteMode, TeamScope};

pub use crate::confine::ConfineRequest;

/// Largest accepted frame payload. Decoding rejects longer frames.
pub const MAX_FRAME_LEN: usize = 1 << 20;

pub const BRIDGE_PROTOCOL: u32 = 1;

/// Largest client input payload in one stream frame.
pub const MAX_INPUT_LEN: usize = 8 * 1024;

/// Largest server data payload in one stream frame.
pub const MAX_SERVER_DATA_LEN: usize = 64 * 1024;

/// Prefix `payload` with its big-endian `u32` length. Errors above `MAX_FRAME_LEN`.
pub fn encode_frame(payload: &[u8]) -> Result<Vec<u8>> {
    if payload.len() > MAX_FRAME_LEN {
        bail!(
            "frame payload length {} exceeds maximum {}",
            payload.len(),
            MAX_FRAME_LEN
        );
    }

    let mut encoded = Vec::with_capacity(4 + payload.len());
    encoded.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    encoded.extend_from_slice(payload);
    Ok(encoded)
}

/// Incremental frame decoder that tolerates arbitrary read boundaries.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    expected: Option<usize>,
    header: [u8; 4],
    header_len: usize,
}

impl FrameDecoder {
    /// Append bytes and return every complete frame payload, in order. Errors on a
    /// declared length above `MAX_FRAME_LEN`, before buffering the payload.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>> {
        let mut frames = Vec::new();
        let mut cursor = 0;

        loop {
            if self.expected.is_none() {
                while self.header_len < self.header.len() && cursor < bytes.len() {
                    self.header[self.header_len] = bytes[cursor];
                    self.header_len += 1;
                    cursor += 1;
                }
                if self.header_len < self.header.len() {
                    break;
                }

                let length = u32::from_be_bytes(self.header) as usize;
                self.header_len = 0;
                self.header = [0; 4];
                if length > MAX_FRAME_LEN {
                    self.buf.clear();
                    self.expected = None;
                    bail!(
                        "declared frame length {} exceeds maximum {}",
                        length,
                        MAX_FRAME_LEN
                    );
                }
                self.expected = Some(length);
                self.buf.clear();
                if length == 0 {
                    self.expected = None;
                    frames.push(Vec::new());
                    continue;
                }
            }

            let Some(expected) = self.expected else {
                continue;
            };
            let needed = expected - self.buf.len();
            let available = bytes.len() - cursor;
            if available == 0 {
                break;
            }
            let take = needed.min(available);
            self.buf.extend_from_slice(&bytes[cursor..cursor + take]);
            cursor += take;
            if self.buf.len() == expected {
                self.expected = None;
                frames.push(std::mem::take(&mut self.buf));
            }
        }

        Ok(frames)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityWatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_after: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_after: Option<u64>,
}

impl ActivityWatch {
    pub fn validate(&self, has_watch: bool) -> Result<()> {
        if !has_watch {
            bail!("activity needs a non-empty watch");
        }
        if self.working_after.is_none() && self.idle_after.is_none() {
            bail!("activity needs at least one duration");
        }
        for (seconds, label) in [
            (self.working_after, "activity working_after"),
            (self.idle_after, "activity idle_after"),
        ] {
            if let Some(seconds) = seconds {
                crate::messaging::interval_from_seconds(seconds, label)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub left: u8,
    pub resets_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewSession {
    pub argv: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reset: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub control_from: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<ActivityWatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heartbeat: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub harness: Harness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver: Option<Deliver>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteMode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
// shortcut: requests are short-lived and not stored in bulk; box the NewSession fields if Request is ever held in a hot collection.
#[allow(clippy::large_enum_variant)]
pub enum Request {
    Hello {
        token: String,
    },
    Confine {
        confine: ConfineRequest,
        request: Box<Request>,
    },
    NewSession(NewSession),
    List,
    Version,
    /// Followed by a switch of this connection to stream frames.
    Attach {
        session: String,
        force: bool,
        cols: u16,
        rows: u16,
        #[serde(default, skip_serializing_if = "is_default")]
        status: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        top_rows: u16,
        #[serde(default, skip_serializing_if = "is_default")]
        viewer: bool,
    },
    Kill {
        session: String,
        #[serde(default, skip_serializing_if = "is_default")]
        now: bool,
    },
    Reset {
        session: String,
    },
    Screen {
        session: String,
    },
    Explain {
        session: String,
    },
    /// Admin only: ask the daemon to shut down.
    Shutdown {
        #[serde(default, skip_serializing_if = "is_default")]
        now: bool,
    },
    SendMessage {
        to: String,
        subject: String,
        message: String,
    },
    HumanInbound {
        to: String,
        body: String,
    },
    BotInbound {
        to: String,
        bot: String,
        body: String,
    },
    /// Admin only: issue a one-time code for a team's presence lease.
    IssueLeaseCode {
        team: String,
    },
    /// Gateway only: redeem a one-time presence lease code.
    RedeemLeaseCode {
        code: String,
    },
    /// Gateway only: fetch the next accepted message addressed to the human.
    HumanOutboundNext,
    /// Gateway only: report whether a fetched human-bound message was sent.
    HumanOutboundDone {
        id: String,
        sent: bool,
    },
    /// Gateway only: list the currently enabled and leased remote agents.
    GatewayAgents,
    ListAgents,
    MessageStatus {
        id: String,
    },
    ReportPrompt {
        prompt: String,
    },
    ReportQuota {
        five_hour: Option<QuotaWindow>,
        weekly: Option<QuotaWindow>,
    },
    ListMessages {
        session: Option<String>,
        state: Option<String>,
    },
    CancelMessage {
        id: String,
    },
    BridgeAttach,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeUp {
    Hello {
        protocol: u32,
        omp_version: String,
        #[serde(default)]
        missing: Vec<String>,
    },
    State {
        idle: bool,
        pending: bool,
        draft: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        queue: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host_pending: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
    },
    Ack {
        id: String,
    },
    Nack {
        id: String,
        reason: String,
    },
    Receipt {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeDown {
    Ready,
    Refused { reason: String },
    Deliver { id: String, envelope: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Created {
        session: String,
    },
    Sessions {
        sessions: Vec<SessionSummary>,
    },
    Version {
        version: String,
    },
    Screen {
        lines: Vec<String>,
    },
    Explain {
        info: ExplainInfo,
    },
    Attached,
    AttachedTop {
        top_rows: u16,
    },
    Ok,
    LeaseCode {
        code: String,
        agents: Vec<String>,
        valid_secs: u64,
    },
    Error {
        message: String,
    },
    Reset {
        steps: u32,
    },
    Accepted {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recipient_hold: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recipient_quota: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner_present: Option<String>,
    },
    HumanOutbound {
        message: Option<HumanOutboundMessage>,
    },
    GatewayAgents {
        agents: Vec<GatewayAgent>,
    },
    Failed {
        code: String,
        message: String,
    },
    Agents {
        agents: Vec<AgentSummary>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
    Status {
        message: MessageInfo,
    },
    Messages {
        messages: Vec<MessageInfo>,
    },
    PromptVerdict {
        verdict: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanOutboundMessage {
    pub id: String,
    pub from: String,
    #[serde(default = "default_human_outbound_to")]
    pub to: String,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub owner_away: bool,
    #[serde(default)]
    pub sender_receives: bool,
}

fn default_human_outbound_to() -> String {
    crate::messaging::HUMAN_SESSION.into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayAgent {
    pub address: String,
    pub name: String,
    pub team: String,
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainInfo {
    pub id: String,
    pub address: String,
    pub harness: Harness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<bool>,
    pub starting: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity_cause: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_input: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<HoldInfo>,
    pub pending: u32,
    pub reset: ResetVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldInfo {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetVerdict {
    pub allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Idle,
    Working,
    Waiting,
    Busy,
}

impl Activity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Waiting => "waiting",
            Self::Busy => "busy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantReason {
    pub grant: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfineInfo {
    pub auto: bool,
    pub grants: Vec<String>,
    pub write: Vec<String>,
    pub reasons: Vec<GrantReason>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hide: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub unhide: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_default_hides: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub argv: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    /// `None` while running, the exit code once the child exited.
    pub exit_code: Option<i32>,
    pub attached: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub viewer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamScope>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub address: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub pending: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub held: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<QuotaInfo>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub harness: Harness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confine: Option<ConfineInfo>,
    /// `None` for an exited session; `None` is unknown or exited, never idle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uptime_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity_secs: Option<u64>,
    /// True while a harness with a readiness check has not yet been ready since startup.
    /// False for exited sessions and Generic sessions.
    #[serde(default, skip_serializing_if = "is_default")]
    pub starting: bool,
}

/// Percent left per quota window, as the harness's status line last showed it: `five_hour_left` and
/// `weekly_left`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QuotaInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour_left: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_left: Option<u8>,
    /// The harness screen reported a usage limit in the conversation, with no window named.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub limit_reached: bool,
}

impl QuotaInfo {
    /// Which quota is exhausted: a named window, `"usage"`, or `None`.
    pub fn exhausted(&self) -> Option<&'static str> {
        match (self.five_hour_left == Some(0), self.weekly_left == Some(0)) {
            (true, true) => Some("5h and weekly"),
            (true, false) => Some("5h"),
            (false, true) => Some("weekly"),
            (false, false) if self.limit_reached => Some("usage"),
            (false, false) => None,
        }
    }
}

// Preserve terminal-core JSON when the additive fields carry their defaults.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSummary {
    pub address: String,
    pub state: String,
    pub attached: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub viewer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub you: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<QuotaInfo>,
    #[serde(default)]
    pub harness: Harness,
    /// Session spawn directory, not the process's current directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// `None` for an exited session; `None` is unknown or exited, never idle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confine: Option<ConfineInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageInfo {
    pub id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub state: String,
    pub detail: Option<String>,
    pub hold_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_explanation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamMember {
    pub id: String,
    pub name: String,
    pub activity: Option<Activity>,
    pub exited: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub held: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub starting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteLease {
    None,
    Active,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteStatus {
    pub lease: RemoteLease,
    pub gateway: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusInfo {
    pub address: String,
    pub pending: u32,
    #[serde(default)]
    pub hold: Option<String>,
    #[serde(default)]
    pub harness: Option<Harness>,
    #[serde(default)]
    pub activity: Option<Activity>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub starting: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub confined: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub confine_auto: bool,
    #[serde(default)]
    pub quota: Option<QuotaInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<TeamMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteStatus>,
}

/// Server-to-client stream frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerFrame {
    Data(Vec<u8>),
    Exit(i32),
    Detached(String),
    Status(StatusInfo),
}

/// Client-to-server stream frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientFrame {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Detach,
    Redraw,
    Scroll(Scroll),
    Release,
    Mode { viewer: bool },
}
impl ServerFrame {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Data(data) => {
                let mut payload = Vec::with_capacity(1 + data.len());
                payload.push(0x01);
                payload.extend_from_slice(data);
                payload
            }
            Self::Exit(code) => {
                let mut payload = Vec::with_capacity(5);
                payload.push(0x02);
                payload.extend_from_slice(&code.to_be_bytes());
                payload
            }
            Self::Status(info) => {
                // StatusInfo's fields are all serde infallible types; JSON serialization to a Vec
                // cannot fail.
                let body = serde_json::to_vec(info)
                    .unwrap_or_else(|error| unreachable!("StatusInfo serialization: {error}"));
                let mut payload = Vec::with_capacity(1 + body.len());
                payload.push(0x04);
                payload.extend_from_slice(&body);
                payload
            }
            Self::Detached(reason) => {
                let mut payload = Vec::with_capacity(1 + reason.len());
                payload.push(0x03);
                payload.extend_from_slice(reason.as_bytes());
                payload
            }
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let Some((&tag, body)) = payload.split_first() else {
            bail!("empty server stream frame payload");
        };
        match tag {
            0x01 => {
                if body.len() > MAX_SERVER_DATA_LEN {
                    bail!(
                        "server data payload length {} exceeds maximum {}",
                        body.len(),
                        MAX_SERVER_DATA_LEN
                    );
                }
                Ok(Self::Data(body.to_vec()))
            }
            0x02 => {
                if body.len() != 4 {
                    bail!("server exit frame body must be 4 bytes");
                }
                let code = i32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                Ok(Self::Exit(code))
            }
            0x03 => Ok(Self::Detached(String::from_utf8(body.to_vec())?)),
            0x04 => {
                if body.len() > MAX_SERVER_DATA_LEN {
                    bail!("server status payload exceeds maximum {MAX_SERVER_DATA_LEN}");
                }
                Ok(Self::Status(serde_json::from_slice(body)?))
            }
            _ => bail!("unknown server stream frame tag 0x{tag:02x}"),
        }
    }
}

impl ClientFrame {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Input(data) => {
                let mut payload = Vec::with_capacity(1 + data.len());
                payload.push(0x01);
                payload.extend_from_slice(data);
                payload
            }
            Self::Resize { cols, rows } => {
                let mut payload = Vec::with_capacity(5);
                payload.push(0x02);
                payload.extend_from_slice(&cols.to_be_bytes());
                payload.extend_from_slice(&rows.to_be_bytes());
                payload
            }
            Self::Detach => vec![0x03],
            Self::Redraw => vec![0x04],
            Self::Scroll(scroll) => vec![0x05, scroll_to_byte(*scroll)],
            Self::Release => vec![0x06],
            Self::Mode { viewer } => vec![0x07, u8::from(*viewer)],
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let Some((&tag, body)) = payload.split_first() else {
            bail!("empty client stream frame payload");
        };
        match tag {
            0x01 => {
                if body.len() > MAX_INPUT_LEN {
                    bail!(
                        "client input payload length {} exceeds maximum {}",
                        body.len(),
                        MAX_INPUT_LEN
                    );
                }
                Ok(Self::Input(body.to_vec()))
            }
            0x02 => {
                if body.len() != 4 {
                    bail!("client resize frame body must be 4 bytes");
                }
                Ok(Self::Resize {
                    cols: u16::from_be_bytes([body[0], body[1]]),
                    rows: u16::from_be_bytes([body[2], body[3]]),
                })
            }
            0x03 => {
                if !body.is_empty() {
                    bail!("client detach frame body must be empty");
                }
                Ok(Self::Detach)
            }
            0x04 => {
                if !body.is_empty() {
                    bail!("client redraw frame body must be empty");
                }
                Ok(Self::Redraw)
            }
            0x05 => {
                if body.len() != 1 {
                    bail!("client scroll frame body must be one byte");
                }
                Ok(Self::Scroll(byte_to_scroll(body[0])?))
            }
            0x06 => {
                if !body.is_empty() {
                    bail!("client release frame body must be empty");
                }
                Ok(Self::Release)
            }
            0x07 => {
                if body.len() != 1 {
                    bail!("client mode frame body must be one byte");
                }
                match body[0] {
                    0 => Ok(Self::Mode { viewer: false }),
                    1 => Ok(Self::Mode { viewer: true }),
                    value => bail!("unknown client mode value {value}"),
                }
            }
            _ => bail!("unknown client stream frame tag 0x{tag:02x}"),
        }
    }
}

fn scroll_to_byte(scroll: Scroll) -> u8 {
    match scroll {
        Scroll::LineUp => 0,
        Scroll::LineDown => 1,
        Scroll::PageUp => 2,
        Scroll::PageDown => 3,
        Scroll::Top => 4,
        Scroll::Bottom => 5,
    }
}

fn byte_to_scroll(byte: u8) -> Result<Scroll> {
    match byte {
        0 => Ok(Scroll::LineUp),
        1 => Ok(Scroll::LineDown),
        2 => Ok(Scroll::PageUp),
        3 => Ok(Scroll::PageDown),
        4 => Ok(Scroll::Top),
        5 => Ok(Scroll::Bottom),
        _ => bail!("unknown client scroll value {byte}"),
    }
}
