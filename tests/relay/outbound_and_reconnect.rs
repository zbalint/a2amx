use super::*;

async fn confined_agent(
    admin: &mut a2amx::client::Client,
    name: &str,
    team: &str,
    mode: RemoteMode,
) -> (tempfile::TempDir, String, String) {
    let fixture = tempdir().unwrap();
    let (session, token) = common::create_confined_with_token(
        admin,
        fixture.path(),
        name,
        Some(mode),
        Some(common::team_scope(team)),
        a2amx::harness::Harness::Generic,
        Some(a2amx::harness::Deliver::Hold),
    )
    .await;
    (fixture, session, token)
}

async fn send_to_owner(client: &mut a2amx::client::Client, subject: &str, message: &str) -> String {
    match client
        .request(Request::SendMessage {
            to: "human:owner".into(),
            subject: subject.into(),
            message: message.into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected send response: {response:?}"),
    }
}

async fn wait_for_message_state(
    client: &mut a2amx::client::Client,
    id: &str,
    state: &str,
    detail: Option<&str>,
) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if matches!(
                client
                    .request(Request::MessageStatus { id: id.to_owned() })
                    .await
                    .unwrap(),
                Response::Status { message }
                    if message.state == state
                        && detail.is_none_or(|text| message.detail.as_deref() == Some(text))
            ) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

async fn list_messages(
    admin: &mut a2amx::client::Client,
    session: &str,
) -> Vec<a2amx::wire::MessageInfo> {
    match admin
        .request(Request::ListMessages {
            session: Some(session.to_owned()),
            state: None,
        })
        .await
        .unwrap()
    {
        Response::Messages { messages } => messages,
        response => panic!("unexpected messages response: {response:?}"),
    }
}

struct GatewayChild(Option<std::process::Child>);

impl GatewayChild {
    async fn finish(mut self) -> std::process::Output {
        kill_and_wait(self.0.take().expect("gateway child")).await
    }
}

impl Drop for GatewayChild {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct RelayAgent {
    session: String,
    token: String,
    channel: String,
}

struct ConfinedRelay {
    _home: tempfile::TempDir,
    daemon: a2amx::daemon::Daemon,
    discord: FakeDiscord,
    admin: a2amx::client::Client,
    gateway: a2amx::client::Client,
    _control: String,
    stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
    both: RelayAgent,
    send: RelayAgent,
    _fixtures: Vec<tempfile::TempDir>,
}

impl ConfinedRelay {
    async fn start() -> Option<Self> {
        let (home, daemon) = common::start_confined_daemon().await?;
        let discord = FakeDiscord::new("123", 2).await;
        let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
        let (both_fixture, both_session, both_token) =
            confined_agent(&mut admin, "both-agent", "both-team", RemoteMode::Both).await;
        let (send_fixture, send_session, send_token) =
            confined_agent(&mut admin, "send-agent", "send-team", RemoteMode::Send).await;
        let no_lease_fixture = tempdir().unwrap();
        let _no_lease = common::create_confined_with_team(
            &mut admin,
            no_lease_fixture.path(),
            "unleased-agent",
            Some(RemoteMode::Both),
            Some(common::team_scope("unleased-team")),
        )
        .await;
        let gateway = common::gateway(home.path(), daemon.addrs()[0]).await;
        let both_code = common::issue_code(&mut admin, "both-team").await;
        let send_code = common::issue_code(&mut admin, "send-team").await;
        write_paired_gateway(
            home.path(),
            "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"20ms\"\n",
        );
        let (stop, task) = spawn_relay(home.path(), &discord);
        let control = channel_named(&discord, "control").await;
        discord
            .push_message(&control, "456", &both_code)
            .await
            .unwrap();
        discord
            .push_message(&control, "456", &send_code)
            .await
            .unwrap();
        eventually(|| async { (discord.posts(&control).len() >= 2).then_some(()) }).await;
        let both_channel = channel_named(&discord, "both-agent").await;
        let send_channel = channel_named(&discord, "send-agent").await;
        Some(Self {
            _home: home,
            daemon,
            discord,
            admin,
            gateway,
            _control: control,
            stop,
            task,
            both: RelayAgent {
                session: both_session,
                token: both_token,
                channel: both_channel,
            },
            send: RelayAgent {
                session: send_session,
                token: send_token,
                channel: send_channel,
            },
            _fixtures: vec![both_fixture, send_fixture, no_lease_fixture],
        })
    }

    async fn finish(self) {
        let _ = self.stop.send(());
        assert!(settled(self.task).await.is_ok());
        drop(self.gateway);
        self.daemon.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_outbound_post_reports_undeliverable() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let (_fixture, _session, token) =
        confined_agent(&mut admin, "fail-agent", "fail-team", RemoteMode::Both).await;
    let mut gw = common::gateway(home.path(), daemon.addrs()[0]).await;
    common::issue_and_redeem(&mut admin, &mut gw, "fail-team").await;
    write_paired_gateway(
        home.path(),
        "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
    );
    let (_stop, task) = spawn_relay(home.path(), &discord);
    let _control = channel_named(&discord, "control").await;
    let agent_channel = channel_named(&discord, "fail-agent").await;
    // Discord posts fail for the whole outbound; set before the send so the 10ms pump
    // can never win the race and post successfully first.
    discord.set_fail_posts(true).await;
    let mut agent = a2amx::client::Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap();
    let outbound_id = send_to_owner(&mut agent, "Will fail", "the gateway cannot post this").await;
    wait_for_message_state(
        &mut agent,
        &outbound_id,
        "undeliverable",
        Some("the gateway could not send it"),
    )
    .await;
    assert!(
        discord.posts(&agent_channel).is_empty(),
        "failed posts must not be captured"
    );
    task.abort();
    let _ = task.await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_channel_creation_reports_undeliverable() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    write_paired_gateway(
        home.path(),
        "guild_id = \"123\"\nsync = \"60s\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
    );
    let (_stop, task) = spawn_relay(home.path(), &discord);
    let _control = channel_named(&discord, "control").await;
    discord.set_fail_channel_creates(true).await;

    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let (_fixture, _session, token) =
        confined_agent(&mut admin, "need-channel", "need-team", RemoteMode::Both).await;
    let mut gateway = common::gateway(home.path(), daemon.addrs()[0]).await;
    common::issue_and_redeem(&mut admin, &mut gateway, "need-team").await;

    let mut agent = a2amx::client::Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap();
    let outbound_id = send_to_owner(
        &mut agent,
        "Missing channel",
        "the gateway cannot create its channel",
    )
    .await;
    wait_for_message_state(
        &mut agent,
        &outbound_id,
        "undeliverable",
        Some("the gateway could not send it"),
    )
    .await;
    assert!(
        discord
            .channels()
            .iter()
            .all(|(_, _, name, _)| name != "need-channel")
    );
    task.abort();
    let _ = task.await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn daemon_down_answers_only_the_paired_author_and_reconnects_after_restart() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    write_paired_gateway(
        home.path(),
        "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
    );
    let (stop_tx, task) = spawn_relay(home.path(), &discord);
    let control = channel_named(&discord, "control").await;
    daemon.shutdown().await.unwrap();
    // The fake gateway preserves frame order. Queue ignored authors before the
    // paired event, so observing the paired reply proves all three were handled.
    discord.push_message(&control, "bot", "bot").await.unwrap();
    discord
        .push_message(&control, "999", "stranger")
        .await
        .unwrap();
    discord
        .push_message(&control, "456", "paired")
        .await
        .unwrap();
    // A paired event on a second channel is a FIFO sentinel: its reply cannot
    // be posted until the three queued control events have been handled.
    let sentinel_channel = "999999";
    discord
        .push_message(sentinel_channel, "456", "sentinel")
        .await
        .unwrap();
    eventually(|| async { (discord.posts(sentinel_channel).len() == 1).then_some(()) }).await;
    assert_eq!(discord.posts(&control).len(), 1);
    assert_eq!(
        discord.posts(&control)[0]["content"],
        a2amx::gateway::UNREACHABLE_LINE
    );

    // Restart the daemon in the same state directory: the relay must rebuild with
    // connect_gateway, which rereads addr and gateway.token on every attempt.
    let restarted = common::start_daemon_in(home.path(), Some("host-a"), Default::default()).await;
    // A well-formed unknown 12-hex code in the control channel is answered with the
    // fixed line once the daemon connection is rebuilt; pushes retried until then get
    // the unreachable line and do not advance the counter beyond the paired event.
    let code = "00000000aaaa";
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let count = discord.posts(&control).len();
            let connected = count >= 2
                && discord.posts(&control)[count - 1]["content"] == "that code is not valid";
            if connected {
                break;
            }
            discord.push_message(&control, "456", code).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    restarted.shutdown().await.unwrap();
    let _ = stop_tx.send(());
    let result = settled(task).await;
    assert!(
        result.is_ok(),
        "relay stopped with Err instead of Ok: {result:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reconnect_waits_for_configured_interval() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    write_paired_gateway(
        home.path(),
        "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"400ms\"\n",
    );
    let (stop_tx, task) = spawn_relay(home.path(), &discord);
    let control = channel_named(&discord, "control").await;

    daemon.shutdown().await.unwrap();
    discord
        .push_message(&control, "456", "trigger failure")
        .await
        .unwrap();
    eventually(|| async {
        (discord.posts(&control).len() == 1
            && discord.posts(&control)[0]["content"] == a2amx::gateway::UNREACHABLE_LINE)
            .then_some(())
    })
    .await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_task = Arc::clone(&attempts);
    let listener_task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            attempts_for_task.fetch_add(1, Ordering::SeqCst);
            drop(stream);
        }
    });
    write_file(
        &home.path().join("run/link/addr"),
        &format!("{address}\n"),
        0o600,
    );

    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    tokio::time::sleep(std::time::Duration::from_millis(450)).await;
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    listener_task.abort();
    let _ = listener_task.await;
    let _ = stop_tx.send(());
    assert!(settled(task).await.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gateway_run_with_trace_logs_leak_no_token() {
    // Binary seam: RUST_LOG=trace must not reveal the token or Authorization even
    // though tungstenite and ureq would print them without the unoverridable layer
    // filter (the red-first run without the filter shows exactly that). The run is
    // SIGKILLed after one control-channel exchange; its output is scanned afterwards.
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    write_paired_gateway(
        home.path(),
        &format!(
            "guild_id = \"123\"\napi_base = \"{}\"\ngateway_url = \"{}\"\n",
            discord.api_base, discord.gateway_url
        ),
    );
    a2amx::relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Discord,
        a2amx::relay_files::TokenKind::Bot,
        "fake-token",
    )
    .unwrap();
    let home_path = home.path().to_owned();
    let child = GatewayChild(Some(
        tokio::task::spawn_blocking(move || {
            ProcessCommand::new(env!("CARGO_BIN_EXE_a2amx"))
                .arg("--home")
                .arg(home_path)
                .args(["gateway", "run"])
                .env("RUST_LOG", "trace")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .await
        .unwrap(),
    ));
    let control = channel_named(&discord, "control").await;
    discord
        .push_message(&control, "456", "not-a-code")
        .await
        .unwrap();
    eventually(|| async { (!discord.posts(&control).is_empty()).then_some(()) }).await;
    let output = child.finish().await;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let token = "fake-token".as_bytes();
    let hex_lower: String = token.iter().map(|byte| format!("{byte:02x}")).collect();
    let hex_upper: String = token.iter().map(|byte| format!("{byte:02X}")).collect();
    assert!(!text.contains("fake-token"));
    assert!(!text.contains("Authorization"));
    assert!(!text.contains(&hex_lower));
    assert!(!text.contains(&hex_upper), "hex token found in output");
    assert!(text.lines().any(|line| line == "gateway ready"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn paired_agent_receives_only_the_paired_users_channel_messages() {
    let Some(mut relay) = ConfinedRelay::start().await else {
        return;
    };
    let before_inbound = list_messages(&mut relay.admin, &relay.both.session)
        .await
        .len();
    relay
        .discord
        .push_message(&relay.both.channel, "999", "ignored other")
        .await
        .unwrap();
    relay
        .discord
        .push_message(&relay.both.channel, "456", "inbound to both")
        .await
        .unwrap();
    let inbound = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let messages = list_messages(&mut relay.admin, &relay.both.session).await;
            if let Some(message) = messages.into_iter().find(|message| {
                message.to == "both-agent@host-a"
                    && message.state == "pending"
                    && message.subject == a2amx::messaging::HUMAN_SUBJECT
            }) {
                break message;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(inbound.state, "pending");
    assert_eq!(inbound.to, "both-agent@host-a");
    let after_inbound = list_messages(&mut relay.admin, &relay.both.session)
        .await
        .len();
    assert_eq!(after_inbound, before_inbound + 1);
    relay.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn long_outbound_is_split_under_the_post_limit_and_submitted() {
    let Some(relay) = ConfinedRelay::start().await else {
        return;
    };
    let mut sender =
        a2amx::client::Client::connect_addr(relay.daemon.addrs()[0], &relay.send.token)
            .await
            .unwrap();
    let long_body = "x".repeat(4500);
    let outbound_id = send_to_owner(&mut sender, "Long", &long_body).await;
    eventually(|| async { (relay.discord.posts(&relay.send.channel).len() >= 3).then_some(()) })
        .await;
    let posts = relay.discord.posts(&relay.send.channel);
    assert!(posts.iter().all(|post| {
        post["content"]
            .as_str()
            .is_some_and(|body| body.chars().count() <= 2000)
            && post["allowed_mentions"] == serde_json::json!({"parse": []})
    }));
    wait_for_message_state(&mut sender, &outbound_id, "submitted", None).await;
    relay.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_only_channel_refuses_inbound_and_unpaired_agent_gets_no_channel() {
    let Some(relay) = ConfinedRelay::start().await else {
        return;
    };
    assert!(
        !relay
            .discord
            .channels()
            .iter()
            .any(|(_, _, name, _)| name == "unleased-agent")
    );
    let prior_send_posts = relay.discord.posts(&relay.send.channel).len();
    relay
        .discord
        .push_message(&relay.send.channel, "456", "cannot send")
        .await
        .unwrap();
    eventually(|| async {
        (relay.discord.posts(&relay.send.channel).len() == prior_send_posts + 1).then_some(())
    })
    .await;
    assert_eq!(
        relay.discord.posts(&relay.send.channel).last().unwrap()["content"],
        "that agent is not taking messages from you"
    );
    relay.finish().await;
}
