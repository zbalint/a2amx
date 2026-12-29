#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

mod cli_modes;
mod composed_command;
mod daemon_reports;
mod support;

use serde_json::json;
use support::{now_unix, payload, wired_statusline};

fn sized_payload(size: usize, reset: u64) -> Vec<u8> {
    let rate_limits = serde_json::to_vec(&json!({
        "rate_limits": {
            "five_hour": {"used_percentage": 23, "resets_at": reset},
            "seven_day": {"used_percentage": 41, "resets_at": reset}
        }
    }))
    .unwrap();
    let prefix_len = rate_limits.len() - 1 + b",\"padding\":\"".len();
    let suffix_len = b"\"}".len();
    assert!(size >= prefix_len + suffix_len);
    let mut input = rate_limits[..rate_limits.len() - 1].to_vec();
    input.extend_from_slice(b",\"padding\":\"");
    input.extend(std::iter::repeat_n(b'x', size - prefix_len - suffix_len));
    input.extend_from_slice(b"\"}");
    input
}
