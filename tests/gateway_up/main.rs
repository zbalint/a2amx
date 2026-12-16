#![allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../common/mod.rs"]
mod common;

mod argv;
mod gateway_template;
mod launch_refusals;
mod sandbox;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

fn write_private(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn prepare_gateway_files(home: &Path) {
    let layout = a2amx::layout::Layout::new(home.to_owned());
    layout.ensure().unwrap();
    for (path, contents) in [
        (layout.discord_token(), "bot-token\n"),
        (layout.gateway_config(), "guild_id = \"123\"\n"),
        (layout.pairing(), r#"{"guild_id":"123","user_id":"456"}"#),
    ] {
        write_private(&path, contents);
    }
}

fn prepare_state(home: &Path) {
    let layout = a2amx::layout::Layout::new(home.to_owned());
    layout.ensure().unwrap();
    prepare_gateway_files(home);
    for (path, contents) in [
        (layout.admin_token(), "admin-secret\n"),
        (layout.link_addr(), "127.0.0.1:1\n"),
        (layout.link_gateway_token(), "gateway-secret\n"),
    ] {
        write_private(&path, contents);
    }
}

fn run_gateway_up(home: &Path, pair: bool, path: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    command.args(["--home"]).arg(home).args(["gateway", "up"]);
    if pair {
        command.arg("--pair");
    }
    command
        .env("PATH", path)
        .env("HOME", "/tmp/fake-home")
        .env("A2AMX_TOKEN", "fake-token")
        .output()
        .unwrap()
}

fn assert_error_contains(output: Output, needle: &str) {
    assert!(
        !output.status.success(),
        "command unexpectedly succeeded: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(needle),
        "stderr did not contain {needle:?}: stdout={} stderr={stderr}",
        String::from_utf8_lossy(&output.stdout)
    );
}
