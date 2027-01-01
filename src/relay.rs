use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use tokio::time::{self, MissedTickBehavior};

use crate::chat::{ChatProvider, ChatWatch};
use crate::client::Client;
use crate::daemon::random_hex;
use crate::gateway::{CategoryId, ChannelId, Event, Gateway, Next, Tagged, UNREACHABLE_LINE};
use crate::relay_files::{self, Loaded, Pairing};
use crate::wire::GatewayAgent;

pub struct Io {
    pub stop: Pin<Box<dyn Future<Output = ()> + Send>>,
    pub pair: Option<PairIo>,
}

pub struct PairIo {
    pub announce: Box<dyn Fn(&str) + Send>,
    pub confirm: Box<dyn FnMut(&str) -> bool + Send>,
}
pub fn load(home: &std::path::Path) -> anyhow::Result<Loaded> {
    relay_files::load(home)
}

pub async fn run<P: ChatProvider>(loaded: Loaded, chat: P, mut io: Io) -> anyhow::Result<()> {
    let daemon = Client::connect_gateway(&loaded.layout).await?;
    let mut control = connect_control(&loaded, &chat).await?;
    let paired_author = match io.pair.take() {
        Some(mut pair_io) => {
            let pairing = pair(&loaded, &chat, &mut control, &mut pair_io).await?;
            (pair_io.announce)(&format!(
                "paired with {} account {}; starting the gateway (Ctrl-C stops it)",
                chat.name(),
                pairing.user_id
            ));
            pairing.user_id
        }
        None => stored_author(&loaded)?,
    };

    let state_path = loaded.layout.seen();
    let allowed_bots = loaded
        .config
        .allowed_bots
        .iter()
        .map(|bot| (bot.name.clone(), bot.user_id.clone()));
    let away_tag_bots: Vec<String> = loaded
        .config
        .away_tag_bots
        .iter()
        .filter_map(|name| {
            loaded
                .config
                .allowed_bots
                .iter()
                .find(|bot| bot.name == *name)
                .map(|bot| bot.user_id.clone())
        })
        .collect();
    let mut relay = Relay {
        layout: loaded.layout.clone(),
        paired_author: paired_author.clone(),
        daemon,
        chat,
        gateway: Gateway::new(state_path, paired_author, control.id)?
            .with_allowed_bots(allowed_bots)
            .with_away_tags(loaded.config.away_tag, away_tag_bots),
        config: loaded.config,
        category_ids: HashMap::new(),
        channel_ids: HashMap::new(),
        paused: false,
        broken: false,
        next_reconnect: Instant::now(),
    };
    relay.initial_sync().await;
    // The launcher waits for this exact plain line before reporting a background gateway ready.
    eprintln!("gateway ready");
    relay.serve(control.watch, io.stop).await
}

fn stored_author(loaded: &Loaded) -> anyhow::Result<String> {
    loaded
        .pairing
        .as_ref()
        .map(|pairing| pairing.user_id.clone())
        .ok_or_else(|| anyhow!("not paired; run with --pair"))
}

pub async fn pair_only<P: ChatProvider>(
    loaded: Loaded,
    chat: P,
    mut io: PairIo,
) -> anyhow::Result<()> {
    let _ = Client::connect_gateway(&loaded.layout).await?;
    let mut control = connect_control(&loaded, &chat).await?;
    let pairing = pair(&loaded, &chat, &mut control, &mut io).await?;
    (io.announce)(&format!(
        "paired with {} account {}; starting the gateway in the background",
        chat.name(),
        pairing.user_id
    ));
    Ok(())
}

struct ControlChannel<W> {
    id: ChannelId,
    watch: W,
}

async fn connect_control<P: ChatProvider>(
    loaded: &Loaded,
    chat: &P,
) -> anyhow::Result<ControlChannel<P::Watch>> {
    let members = chat.member_count().await?;
    if members > loaded.config.max_members {
        bail!(
            "server has {} members, the limit is {}",
            members,
            loaded.config.max_members
        );
    }
    let control_category = chat
        .ensure_category(&loaded.config.control_category)
        .await
        .context("ensure control category")?;
    let control_channel = chat
        .ensure_text_channel(&control_category, &loaded.config.control_channel)
        .await
        .context("ensure control channel")?;
    let watch = chat.watch();
    Ok(ControlChannel {
        id: control_channel,
        watch,
    })
}

struct Relay<P: ChatProvider> {
    layout: crate::layout::Layout,
    paired_author: String,
    daemon: Client,
    chat: P,
    gateway: Gateway,
    config: crate::config::GatewaySettings,
    category_ids: HashMap<String, CategoryId>,
    channel_ids: HashMap<String, ChannelId>,
    paused: bool,
    broken: bool,
    next_reconnect: Instant,
}

