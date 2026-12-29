use std::net::SocketAddr;

use a2amx::client::{Attachment, BridgeLink, Client};
use a2amx::emulator::Size;
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::Limits;
use a2amx::wire::{BridgeDown, BridgeUp, MessageInfo, NewSession, Request, Response};

use super::*;

struct TestSender {
    home: PathBuf,
    addr: SocketAddr,
    token: String,
}

impl TestSender {
    async fn setup(admin: &mut Client, home: &Path) -> Self {
        let (_, token, addr) = common::new_agent(
            admin,
            home,
            Some("agent-plan"),
            Harness::Generic,
            Deliver::Hold,
        )
        .await;
        Self {
            home: home.to_owned(),
            addr,
            token,
        }
    }

    async fn send(&self, subject: &str, message: &str) -> Response {
        let mut sender = Client::connect_addr(self.addr, &self.token).await.unwrap();
        sender
            .request(Request::SendMessage {
                to: "agent-review".into(),
                subject: subject.into(),
                message: message.into(),
            })
            .await
            .unwrap()
    }

    async fn status(&self, id: &str) -> MessageInfo {
        let mut admin = Client::connect(&self.home).await.unwrap();
        let Response::Status { message } = admin
            .request(Request::MessageStatus { id: id.into() })
            .await
            .unwrap()
        else {
            panic!("expected Status for {id}");
        };
        message
    }
}

struct OmpRecipient {
    sender: TestSender,
    recipient_id: String,
    recipient_token: String,
}

impl OmpRecipient {
    async fn setup(home: &Path, watch: Vec<String>, heartbeat: Option<u64>) -> Self {
        let mut admin = Client::connect(home).await.unwrap();
        let sender = TestSender::setup(&mut admin, home).await;
        let output = tempfile::NamedTempFile::new_in(home).expect("credential capture path");
        let response = admin
            .request(Request::NewSession(NewSession {
                argv: vec![
                    "sh".into(),
                    "-c".into(),
                    "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; printf '\\033[?2004h'; sleep 60".into(),
                ],
                cols: 80,
                rows: 24,
                cwd: None,
                env: vec![("OUT".into(), output.path().to_string_lossy().into_owned())],
                reset: vec![],
                control_from: vec![],
                watch,
                name: Some("agent-review".into()),
                harness: Harness::Omp,
                deliver: Some(Deliver::Auto),
                heartbeat,
                activity: None,
                team: None,
                role: None,
                remote: None,
            }))
            .await
            .unwrap();
        let Response::Created {
            session: recipient_id,
        } = response
        else {
            panic!("expected Created for omp recipient, got {response:?}");
        };
        let (recipient_token, _) = common::eventually(|| async {
            let text = std::fs::read_to_string(output.path()).ok()?;
            let mut lines = text.lines();
            let token = lines.next()?.to_owned();
            let addr = lines.next()?.parse::<SocketAddr>().ok()?;
            (token.len() == 64).then_some((token, addr))
        })
        .await;
        Self {
            sender,
            recipient_id,
            recipient_token,
        }
    }

    async fn connect_bridge(&self) -> BridgeLink {
        let mut link = Client::connect_addr(self.sender.addr, &self.recipient_token)
            .await
            .unwrap()
            .bridge()
            .await
            .unwrap();
        link.send(BridgeUp::Hello {
            protocol: 1,
            omp_version: "18.4.5".into(),
            missing: vec![],
        })
        .await
        .unwrap();
        let reply = tokio::time::timeout(Duration::from_secs(10), link.recv())
            .await
            .unwrap()
            .unwrap()
            .expect("bridge stays open");
        assert_eq!(reply, BridgeDown::Ready);
        link.send(BridgeUp::State {
            idle: true,
            pending: false,
            draft: false,
            queue: None,
            host_pending: None,
            provider: None,
        })
        .await
        .unwrap();
        link
    }

    async fn wait_deliver(&self, link: &mut BridgeLink) -> String {
        let frame = tokio::time::timeout(Duration::from_secs(10), link.recv())
            .await
            .unwrap()
            .unwrap()
            .expect("bridge stays open");
        let BridgeDown::Deliver { id, .. } = frame else {
            panic!("expected BridgeDown::Deliver, got {frame:?}");
        };
        id
    }
}

struct FakeClaudeRecipient {
    sender: TestSender,
    out: PathBuf,
    paste_len: u64,
    _attachment: Attachment,
}

impl FakeClaudeRecipient {
    async fn setup(home: &Path, out: PathBuf, paste_len: u64) -> Self {
        let mut admin = Client::connect(home).await.unwrap();
        let sender = TestSender::setup(&mut admin, home).await;
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_claude.sh");
        let response = admin
            .request(Request::NewSession(NewSession {
                argv: vec!["sh".into(), fixture.to_string_lossy().into_owned()],
                cols: 40,
                rows: 10,
                cwd: None,
                env: vec![
                    ("OUT".into(), out.to_string_lossy().into_owned()),
                    ("PASTE_LEN".into(), paste_len.to_string()),
                    ("MODE".into(), "ready".into()),
                ],
                reset: vec![],
                control_from: vec![],
                watch: vec![],
                name: Some("agent-review".into()),
                harness: Harness::Claude,
                deliver: Some(Deliver::Auto),
                heartbeat: None,
                activity: None,
                team: None,
                role: None,
                remote: None,
            }))
            .await
            .unwrap();
        let Response::Created {
            session: recipient_id,
        } = response
        else {
            panic!("expected Created for fake_claude recipient, got {response:?}");
        };
        common::eventually(|| async { out.with_extension("creds").exists().then_some(()) }).await;
        let attachment = common::attach_ready(
            home,
            &recipient_id,
            Size { cols: 40, rows: 10 },
            Duration::from_secs(10),
        )
        .await;
        Self {
            sender,
            out,
            paste_len,
            _attachment: attachment,
        }
    }

