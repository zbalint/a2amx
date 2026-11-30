//! Pins for the order in which an invalid own name is reported against the other new-session checks.

use super::*;

const INVALID_BAD_NAME: &str = "invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}";

#[tokio::test]
async fn invalid_own_name_does_not_burn_a_session_number() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_eq!(
        client
            .request(common::new_session_request(Some("Bad_Name"), &["cat"]))
            .await
            .unwrap(),
        Response::Error {
            message: INVALID_BAD_NAME.into(),
        }
    );
    assert_eq!(create(&mut client, &["cat"], vec![]).await, "s1");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_own_name_precedes_a_team_settings_conflict() {
    use a2amx::messaging::TeamScope;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let mut first = common::new_session_request(Some("worker"), &["cat"]);
    if let Request::NewSession(NewSession { team, .. }) = &mut first {
        *team = Some(TeamScope {
            name: "alpha".into(),
            private: true,
            allow: vec![],
            agents: vec![],
        });
    }
    assert!(matches!(
        client.request(first).await.unwrap(),
        Response::Created { .. }
    ));

    let mut second = common::new_session_request(Some("Bad_Name"), &["cat"]);
    if let Request::NewSession(NewSession { team, .. }) = &mut second {
        *team = Some(TeamScope {
            name: "alpha".into(),
            private: false,
            allow: vec![],
            agents: vec![],
        });
    }
    assert_eq!(
        client.request(second).await.unwrap(),
        Response::Error {
            message: INVALID_BAD_NAME.into(),
        }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_own_name_precedes_reset_role_and_heartbeat_errors() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();

    let mut bad_reset = common::new_session_request(Some("Bad_Name"), &["cat"]);
    if let Request::NewSession(NewSession { reset, .. }) = &mut bad_reset {
        *reset = vec!["clear".into()];
    }
    assert_eq!(
        client.request(bad_reset).await.unwrap(),
        Response::Error {
            message: INVALID_BAD_NAME.into(),
        }
    );

    let mut bad_role = common::new_session_request(Some("Bad_Name"), &["cat"]);
    if let Request::NewSession(NewSession { role, .. }) = &mut bad_role {
        *role = Some("".into());
    }
    assert_eq!(
        client.request(bad_role).await.unwrap(),
        Response::Error {
            message: INVALID_BAD_NAME.into(),
        }
    );

    let mut bad_heartbeat = common::new_session_request(Some("Bad_Name"), &["cat"]);
    if let Request::NewSession(NewSession { heartbeat, .. }) = &mut bad_heartbeat {
        *heartbeat = Some(1);
    }
    assert_eq!(
        client.request(bad_heartbeat).await.unwrap(),
        Response::Error {
            message: INVALID_BAD_NAME.into(),
        }
    );

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn zero_dimensions_precede_an_invalid_own_name() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let mut request = common::new_session_request(Some("Bad_Name"), &["cat"]);
    if let Request::NewSession(NewSession { cols, .. }) = &mut request {
        *cols = 0;
    }
    assert_eq!(
        client.request(request).await.unwrap(),
        Response::Error {
            message: "command and nonzero dimensions are required".into(),
        }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn nested_confine_precedes_an_invalid_own_name() {
    use a2amx::confine::ConfineRequest;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let request = Request::Confine {
        confine: ConfineRequest::default(),
        request: Box::new(Request::Confine {
            confine: ConfineRequest::default(),
            request: Box::new(common::new_session_request(Some("Bad_Name"), &["cat"])),
        }),
    };
    assert_eq!(
        client.request(request).await.unwrap(),
        Response::Error {
            message: "nested confinement requests are not allowed".into(),
        }
    );
    daemon.shutdown().await.unwrap();
}