impl<P: ChatProvider> Relay<P> {
    async fn initial_sync(&mut self) {
        if let Err(error) = self.sync().await {
            // Section 2.5: a daemon outage during startup leaves the relay alive and broken,
            // rebuilt by the reconnect path at the next tick; only the local setup in
            // `run` before this sync ends the run.
            tracing::warn!(%error, "initial gateway sync failed");
            self.mark_broken();
        }
    }

    async fn serve(
        &mut self,
        mut watch: P::Watch,
        mut stop: Pin<Box<dyn Future<Output = ()> + Send>>,
    ) -> anyhow::Result<()> {
        let mut sync_tick = time::interval(self.config.sync);
        let mut idle_tick = time::interval(self.config.idle);
        let mut member_tick = time::interval(self.config.member_check);
        sync_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        idle_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        member_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                result = watch.recv() => match result {
                    Ok(event) => self.event(event).await,
                    Err(error) => bail!("{} gateway stopped: {error}", self.chat.name()),
                },
                _ = sync_tick.tick() => self.sync_tick().await,
                _ = idle_tick.tick() => self.idle_tick().await,
                _ = member_tick.tick() => self.member_check().await,
                _ = stop.as_mut() => return Ok(()),
            }
        }
    }

    async fn sync_tick(&mut self) {
        self.reconnect_if_due().await;
        // A failed daemon call marks the connection broken; the loop
        // keeps running and reconnects at the next tick.
        if self.is_serving()
            && let Err(error) = self.sync().await
        {
            self.mark_broken();
            tracing::warn!(%error, "gw sync failed; marking daemon broken");
        }
    }

    async fn idle_tick(&mut self) {
        self.reconnect_if_due().await;
        if self.is_serving()
            && let Err(error) = self.pump().await
        {
            self.mark_broken();
            tracing::warn!(%error, "gw pump failed; marking daemon broken");
        }
    }

    fn is_serving(&self) -> bool {
        !self.paused && !self.broken
    }

    fn mark_broken(&mut self) {
        self.broken = true;
        self.next_reconnect = Instant::now() + self.config.reconnect;
    }

    async fn reconnect_if_due(&mut self) {
        if !self.broken || Instant::now() < self.next_reconnect {
            return;
        }
        match Client::connect_gateway(&self.layout).await {
            Ok(client) => {
                self.daemon = client;
                self.broken = false;
            }
            Err(error) => {
                tracing::warn!(%error, "a2amx daemon reconnect failed");
                self.next_reconnect = Instant::now() + self.config.reconnect;
            }
        }
    }

    async fn event(&mut self, event: Event) {
        if self.paused {
            return;
        }
        if event.bot.is_some() {
            self.bot_event(event).await;
        } else {
            self.human_event(event).await;
        }
    }

    async fn bot_event(&mut self, event: Event) {
        if !self.broken {
            match self
                .gateway
                .inbound_bot(&mut self.daemon, event.clone())
                .await
            {
                Ok(reply) => {
                    if let Some(tagged) = reply {
                        self.post_tagged(&event.channel, &tagged).await;
                    }
                    return;
                }
                Err(error) => {
                    self.mark_broken();
                    tracing::warn!(%error, "daemon bot inbound request failed");
                }
            }
        }
        // Daemon is already down or the inbound request just failed.
        if let Some(tagged) = self
            .gateway
            .bot_notice(&event, UNREACHABLE_LINE, Instant::now())
        {
            self.post_tagged(&event.channel, &tagged).await;
        }
    }

    async fn human_event(&mut self, event: Event) {
        if !self.broken {
            match self.gateway.inbound(&mut self.daemon, event.clone()).await {
                Ok(reply) => {
                    if let Some(line) = reply {
                        self.post_line(&event.channel, &line).await;
                    }
                    return;
                }
                Err(error) => {
                    self.mark_broken();
                    tracing::warn!(%error, "daemon inbound request failed");
                }
            }
        }
        // Only guard on the broken path; `Gateway::inbound` filters strangers before any daemon call.
        if event.author == self.paired_author {
            self.post_line(&event.channel, UNREACHABLE_LINE).await;
        }
    }

    async fn post_line(&self, channel: &ChannelId, line: &str) {
        if let Err(error) = self.chat.send(channel, line).await {
            tracing::warn!(%error, provider = self.chat.name(), "chat reply failed");
        }
    }

    async fn post_tagged(&self, channel: &ChannelId, tagged: &Tagged) {
        if let Err(error) = self
            .chat
            .send_tagged(channel, std::slice::from_ref(&tagged.user_id), &tagged.text)
            .await
        {
            tracing::warn!(%error, provider = self.chat.name(), "chat tagged reply failed");
        }
    }

    async fn sync(&mut self) -> anyhow::Result<()> {
        let agents = self.gateway.agents(&mut self.daemon).await?;
        let mut listed = HashSet::new();
        for agent in &agents {
            listed.insert(agent.address.clone());
            let category = self.ensure_category(&agent.team).await?;
            let channel = self.ensure_channel(agent, &category).await?;
            self.gateway.bind_channel(channel, agent.address.clone())?;
        }
        let stale: Vec<_> = self
            .channel_ids
            .iter()
            .filter(|(address, _)| !listed.contains(*address))
            .map(|(_, channel)| channel.clone())
            .collect();
        for channel in stale {
            self.gateway.unbind_channel(&channel);
        }
        self.channel_ids
            .retain(|address, _| listed.contains(address));
        Ok(())
    }

    async fn ensure_category(&mut self, team: &str) -> anyhow::Result<CategoryId> {
        if let Some(id) = self.category_ids.get(team) {
            return Ok(id.clone());
        }
        let id = self.chat.ensure_category(team).await?;
        self.category_ids.insert(team.to_owned(), id.clone());
        Ok(id)
    }

    async fn ensure_channel(
        &mut self,
        agent: &GatewayAgent,
        category: &CategoryId,
    ) -> anyhow::Result<ChannelId> {
        if let Some(id) = self.channel_ids.get(&agent.address) {
            return Ok(id.clone());
        }
        let id = self.chat.ensure_text_channel(category, &agent.name).await?;
        self.channel_ids.insert(agent.address.clone(), id.clone());
        Ok(id)
    }

    async fn pump(&mut self) -> anyhow::Result<()> {
        loop {
            match self.gateway.outbound(&mut self.daemon).await? {
                Next::Idle => return Ok(()),
                Next::Send(outbound) => {
                    let sent = self
                        .send_pieces(&outbound.channel, &outbound.tags, &outbound.pieces)
                        .await;
                    self.gateway
                        .outbound_done(&mut self.daemon, &outbound.id, sent)
                        .await?;
                }
                Next::NeedChannel { id, agent } => {
                    let result = async {
                        let category = self.ensure_category(&agent.team).await?;
                        let channel = self.ensure_channel(&agent, &category).await?;
                        self.gateway.bind_channel(channel, agent.address.clone())?;
                        Ok::<(), anyhow::Error>(())
                    }
                    .await;
                    if result.is_err() {
                        self.gateway
                            .outbound_done(&mut self.daemon, &id, false)
                            .await?;
                    }
                }
            }
        }
    }

    async fn send_pieces(&self, channel: &ChannelId, tags: &[String], pieces: &[String]) -> bool {
        for piece in pieces {
            let result = if tags.is_empty() {
                self.chat.send(channel, piece).await
            } else {
                self.chat.send_tagged(channel, tags, piece).await
            };
            if let Err(error) = result {
                tracing::warn!(%error, provider = self.chat.name(), "chat outbound post failed");
                return false;
            }
        }
        true
    }

    async fn member_check(&mut self) {
        let Ok(count) = self.chat.member_count().await else {
            return;
        };
        if count > self.config.max_members {
            if !self.paused {
                eprintln!(
                    "server has {} members, the limit is {}; pausing",
                    count, self.config.max_members
                );
            }
            self.paused = true;
        } else {
            self.paused = false;
        }
    }
}

