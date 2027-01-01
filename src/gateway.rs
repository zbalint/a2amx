use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use crate::client::Client;
use crate::messaging::{self, code};
use crate::wire::{GatewayAgent, HumanOutboundMessage, Request, Response};

pub const UNREACHABLE_LINE: &str = "a2amx is not reachable right now";
pub const MAX_CHAT_CHARS: usize = 2000;
const DEFAULT_BOT_NOTICE_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// A chat provider's channel id: opaque, not validated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChannelId(String);

impl ChannelId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ChannelId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ChannelId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// A chat provider's category id: opaque, not validated. Slack has no categories and uses the name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CategoryId(String);

impl CategoryId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for CategoryId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for CategoryId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub channel: ChannelId,
    pub message_id: u64,
    pub author: String,
    pub text: String,
    pub bot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagged {
    pub user_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outbound {
    pub id: String,
    pub channel: ChannelId,
    pub pieces: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Idle,
    Send(Outbound),
    NeedChannel { id: String, agent: GatewayAgent },
}

pub struct Gateway {
    state_path: PathBuf,
    paired_author: String,
    control_channel: ChannelId,
    channels: HashMap<ChannelId, String>,
    seen: BTreeMap<String, u64>,
    held: Option<HumanOutboundMessage>,
    allowed_bots: HashMap<String, String>,
    away_tag: bool,
    away_tag_bots: Vec<String>,
    bot_notices: HashMap<(String, ChannelId), Instant>,
    notice_interval: Duration,
}

impl Gateway {
    pub fn new(
        state_path: PathBuf,
        paired_author: String,
        control_channel: ChannelId,
    ) -> anyhow::Result<Self> {
        let seen = read_seen(&state_path)?;
        Ok(Self {
            state_path,
            paired_author,
            control_channel,
            channels: HashMap::new(),
            seen,
            held: None,
            allowed_bots: HashMap::new(),
            away_tag: false,
            away_tag_bots: Vec::new(),
            bot_notices: HashMap::new(),
            notice_interval: DEFAULT_BOT_NOTICE_INTERVAL,
        })
    }

    pub fn with_allowed_bots(mut self, bots: impl IntoIterator<Item = (String, String)>) -> Self {
        self.allowed_bots = bots.into_iter().collect();
        self
    }

    pub fn with_away_tags(
        mut self,
        enabled: bool,
        bot_user_ids: impl IntoIterator<Item = String>,
    ) -> Self {
        self.away_tag = enabled;
        self.away_tag_bots = bot_user_ids.into_iter().collect();
        self
    }

    pub fn with_notice_interval(mut self, interval: Duration) -> Self {
        self.notice_interval = interval;
        self
    }

    pub async fn agents(&self, daemon: &mut Client) -> anyhow::Result<Vec<GatewayAgent>> {
        match daemon.request(Request::GatewayAgents).await? {
            Response::GatewayAgents { agents } => Ok(agents),
            Response::Error { message } => bail!(message),
            response => bail!("unexpected GatewayAgents response: {response:?}"),
        }
    }

    pub fn bind_channel(&mut self, channel: ChannelId, address: String) -> anyhow::Result<()> {
        if channel == self.control_channel {
            bail!("the control channel cannot be bound to an agent")
        }
        self.channels.insert(channel, address);
        Ok(())
    }

    pub fn unbind_channel(&mut self, channel: &ChannelId) {
        self.channels.remove(channel);
    }

    pub fn channel_for(&self, address: &str) -> Option<&ChannelId> {
        self.channels
            .iter()
            .find_map(|(channel, target)| (target == address).then_some(channel))
    }

    pub async fn inbound(
        &mut self,
        daemon: &mut Client,
        event: Event,
    ) -> anyhow::Result<Option<String>> {
        if event.bot.is_some() || event.author != self.paired_author {
            return Ok(None);
        }
        if !self.record_id(&event.channel, event.message_id).await? {
            return Ok(None);
        }
        if event.channel == self.control_channel {
            return self.control_line(daemon, &event.text).await;
        }
        if let Some(address) = self.channels.get(&event.channel).cloned() {
            return deliver(
                daemon,
                Request::HumanInbound {
                    to: address,
                    body: event.text.clone(),
                },
                refusal_line,
            )
            .await;
        }
        Ok(Some("that channel is not linked to a running agent".into()))
    }

    pub async fn inbound_bot(
        &mut self,
        daemon: &mut Client,
        event: Event,
    ) -> anyhow::Result<Option<Tagged>> {
        let Some(bot) = event.bot.as_deref() else {
            return Ok(None);
        };
        if !self.record_id(&event.channel, event.message_id).await? {
            return Ok(None);
        }
        if event.channel == self.control_channel {
            return Ok(None);
        }
        let reply = if let Some(address) = self.channels.get(&event.channel).cloned() {
            deliver(
                daemon,
                Request::BotInbound {
                    to: address,
                    bot: bot.to_owned(),
                    body: event.text.clone(),
                },
                bot_refusal_line,
            )
            .await?
        } else {
            Some("that channel is not linked to a running agent".into())
        };
        Ok(reply.and_then(|text| self.bot_notice(&event, &text, Instant::now())))
    }

    pub fn bot_notice(&mut self, event: &Event, text: &str, now: Instant) -> Option<Tagged> {
        if event.channel == self.control_channel {
            return None;
        }
        let bot = event.bot.as_ref()?;
        let key = (bot.clone(), event.channel.clone());
        if self
            .bot_notices
            .get(&key)
            .is_some_and(|last| now.duration_since(*last) < self.notice_interval)
        {
            return None;
        }
        self.bot_notices.insert(key, now);
        Some(Tagged {
            user_id: event.author.clone(),
            text: text.to_owned(),
        })
    }

    pub async fn outbound(&mut self, daemon: &mut Client) -> anyhow::Result<Next> {
        loop {
            if self.held.is_none() {
                let response = daemon.request(Request::HumanOutboundNext).await?;
                let message = match response {
                    Response::HumanOutbound {
                        message: Some(message),
                    } => message,
                    Response::HumanOutbound { message: None } => return Ok(Next::Idle),
                    response => {
                        bail!("unexpected HumanOutboundNext response: {response:?}");
                    }
                };
                self.held = Some(message);
            }
            if let Some(message) = self.held.as_ref() {
                let Some(tags) = self.outbound_tags(message) else {
                    let id = message.id.clone();
                    report_done(daemon, &id, false).await?;
                    self.held = None;
                    continue;
                };
                if let Some(channel) = self.channel_for(&message.from) {
                    return Ok(Next::Send(render_outbound(message, channel, tags)));
                }
                let agents = self.agents(daemon).await?;
                if let Some(agent) = agents
                    .into_iter()
                    .find(|agent| agent.address == message.from)
                {
                    return Ok(Next::NeedChannel {
                        id: message.id.clone(),
                        agent,
                    });
                }
                let id = message.id.clone();
                report_done(daemon, &id, false).await?;
                self.held = None;
            }
        }
    }

    pub async fn outbound_done(
        &mut self,
        daemon: &mut Client,
        id: &str,
        sent: bool,
    ) -> anyhow::Result<()> {
        let response = daemon
            .request(Request::HumanOutboundDone {
                id: id.to_owned(),
                sent,
            })
            .await?;
        match response {
            Response::Ok => {
                if self.held.as_ref().is_some_and(|message| message.id == id) {
                    self.held = None;
                }
                Ok(())
            }
            Response::Error { message } => bail!(message),
            response => bail!("unexpected HumanOutboundDone response: {response:?}"),
        }
    }

    async fn record_id(&mut self, channel: &ChannelId, message_id: u64) -> anyhow::Result<bool> {
        let key = channel.as_str();
        if self.seen.get(key).is_some_and(|last| message_id <= *last) {
            return Ok(false);
        }
        let mut updated = self.seen.clone();
        updated.insert(key.to_owned(), message_id);
        persist_seen(self.state_path.clone(), updated.clone()).await?;
        self.seen = updated;
        Ok(true)
    }

    async fn control_line(
        &self,
        daemon: &mut Client,
        text: &str,
    ) -> anyhow::Result<Option<String>> {
        let code = text.trim();
        if !is_lease_code(code) {
            return Ok(Some("send the code that a2amx team up printed".into()));
        }
        let response = daemon
            .request(Request::RedeemLeaseCode {
                code: code.to_owned(),
            })
            .await?;
        Ok(Some(
            match response {
                Response::Ok => "remote messaging is on",
                _ => "that code is not valid",
            }
            .into(),
        ))
    }

    fn outbound_tags(&self, message: &HumanOutboundMessage) -> Option<Vec<String>> {
        if message.to == messaging::HUMAN_SESSION {
            if !self.away_tag || !message.owner_away {
                return Some(Vec::new());
            }
            let mut tags = Vec::with_capacity(1 + self.away_tag_bots.len());
            tags.push(self.paired_author.to_owned());
            if message.sender_receives {
                tags.extend(self.away_tag_bots.iter().cloned());
            }
            return Some(tags);
        }
        let name = messaging::parse_bot_address(&message.to)?;
        let user_id = self.allowed_bots.get(name)?;
        Some(vec![user_id.clone()])
    }
}
async fn deliver(
    daemon: &mut Client,
    request: Request,
    refusal: fn(&str) -> &'static str,
) -> anyhow::Result<Option<String>> {
    let response = daemon.request(request).await?;
    Ok(match response {
        Response::Accepted { .. } => None,
        Response::Failed { code, .. } => Some(refusal(&code).into()),
        _ => Some("the message could not be delivered".into()),
    })
}

fn is_lease_code(text: &str) -> bool {
    text.len() == 12
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn render_outbound(
    message: &HumanOutboundMessage,
    channel: &ChannelId,
    tags: Vec<String>,
) -> Outbound {
    let text = if message.subject.is_empty() || message.subject == messaging::HUMAN_SUBJECT {
        message.body.clone()
    } else {
        format!("**{}**\n{}", message.subject, message.body)
    };
    Outbound {
        id: message.id.clone(),
        channel: channel.clone(),
        pieces: split_message(&text, MAX_CHAT_CHARS),
        tags,
    }
}

async fn report_done(daemon: &mut Client, id: &str, sent: bool) -> anyhow::Result<()> {
    match daemon
        .request(Request::HumanOutboundDone {
            id: id.to_owned(),
            sent,
        })
        .await?
    {
        Response::Ok => Ok(()),
        Response::Error { message } => bail!(message),
        response => bail!("unexpected HumanOutboundDone response: {response:?}"),
    }
}

fn refusal_line(code: &str) -> &'static str {
    match code {
        code::NOT_PERMITTED => "that agent is not taking messages from you",
        code::RATE_LIMITED => "too many messages, wait a minute",
        code::TOO_LARGE => "that message is too long",
        code::UNKNOWN_RECIPIENT | code::RECIPIENT_EXITED => "that agent is not running",
        code::QUEUE_FULL => "that agent has too many unread messages",
        _ => "the message could not be delivered",
    }
}

fn bot_refusal_line(code: &str) -> &'static str {
    match code {
        code::RATE_LIMITED => "not delivered: bot message limit reached, wait before sending more",
        _ => refusal_line(code),
    }
}

