#![allow(clippy::expect_used, clippy::unwrap_used)]

use a2amx::config::{self, ClientOverrides, Overrides, Source};
use a2amx::layout::Layout;
use a2amx::messaging::Limits;
use std::fs;
use std::net::SocketAddr;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use std::time::Duration;
use tempfile::tempdir;

fn layout() -> (tempfile::TempDir, Layout) {
    let dir = tempdir().unwrap();
    let layout = Layout::new(dir.path().join("root"));
    layout.ensure().unwrap();
    (dir, layout)
}
fn empty_overrides() -> Overrides {
    Overrides {
        listen: vec![],
        host_name: None,
        owner_away_secs: None,
    }
}

fn empty_client_overrides() -> ClientOverrides {
    ClientOverrides {
        prefix: None,
        viewer_after_secs: None,
    }
}
fn source_all(loaded: &config::LoadedDaemon, source: Source) {
    assert!(loaded.sources.iter().all(|(_, actual)| *actual == source));
}

mod client_file;
mod daemon_file;
mod daemon_show;
mod gateway_file;
