use super::*;

#[tokio::test]
async fn reset_real_omp_draft_hold_survives_margin_then_clears() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (target, mut bridge, address, token, _target_token) =
        omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0]).await;
    send_native_state(&mut bridge, NativeFlags::IDLE_DRAFT).await;
    reset_rejection(
        address,
        &token,
        &target,
        "draft_present",
        "native draft=true",
    )
    .await;
    let _attachment = attach_and_type(dir.path(), &target, b"x").await;
    reset_rejection(
        address,
        &token,
        &target,
        "draft_present",
        "hold human_draft",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let message = reset_rejection(
        address,
        &token,
        &target,
        "draft_present",
        "hold human_draft",
    )
    .await;
    assert!(!message.contains("native draft=true"), "{message}");
    send_native_state(&mut bridge, NativeFlags::IDLE).await;
    assert_eq!(reset_success(address, &token, &target).await, 1);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_rejects_an_in_flight_native_delivery_as_busy() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (target, mut bridge, sender_addr, sender_token, _target_token) =
        omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0]).await;
    send_native_state(&mut bridge, NativeFlags::IDLE).await;
    let mut sender = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let message = send(&mut sender, "target@host-a", "native", "queued").await;
    let message_id = match message {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected send response: {response:?}"),
    };
    assert!(matches!(
        bridge.recv().await.unwrap(),
        Some(BridgeDown::Deliver { id, .. }) if id == message_id
    ));
    let mut resetter = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let response = resetter
        .request(Request::Reset { session: target })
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
