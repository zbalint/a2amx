use super::*;

#[tokio::test]
async fn reset_real_omp_draft_hold_survives_margin_then_clears() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (reset, mut bridge, _target_token) =
        omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0]).await;
    send_native_state(&mut bridge, NativeFlags::IDLE_DRAFT).await;
    reset.rejection("draft_present", "native draft=true").await;
    let _attachment = attach_and_type(dir.path(), &reset.target, b"x").await;
    reset.rejection("draft_present", "hold human_draft").await;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let message = reset.rejection("draft_present", "hold human_draft").await;
    assert!(!message.contains("native draft=true"), "{message}");
    send_native_state(&mut bridge, NativeFlags::IDLE).await;
    assert_eq!(reset.success().await, 1);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_rejects_an_in_flight_native_delivery_as_busy() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (reset, mut bridge, _target_token) =
        omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0]).await;
    common::ready::wait_until_session_ready(dir.path(), &reset.target).await;
    send_native_state(&mut bridge, NativeFlags::IDLE).await;
    let mut sender = reset.client().await;
    let message = send(&mut sender, "target@host-a", "native", "queued").await;
    let message_id = match message {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected send response: {response:?}"),
    };
    assert!(matches!(
        bridge.recv().await.unwrap(),
        Some(BridgeDown::Deliver { id, .. }) if id == message_id
    ));
    let mut resetter = reset.client().await;
    let response = resetter
        .request(Request::Reset {
            session: reset.target.clone(),
        })
        .await
        .unwrap();
    assert!(matches!(
        response,
        Response::Failed { code, .. } if code == "busy"
    ));
    bridge
        .send(BridgeUp::Nack {
            id: message_id,
            reason: "test".into(),
        })
        .await
        .unwrap();
    daemon.shutdown().await.unwrap();
}
