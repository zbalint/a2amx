use super::*;

use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Stdio;

use a2amx::gateway_launch::{LaunchPlan, sandbox_argv};
use tokio::io::{AsyncBufReadExt, BufReader as AsyncBufReader};

const PERL_CONNECT_PROBE: &str = r#"use IO::Socket::UNIX;
for my $path (@ARGV) {
  my $socket = IO::Socket::UNIX->new(Peer => $path);
  exit 1 if $socket;
}
exit 0
"#;

const PYTHON_CONNECT_PROBE: &str = r#"import socket
import sys
for path in sys.argv[1:]:
    try:
        socket.socket(socket.AF_UNIX).connect(path)
    except OSError:
        pass
    else:
        raise SystemExit(1)
"#;

fn bwrap_for_test() -> Option<PathBuf> {
    let bwrap = match a2amx::confine::resolve_bwrap(None) {
        Ok(path) => path,
        Err(error) => {
            if std::env::var_os("A2AMX_REQUIRE_BWRAP").is_some() {
                panic!("bubblewrap is required for this test: {error}");
            }
            println!("skipping real-bubblewrap test: {error}");
            return None;
        }
    };
    a2amx::confine::preflight(&bwrap).expect("bubblewrap preflight");
    Some(bwrap)
}

fn shell_layout(home: &Path, bwrap: &Path, rust_log: Option<&str>) -> (LaunchPlan, String) {
    let exe = fs::canonicalize("/bin/sh").unwrap();
    (
        LaunchPlan {
            bwrap: bwrap.to_owned(),
            layout: a2amx::layout::Layout::new(fs::canonicalize(home).unwrap()),
            exe,
            rust_log: rust_log.map(str::to_owned),
            resolv_target: None,
            die_with_parent: true,
            provider: a2amx::config::Provider::Discord,
        },
        fs::canonicalize("/bin/sh")
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    )
}

fn run_sandbox(layout: &LaunchPlan, inner: &[String], env: &[(&str, &str)]) -> Output {
    let argv = sandbox_argv(layout, inner);
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().unwrap()
}

async fn kill_and_panic(child: &mut tokio::process::Child, message: String) -> ! {
    let _ = child.kill().await;
    let _ = child.wait().await;
    panic!("{message}");
}

async fn read_link_address(
    reader: &mut AsyncBufReader<tokio::process::ChildStdout>,
    child: &mut tokio::process::Child,
    which: &str,
    expected: &str,
) {
    let mut line = String::new();
    match tokio::time::timeout(
        std::time::Duration::from_secs(10),
        reader.read_line(&mut line),
    )
    .await
    {
        Ok(result) => result.unwrap(),
        Err(error) => {
            kill_and_panic(
                child,
                format!("timed out waiting for {which} link address: {error}"),
            )
            .await;
        }
    };
    let trimmed = line.trim();
    if trimmed != expected {
        kill_and_panic(
            child,
            format!("{which} link address was {trimmed:?}, expected {expected}"),
        )
        .await;
    }
}

