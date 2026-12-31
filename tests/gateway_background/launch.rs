use super::common;
use a2amx::gateway_proc;
use rustix::process::Pid;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::process::Command as AsyncCommand;

fn bwrap_for_test() -> Option<std::path::PathBuf> {
    match a2amx::confine::resolve_bwrap(None) {
        Ok(path) => {
            a2amx::confine::preflight(&path).expect("bubblewrap preflight");
            Some(path)
        }
        Err(error) if std::env::var_os("A2AMX_REQUIRE_BWRAP").is_some() => {
            panic!("bubblewrap is required for this test: {error}")
        }
        Err(error) => {
            println!("skipping real-bubblewrap test: {error}");
            None
        }
    }
}

fn write_file(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

async fn gateway_command(home: &Path, args: &[&str]) -> std::process::Output {
    let home = home.to_owned();
    let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_a2amx"))
            .args(["--home"])
            .arg(home)
            .args(args)
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}

async fn prepare_real_gateway(home: &Path, discord: &common::fake_discord::FakeDiscord) {
    let layout = a2amx::layout::Layout::new(home.to_owned());
    layout.ensure().unwrap();
    write_file(&layout.discord_token(), "fake-token\n");
    write_file(
        &layout.gateway_config(),
        &format!(
            "guild_id = \"123\"\napi_base = \"{}\"\ngateway_url = \"{}\"\n",
            discord.api_base, discord.gateway_url
        ),
    );
    write_file(&layout.pairing(), r#"{"guild_id":"123","user_id":"456"}"#);
    a2amx::relay_files::write_token(
        home,
        a2amx::config::Provider::Discord,
        a2amx::relay_files::TokenKind::Bot,
        "fake-token",
    )
    .unwrap();
}

const DEAD_ENDPOINT_CONFIG: &str =
    "guild_id = \"123\"\napi_base = \"http://127.0.0.1:1\"\ngateway_url = \"ws://127.0.0.1:1\"\n";

async fn rig() -> Option<(
    tempfile::TempDir,
    a2amx::daemon::Daemon,
    common::fake_discord::FakeDiscord,
)> {
    let _bwrap = bwrap_for_test()?;
    let (home, daemon) = common::start_daemon().await;
    let discord = common::fake_discord::FakeDiscord::new("123", 2).await;
    prepare_real_gateway(home.path(), &discord).await;
    Some((home, daemon, discord))
}

fn unpair(home: &Path) {
    fs::remove_file(home.join("state/gateway/pairing.json")).unwrap();
}

fn gateway_pid(home: &Path) -> Option<u32> {
    fs::read_to_string(home.join("run/gateway.pid"))
        .ok()
        .and_then(|text| text.trim().parse().ok())
}

async fn finish(child: tokio::process::Child, what: &str) -> std::process::Output {
    tokio::time::timeout(std::time::Duration::from_secs(20), child.wait_with_output())
        .await
        .expect(what)
        .unwrap()
}

async fn stderr_to_end(
    lines: &mut tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStderr>>,
) -> String {
    let mut text = String::new();
    while let Some(line) = lines.next_line().await.unwrap() {
        text.push_str(&line);
        text.push('\n');
    }
    text
}

async fn up_background(home: &Path, rust_log: Option<&str>) -> u32 {
    let home_path = home.to_owned();
    let rust_log = rust_log.map(str::to_owned);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::task::spawn_blocking(move || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
            command
                .args(["--home"])
                .arg(home_path)
                .args(["gateway", "up"]);
            match rust_log {
                Some(value) => command.env("RUST_LOG", value),
                None => command.env_remove("RUST_LOG"),
            };
            command.output().unwrap()
        }),
    )
    .await
    .expect("gateway up timeout")
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    gateway_pid(home).unwrap()
}

fn spawn_foreground(home: &Path) -> std::process::Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    command
        .args(["--home"])
        .arg(home)
        .args(["gateway", "up", "--foreground"])
        .env_remove("RUST_LOG")
        .process_group(0);
    command.spawn().unwrap()
}