fn cut_point(window: &[char]) -> usize {
    window
        .iter()
        .rposition(|c| *c == '\n')
        .or_else(|| window.iter().rposition(|c| *c == ' '))
        .filter(|&index| index > 0)
        .unwrap_or(window.len())
}

pub fn split_message(text: &str, max_chars: usize) -> Vec<String> {
    if text.is_empty() || max_chars == 0 {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = (start + max_chars).min(chars.len());
        let cut = if end < chars.len() {
            start + cut_point(&chars[start..end])
        } else {
            end
        };
        pieces.push(chars[start..cut].iter().collect());
        start = cut;
        while start < chars.len() && matches!(chars[start], '\n' | ' ') {
            start += 1;
        }
    }
    pieces
}

fn read_seen(path: &Path) -> anyhow::Result<BTreeMap<String, u64>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error.into()),
    };
    if file.metadata()?.len() > 1024 * 1024 {
        bail!("gateway dedup file is too large")
    }
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        bail!("gateway dedup file is too large")
    }
    let raw: BTreeMap<String, String> =
        serde_json::from_slice(&bytes).context("invalid gateway dedup file")?;
    raw.into_iter()
        .map(|(channel, id)| {
            id.parse::<u64>()
                .map(|id| (channel, id))
                .context("invalid gateway dedup id")
        })
        .collect()
}

async fn persist_seen(path: PathBuf, seen: BTreeMap<String, u64>) -> anyhow::Result<()> {
    tokio::task::spawn_blocking(move || write_seen(&path, &seen))
        .await
        .context("gateway dedup writer task failed")??;
    Ok(())
}

fn write_seen(path: &Path, seen: &BTreeMap<String, u64>) -> anyhow::Result<()> {
    let temp = path.with_extension("tmp");
    let result = (|| {
        let values: BTreeMap<&str, String> = seen
            .iter()
            .map(|(channel, id)| (channel.as_str(), id.to_string()))
            .collect();
        let payload = serde_json::to_vec(&values)?;
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(&payload)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        File::open(parent)?.sync_all()?;
        Ok::<(), anyhow::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
