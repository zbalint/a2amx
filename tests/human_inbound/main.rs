#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use a2amx::client::Client;
use a2amx::confine::ConfineRequest;
use a2amx::daemon::{Daemon, DaemonConfig};
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, Limits, RemoteMode, code};
use a2amx::wire::{NewSession, Request, Response};
use common::dirs::Dirs;
use common::remote_fixture::{RemoteFixture, accepted_id, send_to_owner, take_outbound};
use common::{
    ConfinedAgent, create_confined, create_confined_with_team, create_confined_with_token,
    error_message, failed_code, failed_message, gateway, issue_and_redeem, issue_code, limits_with,
    new_session_request, new_session_request_with_remote, start_confined_daemon,
    start_confined_daemon_with_limits, team_scope,
};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

mod bot_inbound;
mod bot_reply;
mod gateway_capability;
mod inbound_admission;
mod outbound;
mod rate_limits;
mod remote_mode;

async fn human_inbound(gateway: &mut Client, to: &str, body: &str) -> Response {
    gateway
        .request(Request::HumanInbound {
            to: to.into(),
            body: body.into(),
        })
        .await
        .unwrap()
}

async fn bot_inbound(gateway: &mut Client, to: &str, bot: &str, body: &str) -> Response {
    gateway
        .request(Request::BotInbound {
            to: to.into(),
            bot: bot.into(),
            body: body.into(),
        })
        .await
        .unwrap()
}

async fn send_to(client: &mut Client, to: &str, subject: &str, message: &str) -> Response {
    client
        .request(Request::SendMessage {
            to: to.into(),
            subject: subject.into(),
            message: message.into(),
        })
        .await
        .unwrap()
}

fn assert_refused(response: Response, code: &str, message: &str) {
    assert_eq!(failed_code(response.clone()), code);
    assert_eq!(failed_message(response), message);
}

async fn message_count(admin: &mut Client) -> usize {
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected message listing");
    };
    messages.len()
}
