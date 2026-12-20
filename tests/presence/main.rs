#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use a2amx::client::{AttachMode, Attachment, Client};
use a2amx::confine::ConfineRequest;
use a2amx::daemon::Daemon;
use a2amx::emulator::{Scroll, Size};
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::{self, Limits, RemoteMode, code};
use a2amx::wire::{
    ClientFrame, NewSession, RemoteLease, RemoteStatus, Request, Response, ServerFrame,
};
use common::{
    create_confined_with_token, gateway, issue_and_redeem, new_session_request,
    start_confined_daemon, start_confined_daemon_with_limits, start_daemon, team_scope,
};
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct PresenceFixture {
    sender_dirs: Vec<TempDir>,
    admin: Client,
    daemon: Daemon,
    dir: TempDir,
    scope: String,
}

impl PresenceFixture {
    async fn start(limits: Limits, scope: &str) -> Option<Self> {
        let (dir, daemon) = start_confined_daemon_with_limits(limits).await?;
        let admin = Client::connect(dir.path()).await.unwrap();
        Some(Self {
            sender_dirs: Vec::new(),
            admin,
            daemon,
            dir,
            scope: scope.to_owned(),
        })
    }

    async fn sender(&mut self, name: &str, mode: RemoteMode) -> (String, Client) {
        let fixture = tempfile::tempdir().unwrap();
        let (session_id, token) = create_confined_with_token(
            &mut self.admin,
            fixture.path(),
            name,
            Some(mode),
            Some(team_scope(&self.scope)),
            Harness::Generic,
            Some(Deliver::Hold),
        )
        .await;
        self.sender_dirs.push(fixture);
        let client = Client::connect_addr(self.daemon.addrs()[0], &token)
            .await
            .unwrap();
        (session_id, client)
    }

    async fn pair(&mut self) -> Client {
        let mut gw = gateway(self.dir.path(), self.daemon.addrs()[0]).await;
        issue_and_redeem(&mut self.admin, &mut gw, &self.scope).await;
        gw
    }

    async fn attach(&self, session: &str, size: Size) -> Attachment {
        Client::connect(self.dir.path())
            .await
            .unwrap()
            .attach(session, false, size, AttachMode::Plain)
            .await
            .unwrap()
    }

    async fn exited_session(&mut self) -> String {
        let id = match self
            .admin
            .request(new_session_request(None, &["sh", "-c", "exit 7"]))
            .await
            .unwrap()
        {
            Response::Created { session } => session,
            response => panic!("session creation failed: {response:?}"),
        };
        let mut exited = false;
        for _ in 0..100 {
            let response = self.admin.request(Request::List).await.unwrap();
            let Response::Sessions { sessions } = response else {
                panic!("list failed");
            };
            if sessions
                .into_iter()
                .any(|session| session.id == id && session.exit_code == Some(7))
            {
                exited = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(exited, "session exits with code 7");
        id
    }

    async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}

async fn send_to_owner(client: &mut Client, subject: &str, message: &str) -> Response {
    client
        .request(Request::SendMessage {
            to: messaging::HUMAN_SESSION.into(),
            subject: subject.into(),
            message: message.into(),
        })
        .await
        .unwrap()
}

/// The id of an accepted send; any other response fails the test with it.
fn accepted_id(response: Response) -> String {
    match response {
        Response::Accepted { id, .. } => id,
        response => panic!("expected Accepted, got {response:?}"),
    }
}

/// The gateway's next outbound message must be exactly `expected`; it is then marked sent.
async fn take_outbound(gateway: &mut Client, expected: a2amx::wire::HumanOutboundMessage) {
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(expected.clone()),
        }
    );
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: expected.id,
                sent: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
}

async fn recv_until(
    attachment: &mut Attachment,
    mut matches: impl FnMut(&ServerFrame) -> bool,
) -> Option<bool> {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match attachment.recv().await.unwrap() {
                Some(frame) if matches(&frame) => break true,
                Some(_) => {}
                None => break false,
            }
        }
    })
    .await
    .ok()
}

async fn recv_exit(attachment: &mut Attachment) {
    let exited = recv_until(attachment, |frame| matches!(frame, ServerFrame::Exit(7)))
        .await
        .unwrap();
    assert!(exited);
}

async fn owner_state(client: &mut Client) -> Option<String> {
    match client.request(Request::ListAgents).await.unwrap() {
        Response::Agents { owner, .. } => owner,
        response => panic!("unexpected list_agents response: {response:?}"),
    }
}

async fn receive_data(attachment: &mut Attachment) {
    let received = recv_until(attachment, |frame| matches!(frame, ServerFrame::Data(_)))
        .await
        .expect("viewer receives redraw data");
    assert!(received, "viewer attachment closed");
}

async fn poll_until(mut check: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..100 {
        if check().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

mod away_notice;
mod owner_presence;
mod presence_clock;
mod remote_status;
mod viewers;
