#[path = "../common/status_layout.rs"]
mod status_layout_helpers;

use a2amx::harness::Harness;
use a2amx::status;
use a2amx::wire::{Activity, QuotaInfo, RemoteLease, RemoteStatus, StatusInfo, TeamMember};
use status_layout_helpers::{bar_text, full_remote_status, info, region, team_member, visible};

const PRE: &str = "\x1b7\x1b[23;1H\x1b[0m\x1b[2K\x1b[38;5;240m";
const BAR: &str = "\x1b[0m\x1b[24;1H\x1b[0m\x1b[38;5;252;48;5;236m";
const POST: &str = "\x1b[0m\x1b8";

fn styled_bar(rule_len: usize, body: &str) -> Vec<u8> {
    format!("{PRE}{}{BAR}{body}{POST}", "─".repeat(rule_len)).into_bytes()
}

fn bar_bytes(name: &str, info: &StatusInfo, cols: u16) -> Vec<u8> {
    status::render(&status::StatusBar::new(name, Some(info), 2), cols, 24)
}

mod bar_details;
mod hold;
mod remote;
mod styling_and_edges;
mod team_line;