    async fn wait_paste(&self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let path = self.out.with_extension("paste");
        loop {
            if std::fs::metadata(&path).is_ok_and(|meta| meta.len() == self.paste_len) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "paste file did not reach {} bytes within 10s",
                self.paste_len
            );
            tokio::task::yield_now().await;
        }
    }
}

#[tokio::test]
async fn delivering_message_counts_against_recipient_queue_limit() {
    let dir = tempfile::tempdir().unwrap();
    let _daemon = common::start_daemon_in(
        dir.path(),
        Some("host-a"),
        Limits {
            max_pending_per_recipient: 1,
            ..Limits::default()
        },
    )
    .await;
    let case = OmpRecipient::setup(dir.path(), vec![], None).await;
    let mut link = case.connect_bridge().await;

    let Response::Accepted { id: first, .. } = case.sender.send("First", "hello").await else {
        panic!("expected first message accepted");
    };
    assert_eq!(case.wait_deliver(&mut link).await, first);
    assert_eq!(case.sender.status(&first).await.state, "delivering");

    let second = case.sender.send("Second", "hello").await;
    assert!(
        matches!(second, Response::Failed { ref code, .. } if code == "queue_full"),
        "expected queue_full while first message is delivering, got {second:?}"
    );
}

#[tokio::test]
async fn delivering_message_counts_in_session_pending_count() {
    let dir = tempfile::tempdir().unwrap();
    let _daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let case = OmpRecipient::setup(dir.path(), vec![], None).await;
    let mut link = case.connect_bridge().await;

    let Response::Accepted { id: first, .. } = case.sender.send("First", "hello").await else {
        panic!("expected first message accepted");
    };
    assert_eq!(case.wait_deliver(&mut link).await, first);
    assert_eq!(case.sender.status(&first).await.state, "delivering");

    let mut admin = Client::connect(dir.path()).await.unwrap();
    let Response::Sessions { sessions } = admin.request(Request::List).await.unwrap() else {
        panic!("expected Sessions");
    };
    let recipient = sessions
        .into_iter()
        .find(|session| session.id == case.recipient_id)
        .expect("recipient present in session list");
    assert_eq!(recipient.pending, 1);
}

#[tokio::test]
async fn delivering_message_is_marked_daemon_stopped_on_graceful_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");

    let first_daemon = common::start_daemon_in(&state, None, Limits::default()).await;
    let case = FakeClaudeRecipient::setup(&state, dir.path().join("received"), 150).await;

    // Hold a blocking task alive while time is paused so Tokio never auto-advances
    // the 400ms paste gap timer across socket and PTY waits; its timeout also acts
    // as a watchdog against an untimed hang.
    tokio::time::pause();
    let (guard_tx, guard_rx) = std::sync::mpsc::channel::<()>();
    let mut guard =
        tokio::task::spawn_blocking(move || guard_rx.recv_timeout(Duration::from_secs(60)));

    let id = {
        let guarded = async {
            let Response::Accepted { id, .. } = case
                .sender
                .send("Parser issue", "I found the regression in parser.py.")
                .await
            else {
                panic!("expected message accepted");
            };
            case.wait_paste().await;
            assert_eq!(case.sender.status(&id).await.state, "delivering");

            let mut admin = Client::connect(&state).await.unwrap();
            let reply = admin
                .request(Request::Shutdown { now: true })
                .await
                .unwrap();
            assert!(
                matches!(reply, Response::Ok),
                "expected Ok for Shutdown, got {reply:?}"
            );
            first_daemon.stop_requested().await;
            first_daemon.shutdown().await.unwrap();
            id
        };
        tokio::select! {
            id = guarded => id,
            result = &mut guard => {
                panic!("paused-clock watchdog fired before shutdown completed: {result:?}");
            }
        }
    };

    drop(guard_tx);
    assert_eq!(
        guard.await.unwrap(),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    );
    tokio::time::resume();

    let _restarted = common::start_daemon_in(&state, None, Limits::default()).await;
    let message = case.sender.status(&id).await;
    assert_eq!(message.state, "undeliverable");
    assert_eq!(message.detail.as_deref(), Some("daemon_stopped"));
}

#[tokio::test]
async fn delivering_heartbeat_suppresses_duplicate_heartbeat() {
    let dir = tempfile::tempdir().unwrap();
    let _daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let created = admin
        .request(Request::NewSession(NewSession {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "printf '\\033[?2004h'; while :; do printf 'busy\\n'; sleep 1; done".into(),
            ],
            cols: 80,
            rows: 24,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("dev".into()),
            harness: Harness::Generic,
            deliver: Some(Deliver::Hold),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    assert!(matches!(created, Response::Created { .. }));

    let case = OmpRecipient::setup(dir.path(), vec!["dev".into()], Some(1)).await;
    let mut link = case.connect_bridge().await;

    let first_id = case.wait_deliver(&mut link).await;
    let status = case.sender.status(&first_id).await;
    assert_eq!(status.state, "delivering");
    assert_eq!(status.subject, "heartbeat");

    // Keep the first heartbeat unacknowledged across multiple 1s heartbeat ticks
    // (well within the 10s ACK_TIMEOUT).
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(case.sender.status(&first_id).await.state, "delivering");

    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: Some(case.recipient_id.clone()),
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected Messages");
    };
    let heartbeats: Vec<_> = messages
        .iter()
        .filter(|m| m.subject == "heartbeat")
        .collect();
    assert_eq!(
        heartbeats.len(),
        1,
        "expected duplicate heartbeat to be suppressed while first is delivering: {heartbeats:?}"
    );
}