struct PairHandover {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    stderr: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStderr>>,
    pid: u32,
    control: String,
}

async fn spawn_pair_waiting(
    home: &Path,
    extra_args: &[&str],
    rust_log: Option<&str>,
) -> (
    tokio::process::Child,
    tokio::process::ChildStdin,
    tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStderr>>,
    String,
) {
    let mut command = AsyncCommand::new(env!("CARGO_BIN_EXE_a2amx"));
    command
        .args(["--home"])
        .arg(home)
        .args(["gateway", "up", "--pair"])
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match rust_log {
        Some(value) => command.env("RUST_LOG", value),
        None => command.env_remove("RUST_LOG"),
    };
    command.as_std_mut().process_group(0);
    let mut child = command.spawn().unwrap();
    let stdin = child.stdin.take().unwrap();
    let mut stderr = tokio::io::BufReader::new(child.stderr.take().unwrap()).lines();
    let code = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let line = stderr
                .next_line()
                .await
                .unwrap()
                .expect("pairing child exited before code");
            if let Some(code) = line.strip_prefix("post this code in the control channel: ") {
                break code.to_owned();
            }
        }
    })
    .await
    .expect("pairing code timeout");
    (child, stdin, stderr, code)
}

async fn start_pair_handover(
    home: &Path,
    discord: &common::fake_discord::FakeDiscord,
    extra_args: &[&str],
    rust_log: Option<&str>,
) -> PairHandover {
    let (child, stdin, stderr, code) = spawn_pair_waiting(home, extra_args, rust_log).await;
    let control = common::eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, name, _)| *kind == 0 && name == "control")
            .map(|(id, _, _, _)| id)
    })
    .await;
    discord.push_message(&control, "789", &code).await.unwrap();
    let pid: u32 = common::eventually(|| async { gateway_pid(home) }).await;
    PairHandover {
        child,
        stdin,
        stderr,
        pid,
        control,
    }
}

