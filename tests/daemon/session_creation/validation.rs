use super::*;
use a2amx::wire::ActivityWatch;

const NEEDS_COMMAND_AND_SIZE: &str = "command and nonzero dimensions are required";

fn empty_activity() -> Option<ActivityWatch> {
    Some(ActivityWatch {
        working_after: None,
        idle_after: None,
    })
}

fn bad_team() -> TeamScope {
    TeamScope {
        private: true,
        ..common::team_scope("Bad_Team")
    }
}

fn worker() -> NewSession {
    NewSession {
        name: Some("worker".into()),
        ..generic_session(&["cat"])
    }
}

type SessionEdit = fn(&mut NewSession);

/// Each row edits a fresh `base()` request and the daemon refuses the result with the row's text.
async fn assert_edits_refused(
    client: &mut Client,
    base: impl Fn() -> NewSession,
    rows: &[(SessionEdit, &str)],
) {
    for (edit, expected) in rows {
        let mut session = base();
        edit(&mut session);
        assert_new_session_refused(client, session, expected).await;
    }
}

#[tokio::test]
async fn new_session_refuses_an_invalid_request_shape() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (|s| s.argv.clear(), NEEDS_COMMAND_AND_SIZE),
            (|s| s.cols = 0, NEEDS_COMMAND_AND_SIZE),
            (|s| s.rows = 0, NEEDS_COMMAND_AND_SIZE),
            (
                |s| s.reset = vec!["clear".into()],
                "reset step 1 must start with '/'",
            ),
            (|s| s.role = Some("".into()), "role must not be empty"),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_refuses_bad_names_watch_lists_and_heartbeats() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (
                |s| s.control_from = vec!["Bad_Name".into()],
                "control_from entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| s.watch = vec!["Bad_Name".into()],
                "watch entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (|s| s.watch = vec!["worker".into()], "session worker watches itself"),
            (
                |s| {
                    s.watch = vec!["peer".into()];
                    s.heartbeat = Some(0);
                },
                "invalid heartbeat \"0s\": expected a number followed by s, m or h, from 1s to 24h",
            ),
            (
                |s| s.heartbeat = Some(1),
                "session worker: heartbeat needs a non-empty watch",
            ),
            (
                |s| s.name = Some("Bad_Name".into()),
                "invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_reports_the_command_or_control_from_error_before_a_later_one() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (
                |s| {
                    s.argv.clear();
                    s.control_from = vec!["Bad_Name".into()];
                },
                NEEDS_COMMAND_AND_SIZE,
            ),
            (
                |s| {
                    s.control_from = vec!["Bad_Name".into()];
                    s.watch = vec!["worker".into()];
                },
                "control_from entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_refused_new_session_does_not_consume_a_session_number() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_new_session_refused(
        &mut client,
        NewSession {
            cols: 0,
            ..generic_session(&["cat"])
        },
        NEEDS_COMMAND_AND_SIZE,
    )
    .await;
    assert_eq!(create(&mut client, &["cat"], vec![]).await, "s1");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_input_checks_are_refused_in_a_fixed_order() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        || generic_session(&["sh", "-c", "sleep 30"]),
        &[
            (
                |s| {
                    s.argv.clear();
                    s.reset = vec!["bad".into()];
                },
                NEEDS_COMMAND_AND_SIZE,
            ),
            (
                |s| {
                    s.reset = vec!["bad".into()];
                    s.control_from = vec!["Bad_Name".into()];
                },
                "reset step 1 must start with '/'",
            ),
            (
                |s| {
                    s.watch = vec!["Bad_Name".into()];
                    s.heartbeat = Some(0);
                },
                "watch entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| s.heartbeat = Some(0),
                "invalid heartbeat \"0s\": expected a number followed by s, m or h, from 1s to 24h",
            ),
            (
                |s| {
                    s.heartbeat = Some(10);
                    s.activity = empty_activity();
                },
                "session unnamed: heartbeat needs a non-empty watch",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_activity_team_role_and_remote_checks_are_refused_in_a_fixed_order() {
    use a2amx::messaging::RemoteMode;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        || generic_session(&["sh", "-c", "sleep 30"]),
        &[
            (
                |s| {
                    s.activity = empty_activity();
                    s.team = Some(bad_team());
                },
                "session unnamed: activity needs a non-empty watch",
            ),
            (
                |s| {
                    s.team = Some(bad_team());
                    s.role = Some("".into());
                },
                "team: invalid name \"Bad_Team\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| {
                    s.role = Some("".into());
                    s.remote = Some(RemoteMode::Both);
                },
                "role must not be empty",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn confinement_without_cwd_is_refused_even_when_the_team_scope_conflicts_with_a_running_team()
{
    use a2amx::confine::ConfineRequest;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    create_session(
        &mut client,
        NewSession {
            name: Some("worker".into()),
            team: Some(TeamScope {
                private: true,
                ..common::team_scope("alpha")
            }),
            ..generic_session(&["sh", "-c", "sleep 30"])
        },
    )
    .await;
    let confined = NewSession {
        name: Some("other".into()),
        team: Some(common::team_scope("alpha")),
        ..generic_session(&["sh", "-c", "sleep 30"])
    };
    assert_eq!(
        client
            .request(Request::Confine {
                confine: ConfineRequest::default(),
                request: Box::new(Request::NewSession(confined)),
            })
            .await
            .unwrap(),
        Response::Error {
            message: "confinement requires an explicit cwd".into()
        }
    );
    daemon.shutdown().await.unwrap();
}
