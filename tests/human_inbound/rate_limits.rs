use super::*;

#[tokio::test]
async fn inbound_rejects_a_body_over_the_human_chat_limit_before_lookup() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "size-team").await else {
        return;
    };
    fx.target("size-target", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;
    accepted_id(human_inbound(&mut gateway, "size-target@host-a", &"x".repeat(8000)).await);
    let response = human_inbound(&mut gateway, "unknown@host-a", &"x".repeat(8001)).await;
    assert_refused(
        response,
        code::TOO_LARGE,
        "message exceeds the byte limit for a human message",
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn inbound_window_refuses_the_third_accepted_message() {
    let limits = Limits {
        human_inbound_per_minute: 2,
        max_pending_per_recipient: 3,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "inbound-rate-team").await else {
        return;
    };
    fx.target("inbound-rate-target", RemoteMode::Both).await;
    let mut gateway = gateway(fx.dir.path(), fx.daemon.addrs()[0]).await;
    assert_eq!(
        failed_code(human_inbound(&mut gateway, "unknown@host-a", "unknown does not count").await),
        code::UNKNOWN_RECIPIENT
    );
    assert_eq!(
        failed_code(
            human_inbound(
                &mut gateway,
                "inbound-rate-target@host-a",
                "no lease does not count"
            )
            .await
        ),
        code::NOT_PERMITTED
    );
    assert_eq!(
        failed_code(
            human_inbound(
                &mut gateway,
                "inbound-rate-target@host-a",
                &"x".repeat(8001)
            )
            .await
        ),
        code::TOO_LARGE
    );
    issue_and_redeem(&mut fx.admin, &mut gateway, &fx.scope).await;
    for body in ["first", "second"] {
        accepted_id(human_inbound(&mut gateway, "inbound-rate-target@host-a", body).await);
    }
    let response = human_inbound(&mut gateway, "inbound-rate-target@host-a", "third").await;
    assert_refused(
        response,
        code::RATE_LIMITED,
        "human inbound rate limit reached",
    );
    assert_eq!(message_count(&mut fx.admin).await, 2);
    fx.shutdown().await;
}

#[tokio::test]
async fn inbound_respects_the_recipient_pending_queue_limit() {
    let limits = Limits {
        max_pending_per_recipient: 1,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "inbound-cap-team").await else {
        return;
    };
    fx.target("inbound-cap-target", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;
    accepted_id(human_inbound(&mut gateway, "inbound-cap-target@host-a", "first").await);
    let response = human_inbound(&mut gateway, "inbound-cap-target@host-a", "over cap").await;
    assert_refused(response, code::QUEUE_FULL, "message queue is full");
    assert_eq!(message_count(&mut fx.admin).await, 1);
    fx.shutdown().await;
}

#[tokio::test]
async fn inbound_queue_full_does_not_consume_the_rate_window() {
    let limits = Limits {
        human_inbound_per_minute: 2,
        max_pending_per_recipient: 1,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "inbound-queue-team").await else {
        return;
    };
    fx.target("inbound-queue-target", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;
    let first_id =
        accepted_id(human_inbound(&mut gateway, "inbound-queue-target@host-a", "first").await);
    let second = human_inbound(&mut gateway, "inbound-queue-target@host-a", "queue full").await;
    assert_refused(second, code::QUEUE_FULL, "message queue is full");
    assert_eq!(message_count(&mut fx.admin).await, 1);
    assert!(matches!(
        fx.admin
            .request(Request::CancelMessage { id: first_id })
            .await
            .unwrap(),
        Response::Ok
    ));
    accepted_id(human_inbound(&mut gateway, "inbound-queue-target@host-a", "after cancel").await);
    let response = human_inbound(&mut gateway, "inbound-queue-target@host-a", "rate limit").await;
    assert_refused(
        response,
        code::RATE_LIMITED,
        "human inbound rate limit reached",
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn one_agent_outbound_window_refuses_its_third_message() {
    let limits = Limits {
        rate_per_minute: 2,
        human_outbound_per_minute: 30,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "outbound-rate-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-rate-agent", RemoteMode::Send).await;
    let _gateway = fx.pair().await;
    for body in ["first", "second"] {
        accepted_id(send_to_owner(&mut sender, "Request", body).await);
    }
    let response = send_to_owner(&mut sender, "Request", "third").await;
    assert_refused(response, code::RATE_LIMITED, "sender rate limit reached");
    fx.shutdown().await;
}

#[tokio::test]
async fn outbound_total_window_refuses_messages_across_agents() {
    let limits = Limits {
        rate_per_minute: 3,
        human_outbound_per_minute: 2,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "outbound-total-team").await else {
        return;
    };
    let (_first_session, mut first) = fx.sender("outbound-total-first", RemoteMode::Send).await;
    let (_second_session, mut second) = fx.sender("outbound-total-second", RemoteMode::Send).await;
    let _gateway = fx.pair().await;
    for sender in [&mut first, &mut second] {
        accepted_id(send_to_owner(sender, "Request", "accepted").await);
    }
    let response = send_to_owner(&mut first, "Request", "total limit").await;
    assert_refused(
        response,
        code::RATE_LIMITED,
        "human outbound rate limit reached",
    );
    fx.shutdown().await;
}

#[tokio::test]
async fn outbound_refusal_prefers_sender_when_both_windows_are_full() {
    let limits = Limits {
        max_pending_per_recipient: 3,
        rate_per_minute: 2,
        human_outbound_per_minute: 2,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "outbound-precedence-team").await else {
        return;
    };
    let (_session, mut sender) = fx
        .sender("outbound-precedence-agent", RemoteMode::Send)
        .await;
    let _gateway = fx.pair().await;
    for body in ["first", "second"] {
        accepted_id(send_to_owner(&mut sender, "Request", body).await);
    }
    let response = send_to_owner(&mut sender, "Request", "both windows full").await;
    assert_refused(response, code::RATE_LIMITED, "sender rate limit reached");
    fx.shutdown().await;
}

#[tokio::test]
async fn outbound_rate_refusal_does_not_push_a_timestamp() {
    let limits = Limits {
        max_pending_per_recipient: 3,
        rate_per_minute: 3,
        human_outbound_per_minute: 1,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "outbound-refusal-team").await else {
        return;
    };
    let (_session, mut sender) = fx.sender("outbound-refusal-agent", RemoteMode::Send).await;
    let _gateway = fx.pair().await;
    accepted_id(send_to_owner(&mut sender, "Request", "first").await);
    tokio::time::sleep(Duration::from_secs(55)).await;
    let refused = send_to_owner(&mut sender, "Request", "refused").await;
    assert_refused(
        refused,
        code::RATE_LIMITED,
        "human outbound rate limit reached",
    );
    tokio::time::sleep(Duration::from_secs(6)).await;
    accepted_id(send_to_owner(&mut sender, "Request", "after expiry").await);
    fx.shutdown().await;
}
