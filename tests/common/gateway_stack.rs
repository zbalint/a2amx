#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]

use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::gateway::Gateway;
use a2amx::messaging::{Limits, RemoteMode};
use tempfile::TempDir;

use super::{
    ConfinedAgent, create_confined_with_token, gateway, issue_and_redeem,
    start_confined_daemon_with_limits, team_scope,
};

pub struct Stack {
    pub fixture: TempDir,
    pub admin: Client,
    pub daemon: Daemon,
    pub dir: TempDir,
}

impl Stack {
    pub async fn start() -> Option<Self> {
        Self::start_with(Limits::default()).await
    }

    pub async fn start_with(limits: Limits) -> Option<Self> {
        let (dir, daemon) = start_confined_daemon_with_limits(limits).await?;
        let admin = Client::connect(dir.path()).await.unwrap();
        let fixture = tempfile::tempdir().unwrap();
        Some(Self {
            fixture,
            admin,
            daemon,
            dir,
        })
    }

    pub async fn client(&self) -> Client {
        gateway(self.dir.path(), self.daemon.addrs()[0]).await
    }

    pub async fn pair(&mut self, team: &str) -> Client {
        let mut client = self.client().await;
        issue_and_redeem(&mut self.admin, &mut client, team).await;
        client
    }

    /// One `agent` call per stack: `create_confined_with_token` writes the token to a fixed path
    /// under `fixture`, so a second call on the same stack could read the first agent's token.
    pub async fn agent(&mut self, name: &str, mode: RemoteMode, team: &str) -> (String, Client) {
        let (session_id, token) = create_confined_with_token(
            &mut self.admin,
            self.fixture.path(),
            ConfinedAgent {
                remote: Some(mode),
                team: Some(team_scope(team)),
                deliver: None,
                ..ConfinedAgent::named(name)
            },
        )
        .await;
        let sender = Client::connect_addr(self.daemon.addrs()[0], token.trim())
            .await
            .unwrap();
        (session_id, sender)
    }

    pub fn gateway(&self) -> Gateway {
        Gateway::new(
            self.dir.path().join("gateway-seen.json"),
            "UOWNER".into(),
            "CCTRL".into(),
        )
        .unwrap()
    }

    pub async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}
