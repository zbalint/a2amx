//! Shared remote-messaging fixture for integration tests.

use super::{
    ConfinedAgent, create_confined_with_team, create_confined_with_token, gateway,
    issue_and_redeem, start_confined_daemon_with_limits, team_scope,
};
use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::messaging::{self, Limits, RemoteMode};
use a2amx::wire::{Request, Response};
use tempfile::TempDir;

pub struct RemoteFixture {
    pub sender_dirs: Vec<TempDir>,
    pub admin: Client,
    pub daemon: Daemon,
    pub dir: TempDir,
    pub scope: String,
}

impl RemoteFixture {
    pub async fn start(limits: Limits, scope: &str) -> Option<Self> {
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

    fn scoped_agent<'a>(&self, name: &'a str, mode: RemoteMode) -> ConfinedAgent<'a> {
        ConfinedAgent {
            remote: Some(mode),
            team: Some(team_scope(&self.scope)),
            ..ConfinedAgent::named(name)
        }
    }

    pub async fn target(&mut self, name: &str, mode: RemoteMode) -> String {
        let fixture = tempfile::tempdir().unwrap();
        let agent = self.scoped_agent(name, mode);
        let session_id = create_confined_with_team(&mut self.admin, fixture.path(), agent).await;
        self.sender_dirs.push(fixture);
        session_id
    }

    pub async fn sender(&mut self, name: &str, mode: RemoteMode) -> (String, Client) {
        let fixture = tempfile::tempdir().unwrap();
        let agent = self.scoped_agent(name, mode);
        let (session_id, token) =
            create_confined_with_token(&mut self.admin, fixture.path(), agent).await;
        self.sender_dirs.push(fixture);
        let client = Client::connect_addr(self.daemon.addrs()[0], &token)
            .await
            .unwrap();
        (session_id, client)
    }

    pub async fn pair(&mut self) -> Client {
        let mut gw = gateway(self.dir.path(), self.daemon.addrs()[0]).await;
        issue_and_redeem(&mut self.admin, &mut gw, &self.scope).await;
        gw
    }

    pub async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}

pub async fn send_to_owner(client: &mut Client, subject: &str, message: &str) -> Response {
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
pub fn accepted_id(response: Response) -> String {
    match response {
        Response::Accepted { id, .. } => id,
        response => panic!("expected Accepted, got {response:?}"),
    }
}

/// The gateway's next outbound message must be exactly `expected`; it is then marked sent.
pub async fn take_outbound(gateway: &mut Client, expected: a2amx::wire::HumanOutboundMessage) {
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