fn cmdline(pid: u32) -> Vec<String> {
    fs::read(format!("/proc/{pid}/cmdline"))
        .unwrap()
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

fn rust_log_arg(args: &[String]) -> Option<&str> {
    args.windows(3)
        .find(|window| window[0] == "--setenv" && window[1] == "RUST_LOG")
        .map(|window| window[2].as_str())
}

#[tokio::test]
async fn pair_handover_runs_background_gateway_after_confirmation() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let mut handover = start_pair_handover(home.path(), &discord, &[], None).await;
    let waiting_status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(waiting_status.status.success());
    assert!(
        String::from_utf8_lossy(&waiting_status.stdout)
            .contains(&format!("running (pid {})", handover.pid))
    );
    handover.stdin.write_all(b"y\n").await.unwrap();
    let output = finish(handover.child, "gateway up timeout").await;
    let foreground_stderr = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        stderr_to_end(&mut handover.stderr),
    )
    .await
    .expect("pairing stderr drain timeout");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}\nforeground stderr: {foreground_stderr}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("gateway running in the background"));
    assert!(!foreground_stderr.contains("gateway ready"));
    let background_pid: u32 = common::eventually(|| async { gateway_pid(home.path()) }).await;
    assert_eq!(session_id(background_pid), background_pid as i32);
    assert_ne!(session_id(background_pid), std::process::id() as i32);
    discord
        .push_message(&handover.control, "789", "handover connection check")
        .await
        .unwrap();
    assert!(
        discord
            .channels()
            .iter()
            .any(|(id, kind, name, _)| id == &handover.control && *kind == 0 && name == "control")
    );
    let pairing = fs::read_to_string(home.path().join("state/gateway/pairing.json")).unwrap();
    assert!(pairing.contains("\"user_id\":\"789\""));
    let log = fs::read_to_string(home.path().join("log/gateway.log")).unwrap();
    assert!(log.lines().any(|line| line == "gateway ready"));
    assert!(!log.contains("post this code"));
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(status.status.success());
    let stop = gateway_command(home.path(), &["gateway", "stop"]).await;
    assert!(stop.status.success());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pair_handover_decline_releases_lock_without_starting_gateway() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let mut handover = start_pair_handover(home.path(), &discord, &[], None).await;
    handover.stdin.write_all(b"n\n").await.unwrap();
    let stderr_text = stderr_to_end(&mut handover.stderr).await;
    let output = finish(handover.child, "gateway up timeout").await;
    assert!(!output.status.success());
    assert!(stderr_text.contains("pairing did not complete"));
    assert!(!stderr_text.contains("the pairing is saved"));
    assert!(!home.path().join("state/gateway/pairing.json").exists());
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert_eq!(status.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&status.stdout).contains("not running"));
    assert!(gateway_proc::acquire(home.path()).is_ok());
    let mut retry = start_pair_handover(home.path(), &discord, &[], None).await;
    retry.stdin.write_all(b"y\n").await.unwrap();
    let retry_ready = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while let Some(line) = retry.stderr.next_line().await.unwrap() {
            if line.contains("starting the gateway in the background") {
                return true;
            }
        }
        false
    })
    .await
    .expect("retry stderr drain timeout");
    assert!(retry_ready);
    let retry_status = tokio::time::timeout(std::time::Duration::from_secs(20), retry.child.wait())
        .await
        .expect("retry gateway up timeout")
        .unwrap();
    assert!(retry_status.success());
    assert!(
        fs::read_to_string(home.path().join("state/gateway/pairing.json"))
            .unwrap()
            .contains("\"user_id\":\"789\"")
    );
    let retry_gateway_status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(retry_gateway_status.status.success());
    let retry_stop = gateway_command(home.path(), &["gateway", "stop"]).await;
    assert!(retry_stop.status.success());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pair_step_can_be_stopped_and_refuses_second_pair_launch() {
    let Some((home, daemon, _discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let (child, _stdin, _stderr, _code) = spawn_pair_waiting(home.path(), &[], None).await;
    let pid: u32 = common::eventually(|| async { gateway_pid(home.path()) }).await;
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains(&format!("running (pid {pid})")));
    let duplicate = gateway_command(home.path(), &["gateway", "up", "--pair"]).await;
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already running"));
    let stop = gateway_command(home.path(), &["gateway", "stop"]).await;
    assert!(stop.status.success());
    let output = finish(child, "stopped pair launcher timeout").await;
    assert!(!output.status.success());
    assert!(!home.path().join("state/gateway/pairing.json").exists());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pair_foreground_stays_running_until_stopped() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let mut handover = start_pair_handover(home.path(), &discord, &["--foreground"], None).await;
    let pair_fg_args = cmdline(handover.pid);
    assert_bwrap_flags(&pair_fg_args, None, true);
    assert!(pair_fg_args.iter().any(|arg| arg == "--pair"));
    assert!(!pair_fg_args.iter().any(|arg| arg == "--pair-only"));
    handover.stdin.write_all(b"y\n").await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(status.status.success());
    let stop = gateway_command(home.path(), &["gateway", "stop"]).await;
    assert!(stop.status.success());
    let _output = finish(handover.child, "foreground pair stop timeout").await;
    daemon.shutdown().await.unwrap();
}

fn pair_only_pids(home: &Path) -> Vec<u32> {
    let needle = home.to_string_lossy();
    fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| {
            let Ok(cmdline) = fs::read(format!("/proc/{pid}/cmdline")) else {
                return false;
            };
            cmdline
                .windows(needle.len())
                .any(|window| window == needle.as_bytes())
                && cmdline
                    .windows("--pair-only".len())
                    .any(|window| window == b"--pair-only")
        })
        .collect()
}

