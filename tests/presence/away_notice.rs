use super::*;
use std::path::Path;

const EXPECTED_BODY: &str = "The owner is away from the computer. You may message them with send_message(to=\"human:owner\").";

/// The owner-away notices a session has received so far.
async fn presence_notices(admin: &mut Client, session: &str) -> Vec<a2amx::wire::MessageInfo> {
    match admin
        .request(Request::ListMessages {
            session: Some(session.to_owned()),
            state: None,
        })
        .await
        .unwrap()
    {
        Response::Messages { messages } => messages
            .into_iter()
            .filter(|message| message.subject == messaging::PRESENCE_SUBJECT)
            .collect(),
        response => panic!("unexpected messages response: {response:?}"),
    }
}

/// Polls up to 100 times, 100 ms apart, until the session has an owner-away notice; panics
/// with "owner-away notice arrives" past that.
async fn wait_for_presence_notice(
    admin: &mut Client,
    session: &str,
) -> Vec<a2amx::wire::MessageInfo> {
    for _ in 0..100 {
        let notices = presence_notices(admin, session).await;
        if !notices.is_empty() {
            return notices;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("owner-away notice arrives");
}

/// A confined remote session named `notice-body` (team scope) that enables bracketed paste and
/// then writes everything it receives to `output`; Auto delivery so the notice reaches the file.
async fn create_body_session(fx: &mut RemoteFixture, output: &Path) -> String {
    let cwd = output
        .parent()
        .expect("output file has a parent fixture directory");
    match fx
        .admin
        .request(Request::Confine {
            confine: ConfineRequest::default(),
            request: Box::new(Request::NewSession(NewSession {
                argv: vec![
                    "sh".into(),
                    "-c".into(),
                    "printf '\\033[?2004h'; exec cat > \"$OUT\"".into(),
                ],
                cols: 120,
                rows: 10,
                cwd: Some(cwd.to_string_lossy().into_owned()),
                env: vec![("OUT".into(), output.to_string_lossy().into_owned())],
                reset: vec![],
                control_from: vec![],
                watch: vec![],
                name: Some("notice-body".into()),
                harness: Harness::Generic,
                deliver: Some(Deliver::Auto),
                team: Some(team_scope(&fx.scope)),
                role: None,
                remote: Some(RemoteMode::Both),
                activity: None,
                heartbeat: None,
            })),
        })
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("session creation failed: {response:?}"),
    }
}

/// A viewer attachment (120x10) of the session; it is not interactive, so it never counts as presence.
async fn attach_viewer(fx: &RemoteFixture, session: &str) -> Attachment {
    Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            session,
            AttachOptions::new(
                Size {
                    cols: 120,
                    rows: 10,
                },
                AttachMode::Viewer { top_rows: 0 },
            ),
        )
        .await
        .unwrap()
}

fn envelope_attr<'a>(envelope: &'a str, name: &str) -> &'a str {
    let marker = format!("{name}=\"");
    let start = envelope.find(&marker).unwrap() + marker.len();
    let end = start + envelope[start..].find('"').unwrap();
    &envelope[start..end]
}

