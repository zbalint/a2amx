use super::*;

#[tokio::test]
async fn an_exited_session_keeps_its_name_in_use() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    create_session(
        &mut client,
        NewSession {
            name: Some("done".into()),
            ..generic_session(&["true"])
        },
    )
    .await;
    common::eventually(|| async {
        let mut probe = Client::connect(dir.path()).await.ok()?;
        list(&mut probe)
            .await
            .into_iter()
            .find(|s| s.name.as_deref() == Some("done") && s.exit_code.is_some())
    })
    .await;
    assert_new_session_refused(
        &mut client,
        NewSession {
            name: Some("done".into()),
            ..generic_session(&["sh", "-c", "sleep 30"])
        },
        "session name done is already in use",
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn failed_spawns_and_zero_sizes_leave_no_sessions() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    for (argv, cols, rows) in [
        (vec![], 40, 5),
        (vec!["/no-such-a2amx-program".into()], 40, 5),
        (vec!["cat".into()], 0, 5),
        (vec!["cat".into()], 40, 0),
    ] {
        assert!(matches!(
            client
                .request(Request::NewSession(NewSession {
                    argv,
                    cols,
                    rows,
                    ..generic_session(&[])
                }))
                .await
                .unwrap(),
            Response::Error { .. }
        ));
        assert_eq!(list(&mut client).await, vec![]);
    }
    assert!(matches!(
        client
            .request(Request::Kill {
                session: "unknown".into(),
                now: true,
            })
            .await
            .unwrap(),
        Response::Error { .. }
    ));
    let id = create(&mut client, &["cat"], vec![]).await;
    assert!(
        Client::connect(dir.path())
            .await
            .unwrap()
            .attach(
                &id,
                AttachOptions::new(Size { cols: 0, rows: 5 }, AttachMode::Plain)
            )
            .await
            .is_err()
    );
    assert!(
        Client::connect(dir.path())
            .await
            .unwrap()
            .attach(
                "unknown",
                AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain)
            )
            .await
            .is_err()
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn ids_are_numerically_ordered_and_not_reused_after_kill() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    for _ in 0..11 {
        create(&mut client, &["cat"], vec![]).await;
    }
    let ids = list(&mut client)
        .await
        .into_iter()
        .map(|s| s.id)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11"
        ]
    );
    assert_eq!(
        client
            .request(Request::Kill {
                session: "s1".into(),
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert_eq!(create(&mut client, &["cat"], vec![]).await, "s12");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn concurrent_new_session_with_one_name_creates_exactly_one() {
    let (dir, daemon) = common::start_daemon().await;
    let mut first_client = Client::connect(dir.path()).await.unwrap();
    let mut second_client = Client::connect(dir.path()).await.unwrap();
    let request = || {
        Request::NewSession(NewSession {
            name: Some("concurrent-name".into()),
            ..generic_session(&["sleep", "60"])
        })
    };
    let (first_result, second_result) = tokio::join!(
        first_client.request(request()),
        second_client.request(request())
    );
    let (session, message) = match (first_result.unwrap(), second_result.unwrap()) {
        (Response::Created { session }, Response::Error { message })
        | (Response::Error { message }, Response::Created { session }) => (session, message),
        responses => panic!("unexpected concurrent responses: {responses:?}"),
    };
    assert!(!session.is_empty());
    assert_eq!(message, "session name concurrent-name is already in use");
    let sessions = list(&mut first_client).await;
    assert_eq!(
        sessions
            .iter()
            .filter(|summary| summary.name.as_deref() == Some("concurrent-name"))
            .count(),
        1
    );
    daemon.shutdown().await.unwrap();
}