#[tokio::test]
async fn killing_pair_launcher_does_not_leave_pair_step_running() {
    let Some((home, daemon, _discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let (mut child, _stdin, _stderr, _code) = spawn_pair_waiting(home.path(), &[], None).await;
    child.kill().await.unwrap();
    child.wait().await.unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let survivors = loop {
        let pids = pair_only_pids(home.path());
        if pids.is_empty() || tokio::time::Instant::now() >= deadline {
            break pids;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    };
    for pid in &survivors {
        let _ = rustix::process::kill_process(
            Pid::from_raw(*pid as i32).unwrap(),
            rustix::process::Signal::KILL,
        );
    }
    assert!(
        survivors.is_empty(),
        "pair-only processes survived: {survivors:?}"
    );
    daemon.shutdown().await.unwrap();
}

fn session_id(pid: u32) -> i32 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let (_, fields) = stat.split_once(") ").unwrap();
    fields.split_whitespace().nth(3).unwrap().parse().unwrap()
}

#[tokio::test]
async fn background_gateway_outlives_its_launcher_and_refuses_a_second_up() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        gateway_command(home.path(), &["gateway", "up"]),
    )
    .await
    .expect("gateway up timeout");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("gateway running in the background"));
    let pid = gateway_pid(home.path()).unwrap();
    let test_pid = std::process::id() as i32;
    assert_eq!(session_id(pid), pid as i32);
    assert_ne!(session_id(pid), test_pid);
    let control = common::eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, name, _)| *kind == 0 && name == "control")
            .map(|(id, _, _, _)| id)
    })
    .await;
    assert!(!control.is_empty());
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains(&format!("running (pid {pid})")));
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let status_after_launcher = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(status_after_launcher.status.success());
    let duplicate = gateway_command(home.path(), &["gateway", "up"]).await;
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already running"));
    let pair = gateway_command(home.path(), &["gateway", "up", "--pair"]).await;
    assert!(!pair.status.success());
    assert!(String::from_utf8_lossy(&pair.stderr).contains("already running"));
    stop_gateway(home.path()).await;
    let _ = daemon.shutdown().await;
}

