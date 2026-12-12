use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, AtomicUsize, Ordering},
};

use a2amx::chat::{ChatProvider, ChatWatch};
use a2amx::gateway::Event;
use tokio::sync::{mpsc, oneshot};

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Call {
    EnsureCategory(String),
    EnsureTextChannel {
        category: String,
        name: String,
    },
    Send {
        channel: String,
        text: String,
    },
    SendTagged {
        channel: String,
        user_ids: Vec<String>,
        text: String,
    },
}

#[derive(Clone)]
pub(super) struct StubProvider {
    name: &'static str,
    accept_user_id: bool,
    fail_send_on: Option<usize>,
    send_count: Arc<AtomicUsize>,
    member_count: Arc<AtomicU64>,
    member_count_checks: Arc<AtomicUsize>,
    calls: Arc<Mutex<Vec<Call>>>,
    rx: Arc<Mutex<Option<mpsc::Receiver<anyhow::Result<Event>>>>>,
}

pub(super) struct StubWatch {
    rx: mpsc::Receiver<anyhow::Result<Event>>,
}

impl StubProvider {
    pub(super) fn new(
        name: &'static str,
        accept_user_id: bool,
    ) -> (Self, mpsc::Sender<anyhow::Result<Event>>) {
        let (tx, rx) = mpsc::channel(16);
        (
            Self {
                name,
                accept_user_id,
                fail_send_on: None,
                send_count: Arc::new(AtomicUsize::new(0)),
                member_count: Arc::new(AtomicU64::new(2)),
                member_count_checks: Arc::new(AtomicUsize::new(0)),
                calls: Arc::new(Mutex::new(Vec::new())),
                rx: Arc::new(Mutex::new(Some(rx))),
            },
            tx,
        )
    }

    pub(super) fn fail_send_on(mut self, nth: usize) -> Self {
        self.fail_send_on = Some(nth);
        self
    }

    pub(super) fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    pub(super) fn set_member_count(&self, count: u64) {
        self.member_count.store(count, Ordering::SeqCst);
    }

    pub(super) fn member_count_checks(&self) -> usize {
        self.member_count_checks.load(Ordering::SeqCst)
    }
}

impl ChatWatch for StubWatch {
    async fn recv(&mut self) -> anyhow::Result<Event> {
        self.rx
            .recv()
            .await
            .unwrap_or_else(|| Err(anyhow::anyhow!("stub watch closed")))
    }
}

impl ChatProvider for StubProvider {
    type Watch = StubWatch;

    fn name(&self) -> &'static str {
        self.name
    }

    fn valid_user_id(&self, id: &str) -> bool {
        self.accept_user_id && !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
    }

    async fn member_count(&self) -> anyhow::Result<u64> {
        self.member_count_checks.fetch_add(1, Ordering::SeqCst);
        Ok(self.member_count.load(Ordering::SeqCst))
    }

    async fn ensure_category(&self, name: &str) -> anyhow::Result<String> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::EnsureCategory(name.to_owned()));
        Ok(format!("cat:{name}"))
    }

    async fn ensure_text_channel(&self, category: &str, name: &str) -> anyhow::Result<String> {
        self.calls.lock().unwrap().push(Call::EnsureTextChannel {
            category: category.to_owned(),
            name: name.to_owned(),
        });
        Ok(format!("chan:{category}:{name}"))
    }

    async fn send(&self, channel: &str, text: &str) -> anyhow::Result<()> {
        let attempt = self.send_count.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_send_on == Some(attempt) {
            return Err(anyhow::anyhow!("stub send failure on call {attempt}"));
        }
        self.calls.lock().unwrap().push(Call::Send {
            channel: channel.to_owned(),
            text: text.to_owned(),
        });
        Ok(())
    }

    async fn send_tagged(
        &self,
        channel: &str,
        user_ids: &[String],
        text: &str,
    ) -> anyhow::Result<()> {
        let attempt = self.send_count.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_send_on == Some(attempt) {
            return Err(anyhow::anyhow!("stub send failure on call {attempt}"));
        }
        self.calls.lock().unwrap().push(Call::SendTagged {
            channel: channel.to_owned(),
            user_ids: user_ids.to_vec(),
            text: text.to_owned(),
        });
        Ok(())
    }

    fn watch(&self) -> Self::Watch {
        let rx = self
            .rx
            .lock()
            .unwrap()
            .take()
            .expect("StubProvider::watch called more than once");
        StubWatch { rx }
    }
}

