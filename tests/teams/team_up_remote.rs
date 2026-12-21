use super::*;

fn team_file(workspace: &Path) -> std::path::PathBuf {
    std::fs::create_dir_all(workspace.join("config")).unwrap();
    workspace.join("config/team.toml")
}
fn team_up_pty_args(home: &Path, team_file: &Path, detach: bool) -> Vec<String> {
    let mut args = vec![
        "--home".to_owned(),
        home.to_string_lossy().into_owned(),
        "team".to_owned(),
        "up".to_owned(),
    ];
    if detach {
        args.push("--detach".to_owned());
    }
    args.extend([
        "--file".to_owned(),
        team_file.to_string_lossy().into_owned(),
    ]);
    args
}

fn team_up_pty(dirs: &Dirs, team_file: &Path, detach: bool) -> anyhow::Result<PtyHarness> {
    PtyHarness::spawn_with_env_in(
        &team_up_pty_args(dirs.state.path(), team_file, detach),
        dirs.user_home.path(),
        dirs.project.path(),
        &[
            (
                "HOME",
                dirs.user_home
                    .path()
                    .to_str()
                    .expect("home path is valid UTF-8"),
            ),
            (
                "XDG_RUNTIME_DIR",
                dirs.runtime
                    .path()
                    .to_str()
                    .expect("runtime path is valid UTF-8"),
            ),
        ],
    )
}

