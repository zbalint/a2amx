use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::chat_http::{self, Call, Failure};
use crate::gateway::{CategoryId, ChannelId};

mod watch;
pub use watch::Watch;

#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token")
    }
}

#[derive(Clone)]
pub struct DiscordConfig {
    pub token: Token,
    pub guild_id: String,
    pub api_base: String,
    pub gateway_url: String,
    pub reconnect_base: Duration,
    pub reconnect_max: Duration,
    pub queue: usize,
    pub request_timeout: Duration,
    pub max_retry_wait: Duration,
    pub identify_gap: Duration,
    /// The wait before the first heartbeat; `None` waits the heartbeat interval times a fraction drawn from the clock (Discord's jitter rule, and the only value outside tests). The configured delay applies to every connection, including a resume after reconnect.
    pub first_heartbeat_delay: Option<Duration>,
    pub stable_after: Duration,
}

impl DiscordConfig {
    pub fn new(token: Token, guild_id: String) -> Self {
        Self {
            token,
            guild_id,
            api_base: "https://discord.com/api/v10".into(),
            gateway_url: "wss://gateway.discord.gg".into(),
            reconnect_base: Duration::from_secs(1),
            reconnect_max: Duration::from_secs(30),
            queue: 1024,
            request_timeout: Duration::from_secs(30),
            max_retry_wait: Duration::from_secs(30),
            identify_gap: Duration::from_secs(5),
            first_heartbeat_delay: None,
            stable_after: Duration::from_secs(60),
        }
    }
}

impl fmt::Debug for DiscordConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiscordConfig")
            .field("token", &"<redacted>")
            .field("guild_id", &self.guild_id)
            .field("api_base", &self.api_base)
            .field("gateway_url", &self.gateway_url)
            .field("reconnect_base", &self.reconnect_base)
            .field("reconnect_max", &self.reconnect_max)
            .field("queue", &self.queue)
            .field("request_timeout", &self.request_timeout)
            .field("max_retry_wait", &self.max_retry_wait)
            .field("identify_gap", &self.identify_gap)
            .field("first_heartbeat_delay", &self.first_heartbeat_delay)
            .field("stable_after", &self.stable_after)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscordError {
    Status(u16),
    Transport(&'static str),
    Invalid(&'static str),
}

impl fmt::Display for DiscordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "Discord HTTP status {code}"),
            Self::Transport(kind) => write!(f, "Discord transport failure ({kind})"),
            Self::Invalid(what) => write!(f, "invalid Discord input ({what})"),
        }
    }
}

impl std::error::Error for DiscordError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: String,
    pub kind: u8,
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fatal(pub String);

impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Fatal {}

#[derive(Clone)]
pub struct Discord {
    config: Arc<DiscordConfig>,
    transport: chat_http::Transport,
}

impl Discord {
    pub fn new(config: DiscordConfig) -> Self {
        let transport = chat_http::Transport::new(
            config.request_timeout,
            config.max_retry_wait,
            retry_after_body_hint,
        );
        Self {
            config: Arc::new(config),
            transport,
        }
    }

    pub async fn ensure_category(&self, name: &str) -> Result<String, DiscordError> {
        let this = self.clone();
        let name = name.to_owned();
        tokio::task::spawn_blocking(move || this.ensure_category_blocking(&name))
            .await
            .map_err(|_| DiscordError::Transport("task"))?
    }

    pub async fn ensure_text_channel(
        &self,
        parent_id: &str,
        name: &str,
    ) -> Result<String, DiscordError> {
        if !valid_id(parent_id) || !valid_channel_name(name) {
            return Err(DiscordError::Invalid("channel"));
        }
        let this = self.clone();
        let parent_id = parent_id.to_owned();
        let name = name.to_owned();
        tokio::task::spawn_blocking(move || this.ensure_text_channel_blocking(&parent_id, &name))
            .await
            .map_err(|_| DiscordError::Transport("task"))?
    }

