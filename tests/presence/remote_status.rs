use super::*;

async fn remote_status_until(
    attachment: &mut a2amx::client::Attachment,
    predicate: impl Fn(&RemoteStatus) -> bool,
) -> RemoteStatus {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match attachment.recv().await.unwrap() {
                Some(ServerFrame::Status(info)) => {
                    if let Some(remote) = info.remote
                        && predicate(&remote)
                    {
                        return remote;
                    }
                }
                Some(ServerFrame::Data(_)) => {}
                Some(frame) => panic!("unexpected attachment frame: {frame:?}"),
                None => panic!("attachment closed while waiting for remote status"),
            }
        }
    })
    .await
    .expect("remote status arrives within poll window")
}

async fn status_once(attachment: &mut a2amx::client::Attachment) -> a2amx::wire::StatusInfo {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match attachment.recv().await.unwrap() {
                Some(ServerFrame::Status(info)) => return info,
                Some(ServerFrame::Data(_)) => {}
                Some(frame) => panic!("unexpected attachment frame: {frame:?}"),
                None => panic!("attachment closed before initial status"),
            }
        }
    })
    .await
    .expect("initial status arrives within poll window")
}

/// A status-mode attachment (40x10) of the session.
async fn attach_status(fx: &PresenceFixture, session: &str) -> Attachment {
    Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            session,
            false,
            Size { cols: 40, rows: 10 },
            AttachMode::Status { top_rows: 0 },
        )
        .await
        .unwrap()
}

/// Waits for the status frame whose remote part equals `expected` (the old callers waited on the
/// lease and gateway fields and then asserted the whole value).
async fn wait_for_remote(attachment: &mut Attachment, expected: RemoteStatus) {
    remote_status_until(attachment, |remote| *remote == expected).await;
}

#[tokio::test]
async fn attach_status_reports_remote_lease_and_gateway_lifecycle() {
    let Some(mut fx) = PresenceFixture::start(Limits::default(), "status-remote").await else {
        return;
    };
    let (session, _) = fx.sender("status-remote", RemoteMode::Both).await;
    let mut attachment = attach_status(&fx, &session).await;
    wait_for_remote(
        &mut attachment,
        RemoteStatus {
            lease: RemoteLease::None,
            gateway: false,
        },
    )
    .await;

    let _issued_only = common::issue_code(&mut fx.admin, &fx.scope).await;
    drop(attachment);
    let mut attachment = attach_status(&fx, &session).await;
    assert_eq!(
        status_once(&mut attachment).await.remote.unwrap().lease,
        RemoteLease::None
    );

    let gateway = fx.pair().await;
    wait_for_remote(
        &mut attachment,
        RemoteStatus {
            lease: RemoteLease::Active,
            gateway: true,
        },
    )
    .await;
    drop(gateway);
    wait_for_remote(
        &mut attachment,
        RemoteStatus {
            lease: RemoteLease::Active,
            gateway: false,
        },
    )
    .await;
    let gateway = common::gateway(fx.dir.path(), fx.daemon.addrs()[0]).await;
    wait_for_remote(
        &mut attachment,
        RemoteStatus {
            lease: RemoteLease::Active,
            gateway: true,
        },
    )
    .await;
    drop(gateway);
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn attach_status_reports_expiry_and_nonmember_and_nonremote_states() {
    let Some(mut fx) = PresenceFixture::start(common::limits_with(1, 60), "status-expiry").await
    else {
        return;
    };
    let (session, _) = fx.sender("status-expiry", RemoteMode::Send).await;
    let gateway = fx.pair().await;
    let mut attachment = attach_status(&fx, &session).await;
    let _ = remote_status_until(&mut attachment, |remote| {
        remote.lease == RemoteLease::Active
    })
    .await;
    let ended =
        remote_status_until(&mut attachment, |remote| remote.lease == RemoteLease::Ended).await;
    assert_eq!(ended.lease, RemoteLease::Ended);
    drop(gateway);
    drop(attachment);

    let (late, _) = fx.sender("status-late", RemoteMode::Send).await;
    let mut late_attachment = attach_status(&fx, &late).await;
    let late_status = status_once(&mut late_attachment).await;
    assert_eq!(late_status.remote.unwrap().lease, RemoteLease::None);

    let fixture_local = tempfile::tempdir().unwrap();
    let (local, _) = create_confined_with_token(
        &mut fx.admin,
        fixture_local.path(),
        "status-local",
        None,
        None,
        Harness::Generic,
        Some(Deliver::Hold),
    )
    .await;
    let mut local_attachment = attach_status(&fx, &local).await;
    assert!(status_once(&mut local_attachment).await.remote.is_none());
    fx.shutdown().await;
}

#[tokio::test]
async fn remote_ineligible_sender_is_refused_during_owner_presence() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (sender_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "presence-remote-off",
        None,
        Some(team_scope("presence-remote-off")),
        Harness::Generic,
        Some(Deliver::Hold),
    )
    .await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap();
    let attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &sender_id,
            false,
            Size { cols: 80, rows: 24 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    assert_eq!(
        sender
            .request(Request::SendMessage {
                to: messaging::HUMAN_SESSION.into(),
                subject: "remote off while present".into(),
                message: "refused".into(),
            })
            .await
            .unwrap(),
        Response::Failed {
            code: code::NOT_PERMITTED.into(),
            message: "remote messages to this session are not enabled".into(),
        }
    );
    drop(attachment);
    daemon.shutdown().await.unwrap();
}