async fn assert_waiting_before_enter(pty: &mut PtyHarness, settle: Duration) -> anyhow::Result<()> {
    let deadline = Instant::now() + settle;
    while Instant::now() < deadline {
        pty.expect_screen_lacks("SESSION-MARK-9f3a")?;
        assert!(
            pty.wait_exit(Duration::from_millis(1)).is_err(),
            "team up exited before Enter"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}

async fn gateway(dir: &Path, address: std::net::SocketAddr) -> Client {
    let token = std::fs::read_to_string(dir.join("run/gateway.token")).expect("gateway token");
    Client::connect_addr(address, token.trim())
        .await
        .expect("gateway connection")
}

async fn human_inbound(gateway: &mut Client, to: &str) -> Response {
    gateway
        .request(Request::HumanInbound {
            to: to.into(),
            body: "message".into(),
        })
        .await
        .unwrap()
}

fn team_up_output(dirs: &Dirs, team_toml: &str, flag: &str) -> (std::process::ExitStatus, String) {
    std::fs::write(team_file(dirs.project.path()), team_toml).unwrap();
    let result = dirs.run(&["team", "up", flag, "--file", "config/team.toml"]);
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    (result.status, output)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_refuses_remote_sessions_without_confinement_before_starting_any() {
    let (dir, daemon) = common::start_daemon().await;
    let dirs = Dirs::with_state(dir);
    std::fs::write(
        team_file(dirs.project.path()),
        r#"
        [[session]]
        name = "plain"
        command = ["sleep", "30"]
        [[session]]
        name = "remote"
        command = ["sleep", "30"]
        remote = "both"
        "#,
    )
    .unwrap();
    let refused = dirs.run(&["team", "up", "--detach", "--file", "config/team.toml"]);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("remote messaging needs a confined session")
    );
    let mut admin = Client::connect(dirs.state.path()).await.unwrap();
    let Response::Sessions { sessions } = admin.request(Request::List).await.unwrap() else {
        panic!("expected session listing");
    };
    assert!(
        sessions.is_empty(),
        "team up started sessions before validation"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_prints_a_lease_code_that_enables_remote_messages_for_confined_sessions() {
    let Some((state2, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let dirs = Dirs::with_state(state2);
    std::fs::write(
        team_file(dirs.project.path()),
        r#"
        team = "team-a"
        [[session]]
        name = "architect"
        command = ["sleep", "30"]
        cwd = "."
        remote = "both"
        [session.confine]
        enabled = true
        [[session]]
        name = "developer"
        command = ["sleep", "30"]
        cwd = "."
        remote = "send"
        [session.confine]
        enabled = true
        "#,
    )
    .unwrap();
    let started = dirs.run(&["team", "up", "--detach", "--file", "config/team.toml"]);
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let stdout = String::from_utf8_lossy(&started.stdout);
    assert!(
        stdout.contains("remote messaging for: team-a-architect (both), team-a-developer (send)")
    );
    let code = stdout
        .lines()
        .find_map(|line| line.strip_prefix("post this code in the control channel within "))
        .and_then(|line| line.rsplit_once(": "))
        .map(|(_, code)| code.to_owned())
        .expect("team up prints lease code");
    let mut gateway = gateway(dirs.state.path(), daemon.addrs()[0]).await;
    assert!(matches!(
        gateway
            .request(Request::RedeemLeaseCode { code })
            .await
            .unwrap(),
        Response::Ok
    ));
    assert!(matches!(
        human_inbound(&mut gateway, "team-a-architect@host-a").await,
        Response::Accepted { .. }
    ));
    assert!(matches!(
        human_inbound(&mut gateway, "team-a-developer@host-a").await,
        Response::Failed { message, .. }
            if message == "remote messages to this session are not enabled"
    ));
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_without_remote_sessions_prints_no_remote_notice() {
    let (dir, daemon) = common::start_daemon().await;
    let dirs = Dirs::with_state(dir);
    let (status, plain_output) = team_up_output(
        &dirs,
        r#"
        team = "quiet"
        [[session]]
        name = "plain"
        command = ["sleep", "30"]
        "#,
        "--detach",
    );
    assert!(status.success());
    assert!(!plain_output.contains("remote messaging"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_dry_run_prints_no_lease_code() {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let dirs = Dirs::with_state(dir);
    let (status, dry_output) = team_up_output(
        &dirs,
        r#"
        team = "dry-run"
        [[session]]
        name = "remote"
        command = ["sleep", "30"]
        remote = "both"
        [session.confine]
        enabled = true
        "#,
        "--dry-run",
    );
    assert!(status.success());
    assert!(!dry_output.contains("post this code in the control channel"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_remote_session_with_a_derived_team_prints_one_twelve_digit_lease_code() {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let dirs = Dirs::with_state(dir);
    let (_, unscoped_output) = team_up_output(
        &dirs,
        r#"
        [[session]]
        name = "unscoped-remote"
        command = ["sleep", "30"]
        remote = "both"
        [session.confine]
        enabled = true
        "#,
        "--detach",
    );
    let prefix = "post this code in the control channel within 10m: ";
    let lease_lines: Vec<_> = unscoped_output
        .lines()
        .filter(|line| line.starts_with(prefix))
        .collect();
    assert_eq!(lease_lines.len(), 1, "{unscoped_output}");
    let code = &lease_lines[0][prefix.len()..];
    assert_eq!(code.len(), 12, "{unscoped_output}");
    assert!(
        code.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{unscoped_output}"
    );
    daemon.shutdown().await.unwrap();
}

async fn assert_remote_team_up_waits_for_enter_before_attaching(
    team_line: &str,
) -> anyhow::Result<()> {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return Ok(());
    };
    let dirs = Dirs::with_state(dir);
    let team_file = team_file(dirs.project.path());
    std::fs::write(
        &team_file,
        format!(
            r#"
{team_line}
[[session]]
name = "remote"
command = ["sh", "-c", "printf SESSION-MARK-9f3a; sleep 30"]
attach = true
remote = "send"
[session.confine]
enabled = true
"#
        ),
    )?;

    let mut pty = team_up_pty(&dirs, &team_file, false)?;
    let wait = Duration::from_secs(10);
    pty.wait_for_text("press Enter to attach to the session", wait)?;
    assert!(
        pty.screen_text()
            .contains("post this code in the control channel within")
    );
    assert_waiting_before_enter(&mut pty, Duration::from_millis(1500)).await?;
    pty.send(b"\r")?;
    pty.wait_for_text("SESSION-MARK-9f3a", wait)?;
    pty.send(&[2, b'd'])?;
    pty.wait_for_text("[detached from", wait)?;
    assert_eq!(pty.wait_exit(wait)?, 0);
    daemon.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_remote_waits_before_attaching() -> anyhow::Result<()> {
    assert_remote_team_up_waits_for_enter_before_attaching("team = \"team-a\"").await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_remote_without_team_name_still_waits_before_attaching() -> anyhow::Result<()> {
    assert_remote_team_up_waits_for_enter_before_attaching("").await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_remote_detach_does_not_wait_for_enter() -> anyhow::Result<()> {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return Ok(());
    };
    let dirs = Dirs::with_state(dir);
    let team_file = team_file(dirs.project.path());
    std::fs::write(
        &team_file,
        r#"
team = "team-a"
[[session]]
name = "remote"
command = ["sh", "-c", "printf SESSION-MARK-9f3a; sleep 30"]
attach = true
remote = "send"
[session.confine]
enabled = true
"#,
    )?;

    let mut pty = team_up_pty(&dirs, &team_file, true)?;
    let wait = Duration::from_secs(10);
    assert_eq!(pty.wait_exit(wait)?, 0);
    let screen = pty.screen_text();
    assert!(screen.contains("post this code in the control channel within"));
    assert!(!screen.contains("press Enter to attach to the session"));
    daemon.shutdown().await?;
    Ok(())
}
