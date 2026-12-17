#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::gateway::{Event, Gateway, Next, UNREACHABLE_LINE};
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, Limits, RemoteMode};
use a2amx::wire::{GatewayAgent, MessageInfo, NewSession, Request, Response};
use common::{
    create_confined_with_team, create_confined_with_token, eventually, gateway as gateway_client,
    issue_and_redeem, issue_code, new_session_request_with_remote, start_confined_daemon,
    start_confined_daemon_with_limits, team_scope,
};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::TempDir;

fn event(channel: &str, message_id: u64, author: &str, text: &str) -> Event {
    Event {
        channel: channel.into(),
        message_id,
        author: author.into(),
        text: text.into(),
        bot: None,
    }
}

struct FakeChat {
    events: Vec<Event>,
    posted: Vec<String>,
}

impl FakeChat {
    fn new(events: Vec<Event>) -> Self {
        Self {
            events,
            posted: Vec::new(),
        }
    }

    async fn pump(&mut self, gateway: &mut Gateway, daemon: &mut Client) -> anyhow::Result<()> {
        let events = std::mem::take(&mut self.events);
        for event in events {
            if let Some(line) = gateway.inbound(daemon, event).await? {
                self.posted.push(line);
            }
        }
        Ok(())
    }
}

fn gateway_state(dir: &Path) -> std::path::PathBuf {
    dir.join("gateway-seen.json")
}

async fn list_messages(admin: &mut Client) -> Vec<MessageInfo> {
    match admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    {
        Response::Messages { messages } => messages,
        response => panic!("expected messages, got {response:?}"),
    }
}

struct Stack {
    fixture: TempDir,
    admin: Client,
    daemon: Daemon,
    dir: TempDir,
}

impl Stack {
    async fn start() -> Option<Self> {
        Self::start_with(Limits::default()).await
    }

    async fn start_with(limits: Limits) -> Option<Self> {
        let (dir, daemon) = start_confined_daemon_with_limits(limits).await?;
        let admin = Client::connect(dir.path()).await.unwrap();
        let fixture = tempfile::tempdir().unwrap();
        Some(Self {
            fixture,
            admin,
            daemon,
            dir,
        })
    }

    async fn pair(&mut self, team: &str) -> Client {
        let mut client = gateway_client(self.dir.path(), self.daemon.addrs()[0]).await;
        issue_and_redeem(&mut self.admin, &mut client, team).await;
        client
    }

    async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}

struct Conversation {
    gateway: Gateway,
    daemon: Client,
}

impl Conversation {
    fn new(stack: &Stack, owner: &str, daemon: Client) -> Self {
        let gateway = Gateway::new(
            gateway_state(stack.dir.path()),
            owner.into(),
            "control".into(),
        )
        .unwrap();
        Self { gateway, daemon }
    }

    async fn say(&mut self, event: Event) -> Option<String> {
        self.gateway.inbound(&mut self.daemon, event).await.unwrap()
    }
}

struct Outbound {
    session: String,
    sender: Client,
}

async fn outbound_agent(stack: &mut Stack, name: &str, team: &str) -> Outbound {
    let (session, token) = create_confined_with_token(
        &mut stack.admin,
        stack.fixture.path(),
        name,
        Some(RemoteMode::Send),
        Some(team_scope(team)),
        Harness::Generic,
        Some(Deliver::Hold),
    )
    .await;
    let sender = Client::connect_addr(stack.daemon.addrs()[0], token.trim())
        .await
        .unwrap();
    Outbound { session, sender }
}

async fn send_to_human(sender: &mut Client, subject: &str, body: &str) -> String {
    match sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: subject.into(),
            message: body.into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        response => panic!("expected accepted, got {response:?}"),
    }
}

async fn expect_held(convo: &mut Conversation, id: &str, address: &str) -> GatewayAgent {
    let Next::NeedChannel { id: held_id, agent } =
        convo.gateway.outbound(&mut convo.daemon).await.unwrap()
    else {
        panic!("expected a held message");
    };
    assert_eq!(held_id, id);
    assert_eq!(agent.address, address);
    agent
}

async fn expect_undeliverable(admin: &mut Client, id: &str) {
    let messages = list_messages(admin).await;
    let message = messages
        .into_iter()
        .find(|message| message.id == id)
        .expect("held message is listed");
    assert_eq!(message.state, "undeliverable");
    assert_eq!(
        message.detail.as_deref(),
        Some("the gateway could not send it")
    );
}

