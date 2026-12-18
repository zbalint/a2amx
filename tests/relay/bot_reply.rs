use a2amx::config::Provider;
use a2amx::gateway::Event;
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT};
use tokio::sync::{mpsc, oneshot};

use super::provider_seam::{Call, StubProvider, wait_for_agent_channel};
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
        let LeasedAgent {
            home,
            fixture,
            daemon,
            token,
            ..
        } = start_leased_agent(team, agent_name, a2amx::messaging::Limits::default()).await?;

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

        let (stub, tx) = StubProvider::new("Slack", true);
        let stub = match fail_send_on {
            Some(nth) => stub.fail_send_on(nth),
            None => stub,
        };
        let (stop_tx, task) = spawn_relay_with(home.path(), stub.clone());
        let channel = format!("chan:cat:{team}:{agent_name}");
        wait_for_agent_channel(&stub, team, agent_name).await;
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

#[tokio::test]
async fn relay_posts_every_piece_of_long_bot_reply_with_send_tagged_and_human_with_send() {
    let Some(mut fixture) = BotReplyFixture::start("relay-bot-team", "relay-bot-agent", None).await
    else {
        return;
    };

    let part1 = "a".repeat(1900);
    let part2 = "b".repeat(200);
    let long_body = format!("{part1}\n{part2}");
    let bot_msg_id =
        send_accepted(&mut fixture.agent, "bot:majel", HUMAN_SUBJECT, &long_body).await;

    wait_for_message_state(&mut fixture.agent, &bot_msg_id, "submitted", None).await;

    let calls_after_bot = fixture.stub.calls();
    assert_eq!(
        fixture.stub.tagged_sends(),
        vec![
            (
                fixture.channel.clone(),
                vec!["UBOT12345".into()],
                part1.clone(),
            ),
            (
                fixture.channel.clone(),
                vec!["UBOT12345".into()],
                part2.clone(),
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

    let human_msg_id = send_accepted(
        &mut fixture.agent,
        HUMAN_SESSION,
        HUMAN_SUBJECT,
        "for owner",
    )
    .await;
    wait_for_message_state(&mut fixture.agent, &human_msg_id, "submitted", None).await;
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
    let bot_msg_id =
        send_accepted(&mut fixture.agent, "bot:majel", HUMAN_SUBJECT, &long_body).await;

    wait_for_message_state(&mut fixture.agent, &bot_msg_id, "undeliverable", None).await;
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
    let msg_id = send_accepted(&mut fixture.agent, HUMAN_SESSION, HUMAN_SUBJECT, &long_body).await;

    wait_for_message_state(&mut fixture.agent, &msg_id, "submitted", None).await;

    let calls = fixture.stub.calls();
    assert_eq!(
        fixture.stub.tagged_sends(),
        vec![
            (
                fixture.channel.clone(),
                vec!["UOWNER123".into(), "UBOT67890".into(), "UBOT12345".into()],
                part1.clone(),
            ),
            (
                fixture.channel.clone(),
                vec!["UOWNER123".into(), "UBOT67890".into(), "UBOT12345".into()],
                part2.clone(),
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