struct PairingCapture {
    io: a2amx::relay::PairIo,
    announcements: Arc<Mutex<Vec<String>>>,
    prompts: Arc<Mutex<Vec<String>>>,
}

fn pairing_io(
    loaded: &Loaded,
    tx: mpsc::Sender<anyhow::Result<Event>>,
    author: &'static str,
    stop_tx: Option<oneshot::Sender<()>>,
) -> PairingCapture {
    let control_channel = format!(
        "chan:cat:{}:{}",
        loaded.config.control_category, loaded.config.control_channel
    );
    let announcements = Arc::new(Mutex::new(Vec::<String>::new()));
    let prompts = Arc::new(Mutex::new(Vec::<String>::new()));
    let announcements_for_io = Arc::clone(&announcements);
    let prompts_for_io = Arc::clone(&prompts);
    let stop_tx = Mutex::new(stop_tx);
    let io = a2amx::relay::PairIo {
        announce: Box::new(move |line| {
            announcements_for_io.lock().unwrap().push(line.to_owned());
            if let Some(code) = line.strip_prefix("post this code in the control channel: ") {
                let _ = tx.try_send(Ok(Event {
                    channel: control_channel.clone(),
                    message_id: 1,
                    author: author.into(),
                    text: code.to_owned(),
                    bot: None,
                }));
            }
            if line.contains("paired with")
                && let Some(tx) = stop_tx.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
        }),
        confirm: Box::new(move |prompt| {
            prompts_for_io.lock().unwrap().push(prompt.to_owned());
            true
        }),
    };
    PairingCapture {
        io,
        announcements,
        prompts,
    }
}