async fn wait_until_exited(state_dir: &Path, session: &str) {
    eventually(|| async {
        let mut explain_client = Client::connect(state_dir).await.unwrap();
        match explain_client
            .request(Request::Explain {
                session: session.to_string(),
            })
            .await
            .unwrap()
        {
            Response::Explain { info } if info.exit_code.is_some() => Some(()),
            _ => None,
        }
    })
    .await;
}

fn mode_of<'a>(agents: &'a [GatewayAgent], name: &str) -> Option<&'a str> {
    agents
        .iter()
        .find(|agent| agent.name == name)
        .map(|agent| agent.mode.as_str())
}

async fn paired_dedup_target() -> Option<(Stack, Conversation)> {
    let mut stack = Stack::start().await?;
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "dedup-target",
        Some(RemoteMode::Both),
        Some(team_scope("dedup-team")),
    )
    .await;
    let daemon_gateway = stack.pair("dedup-team").await;
    let mut convo = Conversation::new(&stack, "paired-owner", daemon_gateway);
    convo
        .gateway
        .bind_channel("agent".into(), "dedup-target@host-a".into())
        .unwrap();
    Some((stack, convo))
}

fn messages_to(messages: &[MessageInfo], address: &str) -> usize {
    messages
        .iter()
        .filter(|message| message.to == address)
        .count()
}

