#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use a2amx::client::{AttachMode, AttachOptions, Attachment, Client};
use a2amx::confine::ConfineRequest;
use a2amx::emulator::{Scroll, Size};
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::{self, Limits, RemoteMode, code};
use a2amx::wire::{
    ClientFrame, NewSession, RemoteLease, RemoteStatus, Request, Response, ServerFrame,
};
use common::remote_fixture::{RemoteFixture, accepted_id, send_to_owner, take_outbound};
use common::{
    ConfinedAgent, create_confined_with_token, gateway, issue_and_redeem, new_session_request,
    start_confined_daemon, start_confined_daemon_with_limits, start_daemon, team_scope,
};
use std::time::{Duration, Instant};

impl RemoteFixture {
    async fn attach(&self, session: &str, size: Size) -> Attachment {
        Client::connect(self.dir.path())
            .await
            .unwrap()
            .attach(session, AttachOptions::new(size, AttachMode::Plain))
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
        for _ in 0..1500 {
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
}

async fn recv_until(
    attachment: &mut Attachment,
    mut matches: impl FnMut(&ServerFrame) -> bool,
) -> Option<bool> {
    tokio::time::timeout(Duration::from_secs(30), async {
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
    for _ in 0..1500 {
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