struct SeamFixture {
    _home: tempfile::TempDir,
    _fixture: tempfile::TempDir,
    daemon: a2amx::daemon::Daemon,
    agent: a2amx::client::Client,
    stub: StubProvider,
    _tx: mpsc::Sender<anyhow::Result<Event>>,
    channel: String,
    stop_tx: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl SeamFixture {
    async fn start(team: &str, agent_name: &str, fail_send_on: Option<usize>) -> Option<Self> {
        let (home, daemon) = common::start_confined_daemon().await?;
        let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
        let fixture = tempdir().unwrap();
        let (_session, token) = common::create_confined_with_token(
            &mut admin,
            fixture.path(),
            agent_name,
            Some(RemoteMode::Both),
            Some(common::team_scope(team)),
            a2amx::harness::Harness::Generic,
            Some(a2amx::harness::Deliver::Hold),
        )
        .await;
        let mut gw = common::gateway(home.path(), daemon.addrs()[0]).await;
        common::issue_and_redeem(&mut admin, &mut gw, team).await;
        valid_gateway(home.path());
        write_file(
            &home.path().join("config/gateway.toml"),
            "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
            0o600,
        );
        relay_files::write_pairing(
            home.path(),
            a2amx::config::Provider::Discord,
            &relay_files::Pairing {
                workspace_id: "123".into(),
                user_id: "456".into(),
            },
        )
        .unwrap();
        let loaded = relay_files::load(home.path()).unwrap();
        let (stub, tx) = StubProvider::new("Stubchat", true);
        let stub = match fail_send_on {
            Some(nth) => stub.fail_send_on(nth),
            None => stub,
        };
        let (stop_tx, stop_rx) = oneshot::channel();
        let task = tokio::spawn(run(
            loaded,
            stub.clone(),
            Io {
                stop: Box::pin(async move {
                    let _ = stop_rx.await;
                }),
                pair: None,
            },
        ));
        eventually(|| async {
            let calls = stub.calls();
            (calls.contains(&Call::EnsureCategory(team.into()))
                && calls.contains(&Call::EnsureTextChannel {
                    category: format!("cat:{team}"),
                    name: agent_name.into(),
                }))
            .then_some(())
        })
        .await;
        let agent = a2amx::client::Client::connect_addr(daemon.addrs()[0], &token)
            .await
            .unwrap();
        Some(Self {
            _home: home,
            _fixture: fixture,
            daemon,
            agent,
            stub,
            _tx: tx,
            channel: format!("chan:cat:{team}:{agent_name}"),
            stop_tx,
            task,
        })
    }

    async fn send_long(&mut self, subject: &str, body_len: usize) -> String {
        match self
            .agent
            .request(Request::SendMessage {
                to: "human:owner".into(),
                subject: subject.into(),
                message: "a".repeat(body_len),
            })
            .await
            .unwrap()
        {
            Response::Accepted { id, .. } => id,
            response => panic!("unexpected send response: {response:?}"),
        }
    }

    async fn wait_for_state(&mut self, outbound_id: &str, expected: &str) {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if matches!(
                    self.agent
                        .request(Request::MessageStatus {
                            id: outbound_id.to_owned(),
                        })
                        .await
                        .unwrap(),
                    Response::Status { message } if message.state == expected
                ) {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    fn sent_to_channel(&self) -> Vec<String> {
        self.stub
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Send { channel, text } if channel == self.channel => Some(text),
                _ => None,
            })
            .collect()
    }

    async fn finish(self) {
        let _ = self.stop_tx.send(());
        assert!(settled(self.task).await.is_ok());
        self.daemon.shutdown().await.unwrap();
    }
}

#[tokio::test]
async fn relay_uses_the_providers_name_in_pairing_lines() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    let capture = pairing_io(&loaded, tx, "789", None);

    let task = tokio::spawn(pair_only(loaded, stub, capture.io));

    assert!(settled(task).await.is_ok());
    let lines = capture.announcements.lock().unwrap().clone();
    assert!(lines.iter().any(|line| line.contains("Stubchat account")));
    assert!(!lines.iter().any(|line| line.contains("Discord")));
    let confirm_lines = capture.prompts.lock().unwrap().clone();
    assert!(
        confirm_lines
            .iter()
            .any(|line| line.contains("Stubchat account"))
    );
    assert!(!confirm_lines.iter().any(|line| line.contains("Discord")));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn relay_uses_the_providers_name_in_a_fatal_watch_error() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Discord,
        &relay_files::Pairing {
            workspace_id: "123".into(),
            user_id: "456".into(),
        },
    )
    .unwrap();
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    tx.send(Err(anyhow::anyhow!("fatal watch failure")))
        .await
        .unwrap();

    let task = tokio::spawn(run(
        loaded,
        stub,
        Io {
            stop: Box::pin(std::future::pending()),
            pair: None,
        },
    ));

    let error = settled(task).await.unwrap_err().to_string();
    assert!(
        error.contains("Stubchat gateway stopped:"),
        "unexpected error: {error}"
    );
    assert!(!error.contains("Discord"), "unexpected Discord in: {error}");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pairing_asks_the_provider_whether_the_author_is_a_user_id() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", false);
    let capture = pairing_io(&loaded, tx, "789", None);

    let task = tokio::spawn(pair_only(loaded, stub, capture.io));

    let error = settled(task).await.unwrap_err().to_string();
    assert!(
        error.contains("not a Stubchat user ID"),
        "unexpected error: {error}"
    );
    assert!(!home.path().join("state/gateway/pairing.json").exists());
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_syncs_channels_and_sends_through_the_provider() {
    let Some(mut seam) = SeamFixture::start("seam-team", "seam-agent", None).await else {
        return;
    };
    let outbound_id = seam.send_long("Seam", 2050).await;

    eventually(|| async {
        let sent = seam.sent_to_channel();
        (sent.len() >= 3).then_some(sent)
    })
    .await;
    seam.wait_for_state(&outbound_id, "submitted").await;

    let sent_to_agent = seam.sent_to_channel();
    assert_eq!(
        sent_to_agent.len(),
        3,
        "expected 3 pieces, got: {sent_to_agent:?}"
    );
    seam.finish().await;
}

