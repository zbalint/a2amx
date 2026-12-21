#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use a2amx::client::Client;
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::TeamScope;
use a2amx::wire::{NewSession, Request, Response};
use common::TeamAgent;
use common::dirs::Dirs;
use common::pty::PtyHarness;
use std::path::Path;
use std::time::{Duration, Instant};

fn scope(name: &str, private: bool, allow: &[&str]) -> TeamScope {
    scope_with_agents(name, private, allow, &[])
}

fn scope_with_agents(name: &str, private: bool, allow: &[&str], agents: &[&str]) -> TeamScope {
    TeamScope {
        name: name.into(),
        private,
        allow: allow.iter().map(|entry| (*entry).to_owned()).collect(),
        agents: agents.iter().map(|entry| (*entry).to_owned()).collect(),
    }
}

async fn session(admin: &mut Client, dir: &Path, agent: TeamAgent<'_>) -> (String, Client) {
    let (id, token, address) = common::new_team_agent(admin, dir, agent).await;
    let client = Client::connect_addr(address, &token).await.unwrap();
    (id, client)
}

mod team_up_remote;
mod team_validation;
mod team_visibility;