#[test]
fn sandbox_hides_state_host_and_limits_writes_to_gateway() {
    let Some(bwrap) = bwrap_for_test() else {
        return;
    };
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    prepare_state(home.path());
    let (layout, shell) = shell_layout(home.path(), &bwrap, None);
    let state = layout.layout.root().to_string_lossy().into_owned();
    let script = r#"set -eu
test -r "$1/config/gateway.toml"
test -r "$1/config/secrets/discord.token"
set +e
(printf x > "$1/run/link/x") 2>/dev/null
link_status=$?
set -e
test "$link_status" -ne 0
printf x > "$1/state/gateway/x"
test "$(cat "$1/state/gateway/x")" = x
"#;
    let inner = vec![shell, "-c".into(), script.into(), "probe".into(), state];
    let output = run_sandbox(&layout, &inner, &[]);
    assert!(
        output.status.success(),
        "sandbox probe failed status={:?}: {}{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(home.path().join("state/gateway/x").is_file());
    assert!(!home.path().join("run/link/x").exists());
    assert!(!home.path().join("marker").exists());
}

#[test]
fn sandbox_blocks_same_user_unix_sockets_and_host_runtime_bus() {
    let Some(bwrap) = bwrap_for_test() else {
        return;
    };
    let python = if Path::new("/usr/bin/python3").exists() {
        fs::canonicalize("/usr/bin/python3").unwrap()
    } else if Path::new("/usr/bin/perl").exists() {
        fs::canonicalize("/usr/bin/perl").unwrap()
    } else {
        println!("skipping Unix socket test: neither python3 nor perl exists");
        return;
    };
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let outside = home.path().join("outside.sock");
    let listener = UnixListener::bind(&outside).unwrap();
    let mut sockets = vec![outside];
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        let bus = PathBuf::from(runtime).join("bus");
        if fs::metadata(&bus)
            .map(|metadata| metadata.file_type().is_socket())
            .unwrap_or(false)
        {
            sockets.push(bus);
        }
    }
    let script = if python.ends_with("perl") {
        PERL_CONNECT_PROBE
    } else {
        PYTHON_CONNECT_PROBE
    };
    let state = fs::canonicalize(home.path()).unwrap();
    let layout = LaunchPlan {
        bwrap: bwrap.clone(),
        layout: a2amx::layout::Layout::new(state.clone()),
        exe: python.clone(),
        rust_log: None,
        resolv_target: None,
        die_with_parent: true,
        provider: a2amx::config::Provider::Discord,
    };
    let mut inner = vec![
        python.to_string_lossy().into_owned(),
        "-c".into(),
        script.into(),
    ];
    inner.extend(
        sockets
            .iter()
            .map(|path| path.to_string_lossy().into_owned()),
    );
    let output = run_sandbox(&layout, &inner, &[]);
    drop(listener);
    assert!(
        output.status.success(),
        "socket probe unexpectedly connected: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn sandbox_clears_environment_except_path_pwd_and_rust_log() {
    let Some(bwrap) = bwrap_for_test() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let env_exe = fs::canonicalize("/usr/bin/env").unwrap();
    let state = fs::canonicalize(home.path()).unwrap();
    let layout = LaunchPlan {
        bwrap,
        layout: a2amx::layout::Layout::new(state.clone()),
        exe: env_exe.clone(),
        rust_log: Some("trace".into()),
        resolv_target: None,
        die_with_parent: true,
        provider: a2amx::config::Provider::Discord,
    };
    let inner = vec![env_exe.to_string_lossy().into_owned()];
    let output = run_sandbox(
        &layout,
        &inner,
        &[
            ("HOME", "/tmp/fake-home"),
            ("A2AMX_TOKEN", "fake-token"),
            ("A2AMX_BIN", "fake-bin"),
        ],
    );
    assert!(output.status.success(), "env failed: {:?}", output);
    let mut lines = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    lines.sort();
    let mut expected = vec![
        "PATH=/usr/local/bin:/usr/bin:/bin".to_owned(),
        format!("PWD={}", state.join("state/gateway").display()),
        "RUST_LOG=trace".to_owned(),
    ];
    expected.sort();
    assert_eq!(lines, expected);
}

#[tokio::test]
async fn sandbox_link_mount_sees_new_address_after_daemon_restart() {
    let Some(bwrap) = bwrap_for_test() else {
        return;
    };
    let (home, daemon) = common::start_daemon().await;
    let old_address = daemon.addrs()[0].to_string();
    let root_layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    root_layout.ensure().unwrap();
    prepare_gateway_files(home.path());
    fs::write(root_layout.link_addr(), format!("{old_address}\n")).unwrap();
    let (layout, shell) = shell_layout(home.path(), &bwrap, None);
    let state = layout.layout.root().to_string_lossy().into_owned();
    let script = r#"set -eu
cat "$1/run/link/addr"
while [ ! -e "$1/state/gateway/release" ]; do sleep 0.01; done
cat "$1/run/link/addr"
"#;
    let inner = vec![shell, "-c".into(), script.into(), "probe".into(), state];
    let argv = sandbox_argv(&layout, &inner);
    let mut child = tokio::process::Command::new(&argv[0])
        .args(&argv[1..])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = AsyncBufReader::new(stdout);
    read_link_address(&mut reader, &mut child, "initial", &old_address).await;

    daemon.shutdown().await.unwrap();
    let restarted = common::start_daemon_in(
        home.path(),
        Some("host-a"),
        a2amx::messaging::Limits::default(),
    )
    .await;
    let new_address = restarted.addrs()[0].to_string();
    fs::write(home.path().join("state/gateway/release"), b"ready\n").unwrap();
    read_link_address(&mut reader, &mut child, "restarted", &new_address).await;
    let status = match tokio::time::timeout(std::time::Duration::from_secs(10), child.wait()).await
    {
        Ok(result) => result.unwrap(),
        Err(error) => {
            kill_and_panic(
                &mut child,
                format!("timed out waiting for sandbox child exit: {error}"),
            )
            .await;
        }
    };
    assert_eq!(status.code(), Some(0));
    restarted.shutdown().await.unwrap();
}
