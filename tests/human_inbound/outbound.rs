use super::*;

#[tokio::test]
async fn an_agent_to_agent_message_is_not_claimable_by_the_gateway() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "outbound-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-agent", RemoteMode::Send).await;
    let mut gateway = fx.pair().await;
    let target_fixture = tempfile::tempdir().unwrap();
    let _target = create_confined_with_team(
        &mut fx.admin,
        target_fixture.path(),
        ConfinedAgent {
            team: Some(team_scope("outbound-team")),
            ..ConfinedAgent::named("agent-target")
        },
    )
    .await;
    let agent_id = accepted_id(
        sender
            .request(Request::SendMessage {
                to: "agent-target@host-a".into(),
                subject: "Agent-only".into(),
                message: "The gateway must not claim this.".into(),
            })
            .await
            .unwrap(),
    );
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: agent_id.clone(),
                sent: true,
            })
            .await
            .unwrap(),
        Response::Error {
            message: "unknown message".into()
        }
    );
    assert!(matches!(
        sender
            .request(Request::MessageStatus { id: agent_id })
            .await
            .unwrap(),
        Response::Status { message } if message.state == "pending"
    ));
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn a_human_send_is_fetched_by_the_gateway_and_then_reported_submitted() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "outbound-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-agent", RemoteMode::Send).await;
    let mut gateway = fx.pair().await;
    let id = match send_to_owner(&mut sender, "Need help", "Please check the latest result.").await
    {
        Response::Accepted {
            id,
            recipient_hold: None,
            recipient_quota: None,
            owner_present: None,
        } => id,
        response => panic!("unexpected send response: {response:?}"),
    };
    take_outbound(
        &mut gateway,
        a2amx::wire::HumanOutboundMessage {
            id: id.clone(),
            from: "outbound-agent@host-a".into(),
            to: "human:owner".into(),
            subject: "Need help".into(),
            body: "Please check the latest result.".into(),
            owner_away: true,
            sender_receives: false,
        },
    )
    .await;
    assert!(matches!(
        sender
            .request(Request::MessageStatus { id: id.clone() })
            .await
            .unwrap(),
        Response::Status { message } if message.state == "submitted"
    ));
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone { id, sent: true })
            .await
            .unwrap(),
        Response::Error {
            message: "unknown message".into()
        }
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn a_gateway_failure_report_marks_the_message_undeliverable() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "outbound-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-agent", RemoteMode::Send).await;
    let mut gateway = fx.pair().await;
    let failed_id = accepted_id(
        send_to_owner(
            &mut sender,
            "Another request",
            "This one should report failure.",
        )
        .await,
    );
    assert!(matches!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage { ref id, .. })
        } if id == &failed_id
    ));
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: failed_id.clone(),
                sent: false,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert!(matches!(
        sender
            .request(Request::MessageStatus { id: failed_id })
            .await
            .unwrap(),
        Response::Status { message }
            if message.state == "undeliverable"
                && message.detail.as_deref() == Some("the gateway could not send it")
    ));
    fx.shutdown().await;
}

#[tokio::test]
async fn send_to_human_requires_enablement_and_stores_nothing_when_refused() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        ConfinedAgent::named("outbound-disabled"),
    )
    .await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();
    let response = sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: "No".into(),
            message: "This must be refused.".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(response.clone()), code::NOT_PERMITTED);
    assert_eq!(
        failed_message(response),
        "remote messages to this session are not enabled"
    );
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected message listing");
    };
    assert!(messages.is_empty());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn send_to_human_without_a_team_is_refused_for_send_and_both_modes() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let send_fixture = tempfile::tempdir().unwrap();
    let (_send_session, send_token) = create_confined_with_token(
        &mut admin,
        send_fixture.path(),
        ConfinedAgent {
            remote: Some(RemoteMode::Send),
            ..ConfinedAgent::named("no-team-send")
        },
    )
    .await;
    let both_fixture = tempfile::tempdir().unwrap();
    let (_both_session, both_token) = create_confined_with_token(
        &mut admin,
        both_fixture.path(),
        ConfinedAgent {
            remote: Some(RemoteMode::Both),
            ..ConfinedAgent::named("no-team-both")
        },
    )
    .await;
    let mut send_client = Client::connect_addr(daemon.addrs()[0], send_token.trim())
        .await
        .unwrap();
    let mut both_client = Client::connect_addr(daemon.addrs()[0], both_token.trim())
        .await
        .unwrap();
    for (client, subject) in [
        (&mut send_client, "Send without team"),
        (&mut both_client, "Both without team"),
    ] {
        let response = client
            .request(Request::SendMessage {
                to: HUMAN_SESSION.into(),
                subject: subject.into(),
                message: "A team is required.".into(),
            })
            .await
            .unwrap();
        assert_eq!(
            failed_message(response),
            "remote messaging is not active for this team; start it at the computer"
        );
    }
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected message listing");
    };
    assert!(messages.is_empty());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn send_to_human_send_mode_needs_a_lease_and_exact_address() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "outbound-send-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-send", RemoteMode::Send).await;
    let response = send_to_owner(&mut sender, "No lease", "This must wait for a lease.").await;
    assert_eq!(
        failed_message(response),
        "remote messaging is not active for this team; start it at the computer"
    );
    for to in ["human:owner@host-a", "Human:owner"] {
        assert_eq!(
            failed_code(
                sender
                    .request(Request::SendMessage {
                        to: to.into(),
                        subject: "Unknown".into(),
                        message: "Not the human address.".into(),
                    })
                    .await
                    .unwrap()
            ),
            code::UNKNOWN_RECIPIENT
        );
    }
    let _gateway = fx.pair().await;
    assert!(matches!(
        send_to_owner(&mut sender, "With lease", "Now this is accepted.").await,
        Response::Accepted { .. }
    ));
    fx.shutdown().await;
}

#[tokio::test]
async fn human_outbound_rechecks_sender_eligibility_before_gateway_fetch() {
    let Some(mut fx) = RemoteFixture::start(limits_with(1, 10), "expiring-outbound-team").await
    else {
        return;
    };
    let (_session, mut sender) = fx.sender("expiring-outbound", RemoteMode::Send).await;
    let mut gateway = fx.pair().await;
    let id = accepted_id(
        send_to_owner(
            &mut sender,
            "Before expiry",
            "This should not leave after expiry.",
        )
        .await,
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    let Response::Messages { messages } = fx
        .admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected message listing");
    };
    let message = messages
        .into_iter()
        .find(|message| message.id == id)
        .expect("expired message is listed");
    assert_eq!(message.state, "undeliverable");
    assert_eq!(
        message.detail.as_deref(),
        Some("sender is no longer eligible for remote messaging")
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn outbound_respects_the_human_pending_queue_limit() {
    let limits = Limits {
        max_pending_per_recipient: 1,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "outbound-cap-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-cap-agent", RemoteMode::Send).await;
    let _gateway = fx.pair().await;
    assert!(matches!(
        send_to_owner(&mut sender, "Request", "first").await,
        Response::Accepted { .. }
    ));
    assert_eq!(
        send_to_owner(&mut sender, "Request", "over cap").await,
        Response::Failed {
            code: code::QUEUE_FULL.into(),
            message: "message queue is full".into(),
        }
    );
    fx.shutdown().await;
}
