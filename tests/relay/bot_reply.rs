use a2amx::config::Provider;
use a2amx::gateway::Event;
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT};
use tokio::sync::{mpsc, oneshot};

use super::provider_seam::{Call, StubProvider};
use super::*;

pub(super) struct BotReplyFixture {
    pub(super) _home: tempfile::TempDir,
    _fixture: tempfile::TempDir,
    pub(super) daemon: a2amx::daemon::Daemon,
    pub(super) agent: a2amx::client::Client,
    pub(super) stub: StubProvider,
    pub(super) tx: mpsc::Sender<anyhow::Result<Event>>,
    pub(super) channel: String,
    pub(super) stop_tx: oneshot::Sender<()>,
    pub(super) task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl BotReplyFixture {
    async fn start(team: &str, agent_name: &str, fail_send_on: Option<usize>) -> Option<Self> {
        Self::start_with_config(
            team,
            agent_name,
            fail_send_on,
            "provider = \"slack\"\nworkspace_id = \"T12345678\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"UBOT12345\"\n",
        )
        .await
    }

    pub(super) async fn start_with_config(
        team: &str,
        agent_name: &str,
        fail_send_on: Option<usize>,
        gateway_toml: &str,
    ) -> Option<Self> {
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

        let layout = a2amx::layout::Layout::new(home.path().to_owned());
        layout.ensure().unwrap();
        write_file(&layout.slack_bot_token(), "xoxb-test-token\n", 0o600);
        write_file(&layout.slack_app_token(), "xapp-test-token\n", 0o600);
        write_file(&layout.gateway_config(), gateway_toml, 0o600);
        relay_files::write_pairing(
            home.path(),
            Provider::Slack,
            &relay_files::Pairing {
                workspace_id: "T12345678".into(),
                user_id: "UOWNER123".into(),
            },
        )
        .unwrap();

        let loaded = relay_files::load(home.path()).unwrap();
        let (stub, tx) = StubProvider::new("Slack", true);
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
        let channel = format!("chan:cat:{team}:{agent_name}");
        eventually(|| async {
            stub.calls()
                .iter()
                .any(|call| {
                    matches!(
                        call,
                        Call::EnsureTextChannel { category, name }
                            if category == &format!("cat:{team}") && name == agent_name
                    )
                })
                .then_some(())
        })
        .await;
        let agent = a2amx::client::Client::connect_addr(daemon.addrs()[0], token.trim())
            .await
            .unwrap();
        Some(Self {
            _home: home,
            _fixture: fixture,
            daemon,
            agent,
            stub,
            tx,
            channel,
            stop_tx,
            task,
        })
    }

    pub(super) async fn stop(self) {
        let _ = self.stop_tx.send(());
        settled(self.task).await.unwrap();
        self.daemon.shutdown().await.unwrap();
    }
}

async fn wait_for_state(agent: &mut a2amx::client::Client, id: &str, expected: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Response::Status { message } = agent
            .request(Request::MessageStatus { id: id.to_owned() })
            .await
            .unwrap()
            && message.state == expected
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for message {id} to reach state {expected}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn relay_posts_every_piece_of_long_bot_reply_with_send_tagged_and_human_with_send() {
    let Some(mut fixture) = BotReplyFixture::start("relay-bot-team", "relay-bot-agent", None).await
    else {
        return;
    };

    let part1 = "a".repeat(1900);
    let part2 = "b".repeat(200);
    let long_body = format!("{part1}\n{part2}");
    let bot_msg_id = match fixture
        .agent
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: HUMAN_SUBJECT.into(),
            message: long_body,
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };

    wait_for_state(&mut fixture.agent, &bot_msg_id, "submitted").await;

    let calls_after_bot = fixture.stub.calls();
    let tagged_calls: Vec<_> = calls_after_bot
        .iter()
        .filter_map(|call| match call {
            Call::SendTagged {
                channel,
                user_ids,
                text,
            } => Some((channel.as_str(), user_ids.clone(), text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        tagged_calls,
        vec![
            (
                fixture.channel.as_str(),
                vec!["UBOT12345".into()],
                part1.as_str(),
            ),
            (
                fixture.channel.as_str(),
                vec!["UBOT12345".into()],
                part2.as_str(),
            ),
        ],
        "calls: {calls_after_bot:?}"
    );
    assert!(
        calls_after_bot
            .iter()
            .all(|call| !matches!(call, Call::Send { .. })),
        "unexpected untagged Send for bot reply: {calls_after_bot:?}"
    );

    let human_msg_id = match fixture
        .agent
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "for owner".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };
    wait_for_state(&mut fixture.agent, &human_msg_id, "submitted").await;
    assert!(fixture.stub.calls().iter().any(|call| matches!(
        call,
        Call::Send { channel, text } if channel == &fixture.channel && text == "for owner"
    )));

    fixture.stop().await;
}

#[tokio::test]
async fn relay_reports_sent_false_when_second_tagged_piece_fails() {
    let Some(mut fixture) =
        BotReplyFixture::start("relay-bot-fail-team", "relay-bot-fail-agent", Some(2)).await
    else {
        return;
    };

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let bot_msg_id = match fixture
        .agent
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: HUMAN_SUBJECT.into(),
            message: long_body,
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };

    wait_for_state(&mut fixture.agent, &bot_msg_id, "undeliverable").await;
    assert!(
        fixture.stub.calls().iter().any(|call| {
            matches!(call, Call::SendTagged { user_ids, .. } if *user_ids == ["UBOT12345"])
        }),
        "expected first piece to be posted via send_tagged before second piece failed: {:?}",
        fixture.stub.calls()
    );

    fixture.stop().await;
}

#[tokio::test]
async fn relay_posts_every_piece_of_long_away_owner_message_with_owner_and_bots_in_order() {
    let gateway_toml = "provider = \"slack\"\nworkspace_id = \"T12345678\"\nsync = \"10ms\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\naway_tag = true\naway_tag_bots = [\"other\", \"majel\"]\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"UBOT12345\"\n\n[[allowed_bots]]\nname = \"other\"\nuser_id = \"UBOT67890\"\n";
    let Some(mut fixture) = BotReplyFixture::start_with_config(
        "relay-away-team",
        "relay-away-agent",
        None,
        gateway_toml,
    )
    .await
    else {
        return;
    };

    let part1 = "a".repeat(1900);
    let part2 = "b".repeat(200);
    let long_body = format!("{part1}\n{part2}");
    let msg_id = match fixture
        .agent
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: long_body,
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };

    wait_for_state(&mut fixture.agent, &msg_id, "submitted").await;

    let calls = fixture.stub.calls();
    let tagged_calls: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::SendTagged {
                channel,
                user_ids,
                text,
            } => Some((channel.as_str(), user_ids.clone(), text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        tagged_calls,
        vec![
            (
                fixture.channel.as_str(),
                vec!["UOWNER123".into(), "UBOT67890".into(), "UBOT12345".into()],
                part1.as_str(),
            ),
            (
                fixture.channel.as_str(),
                vec!["UOWNER123".into(), "UBOT67890".into(), "UBOT12345".into()],
                part2.as_str(),
            ),
        ],
        "calls: {calls:?}"
    );
    assert!(
        calls.iter().all(|call| !matches!(call, Call::Send { .. })),
        "unexpected untagged Send for away owner message: {calls:?}"
    );

    fixture.stop().await;
}
