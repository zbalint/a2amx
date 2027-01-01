use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::chat_http::{self, Call, Failure};
use crate::gateway::{CategoryId, ChannelId};

mod envelope;
mod watch;
pub use watch::{Watch, valid_socket_url};

const MAX_LIST_PAGES: usize = 50;

/// A Web API method this client calls; each one is authorised by one of the two tokens.
#[derive(Clone, Copy)]
enum WebApi {
    AuthTest,
    ListChannels,
    CreateChannel,
    PostMessage,
    OpenConnection,
}

impl WebApi {
    fn method(self) -> &'static str {
        match self {
            Self::AuthTest => "auth.test",
            Self::ListChannels => "conversations.list",
            Self::CreateChannel => "conversations.create",
            Self::PostMessage => "chat.postMessage",
            Self::OpenConnection => "apps.connections.open",
        }
    }

    fn token(self, config: &SlackConfig) -> &str {
        match self {
            Self::OpenConnection => config.app_token.expose(),
            Self::AuthTest | Self::ListChannels | Self::CreateChannel | Self::PostMessage => {
                config.bot_token.expose()
            }
        }
    }
}

/// A channel name Slack accepts.
struct ChannelName(String);

impl ChannelName {
    fn parse(name: &str) -> Result<Self, SlackError> {
        if !valid_channel_name(name) {
            return Err(SlackError::Invalid("channel"));
        }
        Ok(Self(name.to_owned()))
    }
}

/// Message text as it goes on the wire: escaped, with any mentions in front.
struct PostText(String);

impl PostText {
    fn plain(text: &str) -> Self {
        Self(escape_text(text))
    }

    fn tagged(user_ids: &[String], text: &str) -> Result<Self, SlackError> {
        if user_ids.is_empty() || user_ids.iter().any(|user_id| !valid_user_id(user_id)) {
            return Err(SlackError::Invalid("user_id"));
        }
        let mentions: Vec<String> = user_ids.iter().map(|id| format!("<@{id}>")).collect();
        Ok(Self(format!(
            "{} {}",
            mentions.join(" "),
            escape_text(text)
        )))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct BotToken(String);

impl BotToken {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for BotToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BotToken")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AppToken(String);

impl AppToken {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AppToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AppToken")
    }
}

#[derive(Clone)]
pub struct SlackConfig {
    pub bot_token: BotToken,
    pub app_token: AppToken,
    pub workspace_id: String,
    pub api_base: String,
    pub request_timeout: Duration,
    pub max_retry_wait: Duration,
    pub reconnect_base: Duration,
    pub reconnect_max: Duration,
    pub stable_after: Duration,
    pub ping_every: Duration,
    pub queue: usize,
    pub allowed_bots: Vec<crate::config::AllowedBot>,
}

impl SlackConfig {
    pub fn new(bot_token: BotToken, app_token: AppToken, workspace_id: String) -> Self {
        Self {
            bot_token,
            app_token,
            workspace_id,
            api_base: "https://slack.com/api".into(),
            request_timeout: Duration::from_secs(30),
            max_retry_wait: Duration::from_secs(30),
            reconnect_base: Duration::from_secs(1),
            reconnect_max: Duration::from_secs(30),
            stable_after: Duration::from_secs(60),
            ping_every: Duration::from_secs(30),
            queue: 1024,
            allowed_bots: Vec::new(),
        }
    }
}

impl fmt::Debug for SlackConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlackConfig")
            .field("bot_token", &"<redacted>")
            .field("app_token", &"<redacted>")
            .field("workspace_id", &self.workspace_id)
            .field("api_base", &self.api_base)
            .field("request_timeout", &self.request_timeout)
            .field("max_retry_wait", &self.max_retry_wait)
            .field("reconnect_base", &self.reconnect_base)
            .field("reconnect_max", &self.reconnect_max)
            .field("stable_after", &self.stable_after)
            .field("ping_every", &self.ping_every)
            .field("queue", &self.queue)
            .field("allowed_bots", &self.allowed_bots)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelProblem {
    Archived,
    NotMember,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlackError {
    Status(u16),
    Transport(&'static str),
    Api(String),
    Invalid(&'static str),
    Channel(ChannelProblem),
}

impl fmt::Display for SlackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "Slack HTTP status {code}"),
            Self::Transport(kind) => write!(f, "Slack transport failure ({kind})"),
            Self::Api(code) => write!(f, "Slack API error ({code})"),
            Self::Invalid(what) => write!(f, "invalid Slack input ({what})"),
            Self::Channel(ChannelProblem::Archived) => f.write_str("Slack channel is archived"),
            Self::Channel(ChannelProblem::NotMember) => {
                f.write_str("Slack bot is not a member of the channel")
            }
        }
    }
}

impl std::error::Error for SlackError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub team_id: String,
    pub user_id: String,
}

