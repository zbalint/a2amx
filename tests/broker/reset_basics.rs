use super::*;
use common::TeamAgent;

/// The screen lines of `session`, read through `client`.
async fn screen_lines(client: &mut Client, session: &str) -> Vec<String> {
    match client
        .request(Request::Screen {
            session: session.to_owned(),
        })
        .await
        .unwrap_or_else(|err| panic!("screen request: {err}"))
    {
        Response::Screen { lines } => lines,
        response => panic!("unexpected screen response: {response:?}"),
    }
}

/// Polls the screen of `session` until a line contains `needle`; returns the lines.
async fn wait_for_screen_text(dir: &Path, session: &str, needle: &str) -> Vec<String> {
    common::eventually(|| async {
        let mut client = Client::connect(dir)
            .await
            .unwrap_or_else(|err| panic!("connect client: {err}"));
        let lines = screen_lines(&mut client, session).await;
        lines
            .iter()
            .any(|line| line.contains(needle))
            .then_some(lines)
    })
    .await
}

#[tokio::test]
async fn reset_denies_unlisted_and_unnamed_senders_without_touching_the_screen() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_other_id, other_token, other_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("other"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let (_unnamed_id, unnamed_token, unnamed_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        None,
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        Harness::Generic,
        "printf '\\033[?2004h'; cat",
        &[],
    )
    .await;
    let screen_before = screen_lines(&mut admin, &target).await;

    let mut other = Client::connect_addr(other_addr, &other_token)
        .await
        .unwrap();
    assert_reset_not_permitted(&mut other, target.clone()).await;
    assert_eq!(screen_lines(&mut admin, &target).await, screen_before);

    let mut unnamed = Client::connect_addr(unnamed_addr, &unnamed_token)
        .await
        .unwrap();
    assert_reset_not_permitted(&mut unnamed, target.clone()).await;
    assert_eq!(screen_lines(&mut admin, &target).await, screen_before);

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_runs_the_sequence_for_a_listed_controller() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_sender_id, sender_token, sender_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        Harness::Generic,
        "printf '\\033[?2004h'; cat",
        &[],
    )
    .await;
    common::ready::wait_until_session_ready(dir.path(), &target).await;

    let mut sender = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let allowed = sender
        .request(Request::Reset { session: target })
        .await
        .unwrap();
    assert!(matches!(allowed, Response::Reset { steps: 1 }));

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_holds_message_delivery_until_sequence_finishes() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_sender_id, sender_token, sender_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        Harness::Generic,
        "printf '\\033[?2004h'; cat",
        &["/clear", "/second"],
    )
    .await;
    common::ready::wait_until_session_ready(dir.path(), &target).await;
    let target_for_reset = target.clone();
    let mut resetter = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let reset_task = tokio::spawn(async move {
        resetter
            .request(Request::Reset {
                session: target_for_reset,
            })
            .await
            .unwrap()
    });
    wait_for_screen_text(dir.path(), &target, "/clear").await;
    let mut sender = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let accepted = send(&mut sender, "target@host-a", "during-reset", "queued").await;
    assert!(matches!(
        accepted,
        Response::Accepted {
            recipient_hold: Some(reason),
            ..
        } if reason == "deliver_hold"
    ));
    assert!(matches!(
        reset_task.await.unwrap(),
        Response::Reset { steps: 2 }
    ));
    wait_for_screen_text(dir.path(), &target, "queued").await;
    daemon.shutdown().await.unwrap();
}

async fn exited_reset_target(admin: &mut Client, dir: &Path) -> String {
    let Response::Created { session: target } = admin
        .request(common::new_session_request(
            Some("exited-target"),
            &["sh", "-c", "exit 0"],
        ))
        .await
        .unwrap()
    else {
        panic!("unexpected target response");
    };
    common::eventually(|| async {
        let mut client = Client::connect(dir).await.unwrap();
        let Response::Sessions { sessions } = client.request(Request::List).await.unwrap() else {
            return None;
        };
        sessions
            .into_iter()
            .find(|session| session.id == target && session.exit_code == Some(0))
    })
    .await;
    target
}

#[tokio::test]
async fn reset_unknown_target_reports_literal_unknown_session_error() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let unknown = admin
        .request(Request::Reset {
            session: "missing-target".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        unknown,
        Response::Failed {
            code: "unknown_session".into(),
            message: "unknown session".into(),
        }
    );
    daemon.shutdown().await.unwrap();
}

async fn assert_reset_not_permitted(client: &mut Client, target: String) {
    let denied = client
        .request(Request::Reset { session: target })
        .await
        .unwrap();
    assert_eq!(
        denied,
        Response::Failed {
            code: "not_permitted".into(),
            message: "sender is not permitted to reset this session".into(),
        }
    );
}

#[tokio::test]
async fn reset_checks_permission_before_exited_for_unlisted_sender() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_other_id, _other_token, mut other) =
        hold_session(&mut admin, dir.path(), Some("other")).await;
    let target = exited_reset_target(&mut admin, dir.path()).await;
    assert_reset_not_permitted(&mut other, target).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_exited_target_by_admin_reports_literal_exited_error() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let target = exited_reset_target(&mut admin, dir.path()).await;
    let exited = admin
        .request(Request::Reset { session: target })
        .await
        .unwrap();
    assert_eq!(
        exited,
        Response::Failed {
            code: "exited".into(),
            message: "session has exited".into(),
        }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_rejects_self_even_when_listed_in_control_from() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (self_id, self_token, self_addr) = common::new_team_agent(
        &mut admin,
        dir.path(),
        TeamAgent {
            control_from: &["self-controller"],
            ..TeamAgent::named("self-controller")
        },
    )
    .await;
    let mut self_client = Client::connect_addr(self_addr, &self_token).await.unwrap();
    assert_reset_not_permitted(&mut self_client, self_id).await;
    daemon.shutdown().await.unwrap();
}
