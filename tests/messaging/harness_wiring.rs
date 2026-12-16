#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::*;

mod argv;
mod settings;
mod settings_errors;
mod status_line;

fn wire_plain(args: &[&str], cwd: &Path, config_dir: &Path) -> anyhow::Result<Vec<String>> {
    harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: args.iter().map(|arg| (*arg).to_owned()).collect(),
        exe: Path::new("/usr/bin/a2amx"),
        cwd,
        config_dir,
        authorize_peers: false,
        role: None,
        channel: false,
    })
}

fn merged_settings(argv: &[String]) -> serde_json::Value {
    let settings_index = argv
        .iter()
        .position(|argument| argument == "--settings")
        .expect("settings flag");
    serde_json::from_str(&argv[settings_index + 1]).expect("merged settings JSON")
}