#[derive(Clone)]
pub struct Slack {
    config: Arc<SlackConfig>,
    transport: chat_http::Transport,
}

impl Slack {
    pub fn new(config: SlackConfig) -> Self {
        let transport =
            chat_http::Transport::new(config.request_timeout, config.max_retry_wait, |_| None);
        Self {
            config: Arc::new(config),
            transport,
        }
    }

    pub async fn auth_test(&self) -> Result<Identity, SlackError> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.auth_test_blocking())
            .await
            .map_err(|_| SlackError::Transport("task"))?
    }

    pub async fn ensure_channel(&self, name: &str) -> Result<String, SlackError> {
        let name = ChannelName::parse(name)?;
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.ensure_channel_blocking(&name))
            .await
            .map_err(|_| SlackError::Transport("task"))?
    }

    pub async fn send(&self, channel_id: &str, text: &str) -> Result<(), SlackError> {
        if !valid_channel_id(channel_id) {
            return Err(SlackError::Invalid("channel"));
        }
        if text.is_empty() || text.chars().count() > crate::gateway::MAX_CHAT_CHARS {
            return Err(SlackError::Invalid("text"));
        }
        let this = self.clone();
        let channel_id = ChannelId::from(channel_id);
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || {
            this.post_blocking(&channel_id, &PostText::plain(&text))
        })
        .await
        .map_err(|_| SlackError::Transport("task"))?
    }

    pub async fn send_tagged(
        &self,
        channel_id: &str,
        user_ids: &[String],
        text: &str,
    ) -> Result<(), SlackError> {
        let this = self.clone();
        let channel_id = ChannelId::from(channel_id);
        let user_ids = user_ids.to_vec();
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || {
            let text = PostText::tagged(&user_ids, &text)?;
            this.post_blocking(&channel_id, &text)
        })
        .await
        .map_err(|_| SlackError::Transport("task"))?
    }

    pub fn watch(&self) -> Watch {
        Watch::start(self.clone())
    }

    pub(crate) async fn open_connection(&self) -> Result<String, SlackError> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || this.open_connection_blocking())
            .await
            .map_err(|_| SlackError::Transport("task"))?
    }

    fn auth_test_blocking(&self) -> Result<Identity, SlackError> {
        let value = self.call(WebApi::AuthTest, &[])?;
        let team_id = value
            .get("team_id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .ok_or(SlackError::Invalid("response"))?;
        let user_id = value
            .get("user_id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .ok_or(SlackError::Invalid("response"))?;
        Ok(Identity {
            team_id: team_id.to_owned(),
            user_id: user_id.to_owned(),
        })
    }

    fn ensure_channel_blocking(&self, name: &ChannelName) -> Result<String, SlackError> {
        if let Some(id) = self.find_channel_blocking(name)? {
            return Ok(id);
        }
        match self.create_channel_blocking(name) {
            Ok(id) => Ok(id),
            Err(SlackError::Api(code)) if code == "name_taken" => {
                if let Some(id) = self.find_channel_blocking(name)? {
                    return Ok(id);
                }
                self.create_channel_blocking(name)
            }
            Err(error) => Err(error),
        }
    }

    fn channel_page(&self, cursor: Option<&str>) -> Result<Value, SlackError> {
        let mut form = vec![
            ("types", "public_channel"),
            ("exclude_archived", "false"),
            ("limit", "200"),
        ];
        if let Some(next) = cursor {
            form.push(("cursor", next));
        }
        self.call(WebApi::ListChannels, &form)
    }

    fn find_channel_blocking(&self, name: &ChannelName) -> Result<Option<String>, SlackError> {
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_LIST_PAGES {
            let value = self.channel_page(cursor.as_deref())?;
            let channels = value
                .get("channels")
                .and_then(Value::as_array)
                .ok_or(SlackError::Invalid("response"))?;
            for entry in channels {
                if let Some(id) = check_channel_entry(entry, name)? {
                    return Ok(Some(id));
                }
            }
            let Some(next) = next_cursor(&value) else {
                return Ok(None);
            };
            cursor = Some(next);
        }
        Err(SlackError::Invalid("response"))
    }

    fn create_channel_blocking(&self, name: &ChannelName) -> Result<String, SlackError> {
        let value = self.call(
            WebApi::CreateChannel,
            &[("name", name.0.as_str()), ("is_private", "false")],
        )?;
        value
            .get("channel")
            .and_then(|channel| channel.get("id"))
            .and_then(Value::as_str)
            .filter(|id| valid_channel_id(id))
            .map(str::to_owned)
            .ok_or(SlackError::Invalid("response"))
    }

    fn post_blocking(&self, channel: &ChannelId, text: &PostText) -> Result<(), SlackError> {
        let _ = self.call(
            WebApi::PostMessage,
            &[
                ("channel", channel.as_str()),
                ("text", text.0.as_str()),
                ("mrkdwn", "false"),
                ("parse", "none"),
                ("link_names", "false"),
                ("unfurl_links", "false"),
                ("unfurl_media", "false"),
            ],
        )?;
        Ok(())
    }

    fn open_connection_blocking(&self) -> Result<String, SlackError> {
        let value = self.call(WebApi::OpenConnection, &[])?;
        let url = value
            .get("url")
            .and_then(Value::as_str)
            .filter(|url| valid_socket_url(url, &self.config.api_base))
            .ok_or(SlackError::Invalid("response"))?;
        Ok(url.to_owned())
    }

    fn call(&self, api: WebApi, form: &[(&str, &str)]) -> Result<Value, SlackError> {
        let url = format!(
            "{}/{}",
            self.config.api_base.trim_end_matches('/'),
            api.method()
        );
        let authorization = format!("Bearer {}", api.token(&self.config));
        let user_agent = concat!("a2amx/", env!("CARGO_PKG_VERSION"));
        let headers = [
            ("Authorization", authorization.as_str()),
            ("User-Agent", user_agent),
        ];
        let response = self
            .transport
            .request(&url, &headers, &Call::PostForm(form))
            .map_err(|failure| match failure {
                Failure::Status(code) => SlackError::Status(code),
                Failure::Transport(kind) => SlackError::Transport(kind),
            })?;
        let value: Value = serde_json::from_str(&response.body)
            .map_err(|_| SlackError::Transport("response json"))?;
        if !value.is_object() {
            return Err(SlackError::Transport("response json"));
        }
        if value.get("ok").and_then(Value::as_bool) != Some(true) {
            let code = value
                .get("error")
                .and_then(Value::as_str)
                .map(sanitize_api_code)
                .unwrap_or_else(|| "unknown".into());
            return Err(SlackError::Api(code));
        }
        Ok(value)
    }
}

pub fn valid_id(id: &str) -> bool {
    valid_prefixed_id(id, b"TUW")
}

pub fn valid_workspace_id(id: &str) -> bool {
    valid_prefixed_id(id, b"T")
}

pub fn valid_user_id(id: &str) -> bool {
    valid_prefixed_id(id, b"UW")
}

pub fn valid_channel_id(id: &str) -> bool {
    valid_prefixed_id(id, b"C")
}

fn valid_channel_part(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

impl crate::chat::ChatProvider for Slack {
    type Watch = Watch;

    fn name(&self) -> &'static str {
        "Slack"
    }

    fn valid_user_id(&self, id: &str) -> bool {
        valid_user_id(id)
    }

    async fn member_count(&self) -> anyhow::Result<u64> {
        let identity = self.auth_test().await?;
        if identity.team_id != self.config.workspace_id {
            anyhow::bail!(
                "the Slack token belongs to workspace {}, not {}",
                identity.team_id,
                self.config.workspace_id
            );
        }
        // shortcut: the headcount needs users:read; deferred (backlog G18)
        Ok(0)
    }

    async fn ensure_category(&self, name: &str) -> anyhow::Result<CategoryId> {
        if name.is_empty() || name.contains('_') {
            anyhow::bail!("invalid category name");
        }
        Ok(name.into())
    }

    async fn ensure_text_channel(
        &self,
        category: &CategoryId,
        name: &str,
    ) -> anyhow::Result<ChannelId> {
        let category = category.as_str();
        let joined = format!("{category}_{name}");
        if !valid_channel_part(category) || !valid_channel_part(name) || joined.len() > 80 {
            anyhow::bail!(
                "Slack channel name too long or invalid: {joined} (Slack limit is 80 characters)"
            );
        }
        self.ensure_channel(&joined)
            .await
            .map(Into::into)
            .map_err(|error| match error {
                SlackError::Channel(ChannelProblem::Archived | ChannelProblem::NotMember) => {
                    anyhow::anyhow!(
                        "channel {joined}: {error}; unarchive it, or invite the bot with /invite @a2amx"
                    )
                }
                other => anyhow::Error::new(other),
            })
    }

    async fn send(&self, channel: &ChannelId, text: &str) -> anyhow::Result<()> {
        Ok(self.send(channel.as_str(), text).await?)
    }

    async fn send_tagged(
        &self,
        channel: &ChannelId,
        user_ids: &[String],
        text: &str,
    ) -> anyhow::Result<()> {
        Ok(self.send_tagged(channel.as_str(), user_ids, text).await?)
    }

    fn watch(&self) -> Self::Watch {
        self.watch()
    }
}

fn next_cursor(value: &Value) -> Option<String> {
    value
        .get("response_metadata")
        .and_then(|meta| meta.get("next_cursor"))
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_owned)
}

fn check_channel_entry(entry: &Value, name: &ChannelName) -> Result<Option<String>, SlackError> {
    if entry.get("name").and_then(Value::as_str) != Some(name.0.as_str()) {
        return Ok(None);
    }
    let id = entry
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_channel_id(id))
        .ok_or(SlackError::Invalid("response"))?;
    if entry.get("is_archived").and_then(Value::as_bool) == Some(true) {
        return Err(SlackError::Channel(ChannelProblem::Archived));
    }
    if entry.get("is_member").and_then(Value::as_bool) != Some(true) {
        return Err(SlackError::Channel(ChannelProblem::NotMember));
    }
    Ok(Some(id.to_owned()))
}

fn valid_prefixed_id(id: &str, prefixes: &[u8]) -> bool {
    let bytes = id.as_bytes();
    (9..=20).contains(&bytes.len())
        && prefixes.contains(&bytes[0])
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

fn valid_channel_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=80).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
}

fn sanitize_api_code(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if (1..=64).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
    {
        raw.to_owned()
    } else {
        "unknown".into()
    }
}

// Escape &, <, > in one pass so agent output cannot trigger Slack @channel/@here/user pings.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}