    pub async fn send(&self, channel_id: &str, text: &str) -> Result<(), DiscordError> {
        if !valid_id(channel_id) {
            return Err(DiscordError::Invalid("channel"));
        }
        if text.is_empty() || text.chars().count() > crate::gateway::MAX_CHAT_CHARS {
            return Err(DiscordError::Invalid("text"));
        }
        let this = self.clone();
        let channel_id = channel_id.to_owned();
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || this.send_blocking(&channel_id, &text))
            .await
            .map_err(|_| DiscordError::Transport("task"))?
    }

    pub async fn list_channels(&self) -> Result<Vec<ChannelInfo>, DiscordError> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.list_channels_blocking())
            .await
            .map_err(|_| DiscordError::Transport("task"))?
    }

    pub async fn member_count(&self) -> Result<u64, DiscordError> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.member_count_blocking())
            .await
            .map_err(|_| DiscordError::Transport("task"))?
    }

    pub fn watch(&self) -> Watch {
        Watch::start(Arc::clone(&self.config))
    }

    fn ensure_category_blocking(&self, name: &str) -> Result<String, DiscordError> {
        self.validate_guild()?;
        let value = self.request(
            Call::Get,
            &format!("/guilds/{}/channels", self.config.guild_id),
        )?;
        if let Some(id) = find_channel_id(&value, 4, name, None) {
            return Ok(id);
        }
        let body = json!({"name": name, "type": 4});
        let value = self.request(
            Call::PostJson(&body),
            &format!("/guilds/{}/channels", self.config.guild_id),
        )?;
        response_id(&value)
    }

    fn ensure_text_channel_blocking(
        &self,
        parent_id: &str,
        name: &str,
    ) -> Result<String, DiscordError> {
        self.validate_guild()?;
        let value = self.request(
            Call::Get,
            &format!("/guilds/{}/channels", self.config.guild_id),
        )?;
        if let Some(id) = find_channel_id(&value, 0, name, Some(parent_id)) {
            return Ok(id);
        }
        let body = json!({"name": name, "type": 0, "parent_id": parent_id});
        let value = self.request(
            Call::PostJson(&body),
            &format!("/guilds/{}/channels", self.config.guild_id),
        )?;
        response_id(&value)
    }

    fn list_channels_blocking(&self) -> Result<Vec<ChannelInfo>, DiscordError> {
        self.validate_guild()?;
        let value = self.request(
            Call::Get,
            &format!("/guilds/{}/channels", self.config.guild_id),
        )?;
        let Some(items) = value.as_array() else {
            return Err(DiscordError::Invalid("response"));
        };
        Ok(items.iter().filter_map(parse_channel).collect())
    }

    fn member_count_blocking(&self) -> Result<u64, DiscordError> {
        self.validate_guild()?;
        let value = self.request(
            Call::Get,
            &format!("/guilds/{}?with_counts=true", self.config.guild_id),
        )?;
        value
            .get("approximate_member_count")
            .and_then(Value::as_u64)
            .ok_or(DiscordError::Invalid("response"))
    }

    fn send_blocking(&self, channel_id: &str, text: &str) -> Result<(), DiscordError> {
        let body = json!({
            "content": text,
            "allowed_mentions": {"parse": []}
        });
        let _ = self.request(
            Call::PostJson(&body),
            &format!("/channels/{channel_id}/messages"),
        )?;
        Ok(())
    }

    fn validate_guild(&self) -> Result<(), DiscordError> {
        valid_id(&self.config.guild_id)
            .then_some(())
            .ok_or(DiscordError::Invalid("guild"))
    }

    fn request(&self, call: Call<'_>, path: &str) -> Result<Value, DiscordError> {
        let url = format!("{}{}", self.config.api_base.trim_end_matches('/'), path);
        let authorization = format!("Bot {}", self.config.token.expose());
        let user_agent = format!(
            "DiscordBot (https://github.com/zbalint/a2amx, {})",
            env!("CARGO_PKG_VERSION")
        );
        let headers = [
            ("Authorization", authorization.as_str()),
            ("User-Agent", user_agent.as_str()),
        ];
        let response = self
            .transport
            .request(&url, &headers, &call)
            .map_err(|failure| match failure {
                Failure::Status(code) => DiscordError::Status(code),
                Failure::Transport(kind) => DiscordError::Transport(kind),
            })?;
        if response.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&response.body).map_err(|_| DiscordError::Transport("response json"))
    }
}

fn retry_after_body_hint(body: &str) -> Option<f64> {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| value.get("retry_after").and_then(Value::as_f64))
}

fn valid_channel_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=100).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

fn response_id(value: &Value) -> Result<String, DiscordError> {
    value
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(DiscordError::Invalid("response"))
}

fn find_channel_id(value: &Value, kind: u8, name: &str, parent_id: Option<&str>) -> Option<String> {
    value.as_array()?.iter().find_map(|entry| {
        let channel = parse_channel(entry)?;
        (channel.kind == kind
            && channel.name == name
            && parent_id.is_none_or(|parent| channel.parent_id.as_deref() == Some(parent)))
        .then_some(channel.id)
    })
}

fn parse_channel(value: &Value) -> Option<ChannelInfo> {
    let object = value.as_object()?;
    let id = object.get("id")?.as_str()?.to_owned();
    let kind = u8::try_from(object.get("type")?.as_u64()?).ok()?;
    let name = object.get("name")?.as_str()?.to_owned();
    let parent_id = match object.get("parent_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => return None,
    };
    Some(ChannelInfo {
        id,
        kind,
        name,
        parent_id,
    })
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())
}

impl crate::chat::ChatProvider for Discord {
    type Watch = Watch;

    fn name(&self) -> &'static str {
        "Discord"
    }

    fn valid_user_id(&self, id: &str) -> bool {
        valid_id(id)
    }

    async fn member_count(&self) -> anyhow::Result<u64> {
        Ok(Discord::member_count(self).await?)
    }

    async fn ensure_category(&self, name: &str) -> anyhow::Result<CategoryId> {
        Ok(Discord::ensure_category(self, name).await?.into())
    }

    async fn ensure_text_channel(
        &self,
        category: &CategoryId,
        name: &str,
    ) -> anyhow::Result<ChannelId> {
        Ok(Discord::ensure_text_channel(self, category.as_str(), name)
            .await?
            .into())
    }

    async fn send(&self, channel: &ChannelId, text: &str) -> anyhow::Result<()> {
        Ok(Discord::send(self, channel.as_str(), text).await?)
    }

    async fn send_tagged(
        &self,
        _channel: &ChannelId,
        _user_ids: &[String],
        _text: &str,
    ) -> anyhow::Result<()> {
        anyhow::bail!("not supported")
    }

    fn watch(&self) -> Self::Watch {
        Discord::watch(self)
    }
}