fn envelope_body(envelope: &str) -> String {
    let normalized = envelope.replace('\r', "");
    let start = normalized.find("<a2amx-message").unwrap();
    let closing = "</a2amx-message>";
    let end = normalized.rfind(closing).unwrap() + closing.len();
    let framed = &normalized[start..end];
    framed
        .split_once("\n\n")
        .and_then(|(_, body)| body.strip_suffix("\n</a2amx-message>"))
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn away_notice_is_sent_only_to_the_transitioning_session() {
    let limits = Limits {
        away_secs: 0,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "presence-notice-sessions").await else {
        return;
    };
    let (session_a, _client_a) = fx.sender("notice-session-a", RemoteMode::Both).await;
    let (session_b, _client_b) = fx.sender("notice-session-b", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let mut first = fx.attach(&session_a, Size { cols: 40, rows: 10 }).await;
    let second = fx.attach(&session_b, Size { cols: 40, rows: 10 }).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    first
        .send(ClientFrame::Mode { viewer: true })
        .await
        .unwrap();
    first.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut first).await;
    wait_for_presence_notice(&mut fx.admin, &session_a).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert!(presence_notices(&mut fx.admin, &session_b).await.is_empty());
    drop(second);
    drop(first);
    fx.shutdown().await;
}

#[tokio::test]
async fn away_notice_is_fixed_and_sent_once_to_remote_sessions_only() {
    let limits = Limits {
        away_secs: 3,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "presence-notice").await else {
        return;
    };
    let (sender_id, _client) = fx.sender("notice-sender", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert_eq!(owner_state(&mut fx.admin).await, None);
    assert!(presence_notices(&mut fx.admin, &sender_id).await.is_empty());
    let local_fixture = tempfile::tempdir().unwrap();
    let (non_remote, non_remote_token) = create_confined_with_token(
        &mut fx.admin,
        local_fixture.path(),
        ConfinedAgent::named("notice-local"),
    )
    .await;
    let mut non_remote_client = Client::connect_addr(fx.daemon.addrs()[0], &non_remote_token)
        .await
        .unwrap();
    assert_eq!(owner_state(&mut non_remote_client).await, None);
    let local_attachment = fx.attach(&non_remote, Size { cols: 40, rows: 10 }).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    drop(local_attachment);
    let attachment = fx.attach(&sender_id, Size { cols: 40, rows: 10 }).await;
    drop(attachment);
    let notices = wait_for_presence_notice(&mut fx.admin, &sender_id).await;
    assert_eq!(notices.len(), 1);
    assert!(
        presence_notices(&mut fx.admin, &non_remote)
            .await
            .is_empty()
    );
    let attachment = fx.attach(&sender_id, Size { cols: 40, rows: 10 }).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(presence_notices(&mut fx.admin, &sender_id).await.len(), 1);
    drop(attachment);
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(presence_notices(&mut fx.admin, &sender_id).await.len(), 1);
    fx.shutdown().await;
}

#[tokio::test]
async fn away_notice_body_matches_the_fixed_operator_message() {
    let limits = Limits {
        away_secs: 0,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "presence-body").await else {
        return;
    };
    let fixture = tempfile::tempdir().unwrap();
    let output = tempfile::NamedTempFile::new_in(fixture.path()).unwrap();
    let sender_id = create_body_session(&mut fx, output.path()).await;
    let _gateway = fx.pair().await;
    let (_observer_id, mut observer) = fx.sender("presence-observer", RemoteMode::Both).await;
    assert_eq!(owner_state(&mut observer).await.as_deref(), Some("away"));
    assert!(presence_notices(&mut fx.admin, &sender_id).await.is_empty());
    let attachment = fx
        .attach(
            &sender_id,
            Size {
                cols: 120,
                rows: 10,
            },
        )
        .await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert_eq!(owner_state(&mut observer).await.as_deref(), Some("away"));
    assert!(presence_notices(&mut fx.admin, &sender_id).await.is_empty());
    drop(attachment);
    let viewer = attach_viewer(&fx, &sender_id).await;
    let mut body = None;
    for _ in 0..100 {
        let text = std::fs::read_to_string(output.path()).unwrap_or_default();
        if text.contains(EXPECTED_BODY) && text.contains("</a2amx-message>") {
            body = Some(text);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let body = body.expect("owner-away body arrives");
    assert_eq!(envelope_attr(&body, "from"), "a2amx-daemon@host-a");
    assert_eq!(envelope_attr(&body, "subject"), messaging::PRESENCE_SUBJECT);
    assert_eq!(envelope_body(&body), EXPECTED_BODY);
    assert_eq!(messaging::OWNER_AWAY_BODY, EXPECTED_BODY);
    let notices = presence_notices(&mut fx.admin, &sender_id).await;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].from, "a2amx-daemon@host-a");
    assert_eq!(notices[0].to, "notice-body@host-a");
    drop(viewer);
    fx.shutdown().await;
}

#[tokio::test]
async fn away_notice_is_not_repeated_when_the_owner_returns_with_take_over() {
    let limits = Limits {
        away_secs: 0,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "presence-return").await else {
        return;
    };
    let fixture = tempfile::tempdir().unwrap();
    let output = tempfile::NamedTempFile::new_in(fixture.path()).unwrap();
    let sender_id = create_body_session(&mut fx, output.path()).await;
    let _gateway = fx.pair().await;
    let attachment = fx
        .attach(
            &sender_id,
            Size {
                cols: 120,
                rows: 10,
            },
        )
        .await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    drop(attachment);
    let viewer = attach_viewer(&fx, &sender_id).await;
    wait_for_presence_notice(&mut fx.admin, &sender_id).await;
    let returned = Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            &sender_id,
            AttachOptions {
                force: true,
                ..AttachOptions::new(
                    Size {
                        cols: 120,
                        rows: 10,
                    },
                    AttachMode::Plain,
                )
            },
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(presence_notices(&mut fx.admin, &sender_id).await.len(), 1);
    drop(returned);
    drop(viewer);
    fx.shutdown().await;
}