async fn second_message_is_refused(limits: Limits, name: &str, expected: &str) {
    let Some(mut stack) = Stack::start_with(limits).await else {
        return;
    };
    let target = format!("{name}-target");
    let team = format!("{name}-team");
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        &target,
        Some(RemoteMode::Both),
        Some(team_scope(&team)),
    )
    .await;
    let daemon_gateway = stack.pair(&team).await;
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    convo
        .gateway
        .bind_channel(name.into(), format!("{target}@host-a"))
        .unwrap();
    assert_eq!(convo.say(event(name, 1, "owner", "first")).await, None);
    assert_eq!(
        convo
            .say(event(name, 2, "owner", "second"))
            .await
            .as_deref(),
        Some(expected)
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_agents_lists_only_running_confined_leased_remote_agents() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let rows = [
        ("eligible-both", Some(RemoteMode::Both), "eligible-team"),
        ("eligible-send", Some(RemoteMode::Send), "eligible-team"),
        ("no-lease", Some(RemoteMode::Both), "unleased-team"),
        ("no-remote", None, "eligible-team"),
    ];
    for (name, mode, team) in rows {
        create_confined_with_team(
            &mut stack.admin,
            stack.fixture.path(),
            name,
            mode,
            Some(team_scope(team)),
        )
        .await;
    }
    let mut unconfined_request = new_session_request_with_remote(
        Some("unconfined-remote"),
        &["sleep", "30"],
        Some(RemoteMode::Both),
    );
    if let Request::NewSession(NewSession { team, .. }) = &mut unconfined_request {
        team.replace(team_scope("eligible-team"));
    }
    let _unconfined = stack.admin.request(unconfined_request).await.unwrap();
    let exited = match stack
        .admin
        .request(Request::Confine {
            confine: a2amx::confine::ConfineRequest::default(),
            request: Box::new(Request::NewSession(NewSession {
                argv: vec!["sleep".into(), "1".into()],
                cols: 40,
                rows: 10,
                cwd: Some(stack.fixture.path().to_string_lossy().into_owned()),
                name: Some("exited-remote".into()),
                harness: Harness::Generic,
                deliver: Some(Deliver::Hold),
                team: Some(team_scope("eligible-team")),
                remote: Some(RemoteMode::Both),
                ..NewSession::default()
            })),
        })
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("expected exited session creation, got {response:?}"),
    };

    let mut gateway = stack.pair("eligible-team").await;
    wait_until_exited(stack.dir.path(), &exited).await;
    let response = gateway.request(Request::GatewayAgents).await.unwrap();
    let Response::GatewayAgents { agents } = response else {
        panic!("expected gateway agents");
    };
    let addresses: HashSet<_> = agents.iter().map(|agent| agent.address.as_str()).collect();
    assert_eq!(
        addresses,
        HashSet::from(["eligible-both@host-a", "eligible-send@host-a"])
    );
    assert_eq!(mode_of(&agents, "eligible-both"), Some("both"));
    assert_eq!(mode_of(&agents, "eligible-send"), Some("send"));
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_ignores_an_unpaired_author_and_writes_no_state() {
    let Some((stack, mut convo)) = paired_dedup_target().await else {
        return;
    };
    assert_eq!(
        convo
            .say(event("agent", 1, "someone-else", "ignored"))
            .await,
        None
    );
    assert!(!gateway_state(stack.dir.path()).exists());
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_delivers_a_replayed_event_once() {
    let Some((mut stack, mut convo)) = paired_dedup_target().await else {
        return;
    };
    assert_eq!(
        convo.say(event("agent", 1, "paired-owner", "first")).await,
        None
    );
    assert_eq!(
        convo
            .say(event("agent", 1, "paired-owner", "duplicate"))
            .await,
        None
    );
    let messages = list_messages(&mut stack.admin).await;
    assert_eq!(messages_to(&messages, "dedup-target@host-a"), 1);
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_remembers_delivered_events_across_a_restart() {
    let Some((mut stack, mut convo)) = paired_dedup_target().await else {
        return;
    };
    assert_eq!(
        convo.say(event("agent", 1, "paired-owner", "first")).await,
        None
    );

    convo.gateway = Gateway::new(
        gateway_state(stack.dir.path()),
        "paired-owner".into(),
        "control".into(),
    )
    .unwrap();
    convo
        .gateway
        .bind_channel("agent".into(), "dedup-target@host-a".into())
        .unwrap();
    assert_eq!(
        convo
            .say(event("agent", 1, "paired-owner", "replayed"))
            .await,
        None
    );
    let messages = list_messages(&mut stack.admin).await;
    assert_eq!(messages_to(&messages, "dedup-target@host-a"), 1);
    stack.shutdown().await;
}

#[test]
fn gateway_rejects_corrupt_or_oversized_dedup_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = gateway_state(dir.path());
    fs::write(&path, b"not json").unwrap();
    assert!(Gateway::new(path.clone(), "owner".into(), "control".into()).is_err());
    fs::write(&path, vec![b'x'; 1024 * 1024 + 1]).unwrap();
    assert!(Gateway::new(path, "owner".into(), "control".into()).is_err());
}

#[tokio::test]
async fn gateway_routes_each_bound_channel_to_its_own_agent() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "channel-a-agent",
        Some(RemoteMode::Both),
        Some(team_scope("channel-team")),
    )
    .await;
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "channel-b-agent",
        Some(RemoteMode::Both),
        Some(team_scope("channel-team")),
    )
    .await;
    let daemon_gateway = stack.pair("channel-team").await;
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    convo
        .gateway
        .bind_channel("A".into(), "channel-a-agent@host-a".into())
        .unwrap();
    convo
        .gateway
        .bind_channel("B".into(), "channel-b-agent@host-a".into())
        .unwrap();
    assert_eq!(convo.say(event("A", 1, "owner", "to A")).await, None);
    assert_eq!(convo.say(event("B", 1, "owner", "to B")).await, None);
    let messages = list_messages(&mut stack.admin).await;
    assert!(
        messages
            .iter()
            .any(|message| message.to == "channel-a-agent@host-a"
                && message.subject == HUMAN_SUBJECT)
    );
    assert!(
        messages
            .iter()
            .any(|message| message.to == "channel-b-agent@host-a"
                && message.subject == HUMAN_SUBJECT)
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_posts_fixed_lines_for_unbound_and_control_channels() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let _recipient = create_confined_with_team(
        &mut admin,
        fixture.path(),
        "control-target",
        Some(RemoteMode::Both),
        Some(team_scope("control-team")),
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    let code = issue_code(&mut admin, "control-team").await;
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "owner".into(), "control".into()).unwrap();
    assert!(
        gateway
            .bind_channel("control".into(), "control-target@host-a".into())
            .is_err()
    );
    let mut chat = FakeChat::new(vec![
        event("unbound", 1, "owner", "hello"),
        event("control", 1, "owner", "not a code"),
        event("control", 2, "owner", "ABCDEF012345"),
    ]);
    chat.pump(&mut gateway, &mut daemon_gateway).await.unwrap();
    assert_eq!(
        chat.posted,
        [
            "that channel is not linked to a running agent",
            "send the code that a2amx team up printed",
            "send the code that a2amx team up printed",
        ]
    );
    assert_eq!(
        gateway
            .inbound(&mut daemon_gateway, event("control", 3, "owner", &code))
            .await
            .unwrap()
            .as_deref(),
        Some("remote messaging is on")
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_maps_daemon_refusals_without_copying_daemon_text() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "send-only-target",
        Some(RemoteMode::Send),
        Some(team_scope("refusal-team")),
    )
    .await;
    let daemon_gateway = stack.pair("refusal-team").await;
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    convo
        .gateway
        .bind_channel("not-permitted".into(), "send-only-target@host-a".into())
        .unwrap();
    convo
        .gateway
        .bind_channel("unknown".into(), "missing@host-a".into())
        .unwrap();
    convo
        .gateway
        .bind_channel("invalid".into(), "send-only-target@host-a".into())
        .unwrap();
    convo
        .gateway
        .bind_channel("too-large".into(), "send-only-target@host-a".into())
        .unwrap();

    assert_eq!(
        convo
            .say(event("not-permitted", 1, "owner", "text"))
            .await
            .as_deref(),
        Some("that agent is not taking messages from you")
    );
    assert_eq!(
        convo
            .say(event("unknown", 1, "owner", "text"))
            .await
            .as_deref(),
        Some("that agent is not running")
    );
    assert_eq!(
        convo.say(event("invalid", 1, "owner", "")).await.as_deref(),
        Some("the message could not be delivered")
    );
    assert_eq!(
        convo
            .say(event("too-large", 1, "owner", &"x".repeat(8_001)))
            .await
            .as_deref(),
        Some("that message is too long")
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_maps_the_rate_limit_refusal() {
    let limits = Limits {
        human_inbound_per_minute: 1,
        ..Default::default()
    };
    second_message_is_refused(limits, "rate", "too many messages, wait a minute").await;
}

#[tokio::test]
async fn gateway_maps_the_pending_queue_refusal() {
    let limits = Limits {
        max_pending_per_recipient: 1,
        ..Default::default()
    };
    second_message_is_refused(limits, "queue", "that agent has too many unread messages").await;
}

#[tokio::test]
async fn gateway_maps_an_exited_recipient_refusal() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let exited = create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "exited-target",
        Some(RemoteMode::Both),
        Some(team_scope("exited-team")),
    )
    .await;
    let daemon_gateway = stack.pair("exited-team").await;
    assert!(matches!(
        stack
            .admin
            .request(Request::Kill {
                session: exited,
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    ));
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    convo
        .gateway
        .bind_channel("exited".into(), "exited-target@host-a".into())
        .unwrap();
    assert_eq!(
        convo
            .say(event("exited", 1, "owner", "text"))
            .await
            .as_deref(),
        Some("that agent is not running")
    );
    stack.shutdown().await;
}
#[tokio::test]
async fn gateway_persists_before_reporting_daemon_unreachable() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let address = daemon.addrs()[0];
    let mut daemon_gateway = gateway_client(dir.path(), address).await;
    let state_path = gateway_state(dir.path());
    let mut gateway = Gateway::new(state_path.clone(), "owner".into(), "control".into()).unwrap();
    daemon.shutdown().await.unwrap();
    assert!(
        gateway
            .inbound(
                &mut daemon_gateway,
                event("control", 1, "owner", "000000000000"),
            )
            .await
            .is_err()
    );
    let mut restarted = Gateway::new(state_path, "owner".into(), "control".into()).unwrap();
    assert_eq!(
        restarted
            .inbound(
                &mut daemon_gateway,
                event("control", 1, "owner", "000000000000")
            )
            .await
            .unwrap(),
        None
    );
    assert_eq!(UNREACHABLE_LINE, "a2amx is not reachable right now");
}

#[tokio::test]
async fn gateway_state_file_is_owner_only_after_write() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    let path = gateway_state(dir.path());
    let mut gateway = Gateway::new(path.clone(), "owner".into(), "control".into()).unwrap();
    assert_eq!(
        gateway
            .inbound(
                &mut daemon_gateway,
                event("control", 1, "owner", "000000000000")
            )
            .await
            .unwrap()
            .as_deref(),
        Some("that code is not valid")
    );
    let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_fetches_outbound_and_holds_until_channel_binding() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut out = outbound_agent(&mut stack, "outbound-agent", "outbound-team").await;
    let daemon_gateway = stack.pair("outbound-team").await;
    let id = send_to_human(&mut out.sender, "Question", "first line\nsecond line").await;
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    let Next::NeedChannel { id: held_id, agent } =
        convo.gateway.outbound(&mut convo.daemon).await.unwrap()
    else {
        panic!("expected channel request");
    };
    assert_eq!(held_id, id);
    convo
        .gateway
        .bind_channel("outbound".into(), agent.address.clone())
        .unwrap();
    let Next::Send(outbound) = convo.gateway.outbound(&mut convo.daemon).await.unwrap() else {
        panic!("expected outbound send");
    };
    assert_eq!(outbound.id, id);
    assert_eq!(outbound.channel, "outbound");
    assert_eq!(
        outbound.pieces.join(""),
        "**Question**\nfirst line\nsecond line"
    );
    convo
        .gateway
        .outbound_done(&mut convo.daemon, &outbound.id, true)
        .await
        .unwrap();
    assert!(matches!(
        convo.gateway.outbound(&mut convo.daemon).await.unwrap(),
        Next::Idle
    ));
    let _ = out.session;
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_give_up_drops_held_message_and_next_fetch_is_idle() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut out = outbound_agent(&mut stack, "give-up-agent", "give-up-team").await;
    let daemon_gateway = stack.pair("give-up-team").await;
    let id = send_to_human(&mut out.sender, HUMAN_SUBJECT, "give up").await;
    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    expect_held(&mut convo, &id, "give-up-agent@host-a").await;
    convo
        .gateway
        .outbound_done(&mut convo.daemon, &id, false)
        .await
        .unwrap();
    expect_undeliverable(&mut stack.admin, &id).await;
    assert!(matches!(
        convo.gateway.outbound(&mut convo.daemon).await.unwrap(),
        Next::Idle
    ));
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_reports_unlisted_messages_as_undeliverable() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut out = outbound_agent(&mut stack, "unlisted-agent", "unlisted-team").await;
    let daemon_gateway = stack.pair("unlisted-team").await;
    let id = send_to_human(&mut out.sender, HUMAN_SUBJECT, "unlisted").await;

    let mut convo = Conversation::new(&stack, "owner", daemon_gateway);
    expect_held(&mut convo, &id, "unlisted-agent@host-a").await;
    assert!(matches!(
        stack
            .admin
            .request(Request::Kill {
                session: out.session,
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    ));
    assert!(matches!(
        convo.gateway.outbound(&mut convo.daemon).await.unwrap(),
        Next::Idle
    ));
    expect_undeliverable(&mut stack.admin, &id).await;
    stack.shutdown().await;
}

#[test]
fn gateway_rejects_control_binding() {
    let dir = tempfile::tempdir().unwrap();
    let path = gateway_state(dir.path());
    let mut gateway = Gateway::new(path, "owner".into(), "control".into()).unwrap();
    assert!(gateway.channel_for("none").is_none());
    assert!(
        gateway
            .bind_channel("control".into(), "agent@host-a".into())
            .is_err()
    );
}

#[tokio::test]
async fn gateway_ignores_a_bot_event_even_from_the_paired_author() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    create_confined_with_team(
        &mut stack.admin,
        stack.fixture.path(),
        "bot-filter-target",
        Some(RemoteMode::Both),
        Some(team_scope("bot-filter-team")),
    )
    .await;
    let daemon_gateway = stack.pair("bot-filter-team").await;
    let mut convo = Conversation::new(&stack, "paired-owner", daemon_gateway);
    convo
        .gateway
        .bind_channel("agent".into(), "bot-filter-target@host-a".into())
        .unwrap();
    let mut bot_event = event("agent", 1, "paired-owner", "ignored");
    bot_event.bot = Some("assistant".into());

    assert_eq!(convo.say(bot_event).await, None);
    assert!(!gateway_state(stack.dir.path()).exists());
    assert!(list_messages(&mut stack.admin).await.is_empty());
    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_control_channel_rejects_near_miss_lease_codes() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "owner".into(), "control".into()).unwrap();
    for (message_id, text) in [(1, "0123456789abc"), (2, "00000000000g")] {
        assert_eq!(
            gateway
                .inbound(
                    &mut daemon_gateway,
                    event("control", message_id, "owner", text),
                )
                .await
                .unwrap()
                .as_deref(),
            Some("send the code that a2amx team up printed")
        );
    }
    daemon.shutdown().await.unwrap();
}