async fn pair<P: ChatProvider>(
    loaded: &Loaded,
    chat: &P,
    control: &mut ControlChannel<P::Watch>,
    io: &mut PairIo,
) -> anyhow::Result<Pairing> {
    let name = chat.name();
    if let Some(old) = &loaded.pairing {
        (io.announce)(&format!(
            "warning: this gateway is already paired with {name} account {} in server {}; confirming a new pairing replaces it, and the old account can no longer message your agents",
            old.user_id, old.workspace_id
        ));
    }
    let code = random_hex::<6>()?;
    (io.announce)(&format!("post this code in the control channel: {code}"));
    let author = await_code(name, control, &code).await?;
    if !chat.valid_user_id(&author) {
        bail!("pairing refused: the message author is not a {name} user ID");
    }
    let prompt = match &loaded.pairing {
        Some(old) => format!(
            "replace {name} account {} with {}? [y/N]",
            old.user_id, author
        ),
        None => format!("bind {name} account {author}? [y/N]"),
    };
    let mut confirm = std::mem::replace(&mut io.confirm, Box::new(|_| false));
    let accepted = tokio::task::spawn_blocking(move || confirm(&prompt)).await?;
    if !accepted {
        bail!("pairing not confirmed");
    }
    let pairing = Pairing {
        workspace_id: loaded.workspace_id.clone(),
        user_id: author,
    };
    relay_files::write_pairing(loaded.layout.root(), loaded.provider(), &pairing)?;
    Ok(pairing)
}

async fn await_code<W: ChatWatch>(
    name: &str,
    control: &mut ControlChannel<W>,
    code: &str,
) -> anyhow::Result<String> {
    time::timeout(Duration::from_secs(10 * 60), async {
        loop {
            match control.watch.recv().await {
                Ok(event) if event.channel == control.id && event.text.trim() == code => {
                    break Ok(event.author);
                }
                Ok(_) => continue,
                Err(error) => break Err(anyhow!("{name} gateway stopped: {error}")),
            }
        }
    })
    .await
    .map_err(|_| anyhow!("pairing timed out"))?
}