#[tokio::test]
async fn background_gateway_stop_removes_process_and_pid_file_and_allows_restart() {
    let Some((home, daemon, _discord)) = rig().await else {
        return;
    };
    let pid = up_background(home.path(), None).await;
    let stop = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        gateway_command(home.path(), &["gateway", "stop"]),
    )
    .await
    .expect("gateway stop timeout");
    assert!(
        stop.status.success(),
        "{}",
        String::from_utf8_lossy(&stop.stderr)
    );
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert_eq!(status.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&status.stdout).contains("not running"));
    for _ in 0..3000 {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
    assert!(!home.path().join("run/gateway.pid").exists());
    assert_eq!(
        fs::metadata(home.path().join("log/gateway.log"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let _ = up_background(home.path(), None).await;
    stop_gateway(home.path()).await;
    let _ = daemon.shutdown().await;
}

#[tokio::test]
async fn background_gateway_failed_start_is_bounded_and_releases_lock() {
    let Some(_bwrap) = bwrap_for_test() else {
        return;
    };
    let (home, daemon) = common::start_daemon().await;
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    write_file(&layout.discord_token(), "fake-token\n");
    write_file(&layout.gateway_config(), DEAD_ENDPOINT_CONFIG);
    write_file(&layout.pairing(), r#"{"guild_id":"123","user_id":"456"}"#);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        gateway_command(home.path(), &["gateway", "up"]),
    )
    .await
    .expect("failed gateway up timeout");
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("exited during startup") || error.contains("did not become ready"));
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(String::from_utf8_lossy(&status.stdout).contains("not running"));
    let _ = daemon.shutdown().await;
}

#[tokio::test]
async fn foreground_gateway_is_stoppable() {
    let Some((home, daemon, _discord)) = rig().await else {
        return;
    };
    let mut child = spawn_foreground(home.path());
    let fg_args = common::eventually(|| async {
        let pid = gateway_pid(home.path())?;
        let args = cmdline(pid);
        args.iter()
            .any(|arg| arg == "--unshare-user")
            .then_some(args)
    })
    .await;
    assert_bwrap_flags(&fg_args, None, true);
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert!(String::from_utf8_lossy(&status.stdout).contains("running"));
    let stop = gateway_command(home.path(), &["gateway", "stop"]).await;
    assert!(
        stop.status.success(),
        "{}",
        String::from_utf8_lossy(&stop.stderr)
    );
    let _ = tokio::task::spawn_blocking(move || child.wait()).await;
    let _ = daemon.shutdown().await;
}

fn assert_bwrap_flags(args: &[String], rust_log: Option<&str>, die_with_parent: bool) {
    assert_eq!(rust_log_arg(args), rust_log);
    assert_eq!(
        args.iter().any(|arg| arg == "--die-with-parent"),
        die_with_parent
    );
}

async fn stop_gateway(home: &Path) {
    let stop = gateway_command(home, &["gateway", "stop"]).await;
    assert!(
        stop.status.success(),
        "gateway stop failed: stdout={} stderr={}",
        String::from_utf8_lossy(&stop.stdout),
        String::from_utf8_lossy(&stop.stderr)
    );
}

#[tokio::test]
async fn gateway_up_background_bwrap_carries_rust_log_warn_or_the_launchers_and_no_die_with_parent()
{
    let Some((home, daemon, _discord)) = rig().await else {
        return;
    };

    // (a) background: RUST_LOG=warn, no --die-with-parent.
    let pid = up_background(home.path(), None).await;
    assert_bwrap_flags(&cmdline(pid), Some("warn"), false);
    stop_gateway(home.path()).await;

    // (d) RUST_LOG=debug in launcher propagates to background bwrap.
    let pid = up_background(home.path(), Some("debug")).await;
    assert_bwrap_flags(&cmdline(pid), Some("debug"), false);
    stop_gateway(home.path()).await;

    let _ = daemon.shutdown().await;
}

#[tokio::test]
async fn pair_step_bwrap_is_pair_only_and_its_background_successor_is_not() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    unpair(home.path());

    let mut pair_step = start_pair_handover(home.path(), &discord, &[], None).await;
    let pair_args = cmdline(pair_step.pid);
    assert_bwrap_flags(&pair_args, None, true);
    assert!(pair_args.iter().any(|arg| arg == "--pair-only"));
    pair_step.stdin.write_all(b"y\n").await.unwrap();
    let output = finish(pair_step.child, "pair handover timeout").await;
    assert!(output.status.success());
    let bg_after_pid = gateway_pid(home.path()).unwrap();
    assert_bwrap_flags(&cmdline(bg_after_pid), Some("warn"), false);
    stop_gateway(home.path()).await;
    let _ = daemon.shutdown().await;
}

#[tokio::test]
async fn pair_handover_background_failure_preserves_pairing_and_explains_retry() {
    let Some((home, daemon, discord)) = rig().await else {
        return;
    };
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    fs::remove_file(layout.pairing()).unwrap();

    let mut handover = start_pair_handover(home.path(), &discord, &[], None).await;
    write_file(&layout.gateway_config(), DEAD_ENDPOINT_CONFIG);
    handover.stdin.write_all(b"y\n").await.unwrap();
    let stderr_text = stderr_to_end(&mut handover.stderr).await;
    let output = finish(handover.child, "pair handover failure timeout").await;
    assert!(!output.status.success());
    assert!(
        stderr_text.trim_end().ends_with(
            "; the pairing is saved; run a2amx gateway up (without --pair) to start the gateway"
        ),
        "unexpected stderr: {stderr_text}"
    );
    assert!(layout.pairing().is_file());
    let status = gateway_command(home.path(), &["gateway", "status"]).await;
    assert_eq!(status.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&status.stdout).contains("not running"));
    let _ = daemon.shutdown().await;
}