#[tokio::test]
async fn already_paired_warning_and_replace_prompt_use_the_providers_name() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Discord,
        &relay_files::Pairing {
            workspace_id: "123".into(),
            user_id: "456".into(),
        },
    )
    .unwrap();
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    let capture = pairing_io(&loaded, tx, "789", None);

    let task = tokio::spawn(pair_only(loaded, stub, capture.io));

    assert!(settled(task).await.is_ok());
    let lines = capture.announcements.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("already paired with Stubchat account 456")),
        "unexpected announcements: {lines:?}"
    );
    assert!(!lines.iter().any(|line| line.contains("Discord")));
    let confirm_lines = capture.prompts.lock().unwrap().clone();
    assert_eq!(
        confirm_lines,
        vec!["replace Stubchat account 456 with 789? [y/N]"]
    );
    assert!(!confirm_lines.iter().any(|line| line.contains("Discord")));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn run_with_pairing_announces_the_providers_name() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    let tx_for_keepalive = tx.clone();
    let (stop_tx, stop_rx) = oneshot::channel();
    let capture = pairing_io(&loaded, tx, "789", Some(stop_tx));

    let task = tokio::spawn(run(
        loaded,
        stub,
        Io {
            stop: Box::pin(async move {
                let _ = stop_rx.await;
            }),
            pair: Some(capture.io),
        },
    ));

    assert!(settled(task).await.is_ok());
    drop(tx_for_keepalive);
    let lines = capture.announcements.lock().unwrap().clone();
    assert!(
        lines.iter().any(|line| {
            line.contains(
                "paired with Stubchat account 789; starting the gateway (Ctrl-C stops it)",
            )
        }),
        "unexpected announcements: {lines:?}"
    );
    assert!(!lines.iter().any(|line| line.contains("Discord")));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pairing_reports_a_provider_watch_failure_by_name() {
    let (home, daemon) = start_daemon().await;
    valid_gateway(home.path());
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    tx.send(Err(anyhow::anyhow!("fatal watch failure")))
        .await
        .unwrap();

    let task = tokio::spawn(pair_only(
        loaded,
        stub,
        a2amx::relay::PairIo {
            announce: Box::new(|_| {}),
            confirm: Box::new(|_| true),
        },
    ));

    let error = settled(task).await.unwrap_err().to_string();
    assert!(
        error.contains("Stubchat gateway stopped:"),
        "unexpected error: {error}"
    );
    assert!(!error.contains("Discord"), "unexpected Discord in: {error}");
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failing_later_piece_marks_the_message_undeliverable_and_stops_sending() {
    let Some(mut seam) = SeamFixture::start("seam-fail-team", "seam-fail-agent", Some(2)).await
    else {
        return;
    };
    let outbound_id = seam.send_long("Seam fail", 2050).await;

    seam.wait_for_state(&outbound_id, "undeliverable").await;
    assert_eq!(seam.sent_to_channel().len(), 1);
    seam.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bot_event_while_daemon_broken_posts_one_tagged_unreachable_line_and_human_stays_untagged()
{
    let Some(seam) = SeamFixture::start("seam-broken-team", "seam-broken-agent", None).await else {
        return;
    };
    let channel = "chan:cat:seam-broken-team:seam-broken-agent".to_owned();
    let stub = seam.stub.clone();
    let tx = seam._tx.clone();
    seam.daemon.shutdown().await.unwrap();

    for message_id in [1, 2] {
        tx.send(Ok(Event {
            channel: channel.clone(),
            message_id,
            author: "UASSIST99".into(),
            text: format!("bot {message_id}"),
            bot: Some("assistant".into()),
        }))
        .await
        .unwrap();
    }
    tx.send(Ok(Event {
        channel: channel.clone(),
        message_id: 3,
        author: "456".into(),
        text: "human".into(),
        bot: None,
    }))
    .await
    .unwrap();

    eventually(|| async {
        let calls = stub.calls();
        let has_tagged = calls.iter().any(|call| {
            matches!(
                call,
                Call::SendTagged {
                    channel: c,
                    user_ids,
                    text,
                } if c == &channel && *user_ids == ["UASSIST99"] && text == a2amx::gateway::UNREACHABLE_LINE
            )
        });
        let has_human = calls.iter().any(|call| {
            matches!(
                call,
                Call::Send { channel: c, text }
                    if c == &channel && text == a2amx::gateway::UNREACHABLE_LINE
            )
        });
        (has_tagged && has_human).then_some(())
    })
    .await;

    let tagged_count = stub
        .calls()
        .iter()
        .filter(|call| matches!(call, Call::SendTagged { .. }))
        .count();
    assert_eq!(tagged_count, 1);

    let _ = seam.stop_tx.send(());
    let _ = settled(seam.task).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn over_limit_bot_burst_posts_one_tagged_refusal_line() {
    let limits = a2amx::messaging::Limits {
        bot_inbound_per_minute: 1,
        ..Default::default()
    };
    let Some((home, daemon)) = common::start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let fixture = tempdir().unwrap();
    common::create_confined_with_team(
        &mut admin,
        fixture.path(),
        "burst-agent",
        Some(RemoteMode::Both),
        Some(common::team_scope("burst-team")),
    )
    .await;
    let mut gw = common::gateway(home.path(), daemon.addrs()[0]).await;
    common::issue_and_redeem(&mut admin, &mut gw, "burst-team").await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("config/gateway.toml"),
        "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
        0o600,
    );
    relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Discord,
        &relay_files::Pairing {
            workspace_id: "123".into(),
            user_id: "456".into(),
        },
    )
    .unwrap();
    let loaded = relay_files::load(home.path()).unwrap();
    let (stub, tx) = StubProvider::new("Stubchat", true);
    let (stop_tx, stop_rx) = oneshot::channel();
    let task = tokio::spawn(run(
        loaded,
        stub.clone(),
        Io {
            stop: Box::pin(async move {
                let _ = stop_rx.await;
            }),
            pair: None,
        },
    ));
    let channel = "chan:cat:burst-team:burst-agent".to_owned();
    eventually(|| async {
        stub.calls()
            .contains(&Call::EnsureTextChannel {
                category: "cat:burst-team".into(),
                name: "burst-agent".into(),
            })
            .then_some(())
    })
    .await;

    for message_id in 1..=4 {
        tx.send(Ok(Event {
            channel: channel.clone(),
            message_id,
            author: "UASSIST99".into(),
            text: format!("burst {message_id}"),
            bot: Some("assistant".into()),
        }))
        .await
        .unwrap();
    }
    // Sentinel human event on an unbound channel ensures all 4 bot events were processed.
    tx.send(Ok(Event {
        channel: "chan:cat:burst-team:unbound".into(),
        message_id: 99,
        author: "456".into(),
        text: "sentinel".into(),
        bot: None,
    }))
    .await
    .unwrap();

    eventually(|| async {
        stub.calls()
            .iter()
            .any(|call| matches!(call, Call::Send { channel, .. } if channel == "chan:cat:burst-team:unbound"))
            .then_some(())
    })
    .await;

    let tagged: Vec<_> = stub
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Call::SendTagged { .. }))
        .collect();
    assert_eq!(
        tagged,
        vec![Call::SendTagged {
            channel,
            user_ids: vec!["UASSIST99".into()],
            text: "not delivered: bot message limit reached, wait before sending more".into(),
        }]
    );

    let _ = stop_tx.send(());
    let _ = settled(task).await;
    daemon.shutdown().await.unwrap();
}
