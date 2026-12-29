use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use a2amx::harness::{ClaudeArgvOptions, wire_claude_argv};
use serde_json::{Value, json};
use tempfile::TempDir;

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub fn payload(reset: u64) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "rate_limits": {
            "five_hour": {"used_percentage": 23, "resets_at": reset},
            "seven_day": {"used_percentage": 41, "resets_at": reset}
        }
    }))
    .unwrap()
}

pub fn wired_statusline(settings: Value, exe: &Path) -> Value {
    let cwd = TempDir::new().unwrap();
    let config_dir = TempDir::new().unwrap();
    let argv = wire_claude_argv(ClaudeArgvOptions {
        argv: vec!["claude".into(), "--settings".into(), settings.to_string()],
        exe,
        cwd: cwd.path(),
        config_dir: config_dir.path(),
        authorize_peers: false,
        role: None,
        channel: false,
    })
    .unwrap();
    let settings_index = argv.iter().position(|arg| arg == "--settings").unwrap();
    serde_json::from_str(&argv[settings_index + 1]).unwrap()
}
