use super::*;

async fn seed_control_and_fail_new_channels(
    home: &std::path::Path,
    admin: &mut a2amx::client::Client,
    daemon: &a2amx::daemon::Daemon,
    discord: &FakeDiscord,
) -> (String, a2amx::client::Client) {
    let (stop1_tx, task1) = spawn_relay(home, discord);
    let control = eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, name, _)| *kind == 0 && name == "control")
            .map(|(id, _, _, _)| id)
    })
    .await;
    let _ = stop1_tx.send(());
    assert!(settled(task1).await.is_ok());

    discord.set_fail_channel_creates(true).await;
    let fixture = tempdir().unwrap();
    let (_session, _token) = common::create_confined_with_token(
        admin,
        fixture.path(),
        common::ConfinedAgent {
            remote: Some(RemoteMode::Both),
            team: Some(common::team_scope("init-fail-team")),
            ..common::ConfinedAgent::named("init-fail-agent")
        },
    )
    .await;
    let mut gateway = common::gateway(home, daemon.addrs()[0]).await;
    common::issue_and_redeem(admin, &mut gateway, "init-fail-team").await;
    (control, gateway)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_initial_sync_leaves_the_relay_running_and_unreachable() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("config/gateway.toml"),
        "guild_id = \"123\"\nsync = \"60s\"\nidle = \"60s\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
        0o600,
    );
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let (control, gateway) =
        seed_control_and_fail_new_channels(home.path(), &mut admin, &daemon, &discord).await;

    let (stop2_tx, task2) = spawn_relay(home.path(), &discord);
    eventually(|| async {
        discord
            .push_message(&control, "456", "is anyone there?")
            .await
            .ok()
    })
    .await;
    eventually(|| async {
        discord
            .posts(&control)
            .iter()
            .any(|post| post["content"] == a2amx::gateway::UNREACHABLE_LINE)
            .then_some(())
    })
    .await;

    let _ = stop2_tx.send(());
    assert!(settled(task2).await.is_ok());
    drop(gateway);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_fatal_discord_close_ends_the_run() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let ws = fatal_close_ws().await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let mut config = discord.discord_config();
    config.gateway_url = ws.url.clone();
    let loaded = relay_files::load(home.path()).unwrap();
    let rx = spawn_relay_on_thread(loaded, config, Box::pin(std::future::pending()));
    let error = settled_rx(rx).await.unwrap_err().to_string();
    assert!(
        error.contains("Discord gateway stopped:"),
        "unexpected error: {error}"
    );
    daemon.shutdown().await.unwrap();
}

async fn create_team_agent(
    home: &std::path::Path,
    daemon: &a2amx::daemon::Daemon,
    name: &str,
    team: &str,
) -> (
    a2amx::client::Client,
    a2amx::client::Client,
    tempfile::TempDir,
) {
    let mut admin = a2amx::client::Client::connect(home).await.unwrap();
    let fixture = tempdir().unwrap();
    let (_session, token) = common::create_confined_with_token(
        &mut admin,
        fixture.path(),
        common::ConfinedAgent {
            remote: Some(RemoteMode::Both),
            team: Some(common::team_scope(team)),
            ..common::ConfinedAgent::named(name)
        },
    )
    .await;
    let mut gateway = common::gateway(home, daemon.addrs()[0]).await;
    common::issue_and_redeem(&mut admin, &mut gateway, team).await;
    drop(gateway);
    let agent = a2amx::client::Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap();
    (admin, agent, fixture)
}

async fn wait_for_channel(discord: &FakeDiscord, name: &str) -> String {
    eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, channel, _)| *kind == 0 && channel == name)
            .map(|(id, _, _, _)| id)
    })
    .await
}

async fn verify_control_ready(discord: &FakeDiscord, control: &str) {
    discord
        .push_message(control, "456", "00000000aaaa")
        .await
        .unwrap();
    eventually(|| async { (!discord.posts(control).is_empty()).then_some(()) }).await;
    assert_eq!(
        discord.posts(control)[0]["content"],
        "that code is not valid"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_sync_tick_marks_relay_broken_and_reconnects() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("config/gateway.toml"),
        "guild_id = \"123\"\nsync = \"10ms\"\nidle = \"60s\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
        0o600,
    );
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let (_admin, mut pre_agent, _pre_fix) =
        create_team_agent(home.path(), &daemon, "pre-sync", "pre-sync-team").await;
    // Queue the outbound message before starting the relay so idle_tick's first t=0
    // tick is guaranteed to see and pump it rather than firing before SendMessage.
    let outbound_id =
        send_accepted(&mut pre_agent, "human:owner", "Pre", "consume idle tick").await;
    let (stop_tx, task) = spawn_relay(home.path(), &discord);
    let control = wait_for_channel(&discord, "control").await;
    let pre_channel = wait_for_channel(&discord, "pre-sync").await;
    verify_control_ready(&discord, &control).await;
    eventually(|| async { (!discord.posts(&pre_channel).is_empty()).then_some(()) }).await;
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if matches!(
                pre_agent
                    .request(Request::MessageStatus {
                        id: outbound_id.clone(),
                    })
                    .await
                    .unwrap(),
                Response::Status { message } if message.state == "submitted"
            ) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    daemon.shutdown().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    let restarted = common::start_daemon_in(home.path(), Some("host-a"), Default::default()).await;
    let (_admin2, _post_agent, _post_fix) =
        create_team_agent(home.path(), &restarted, "post-sync", "post-sync-team").await;
    let _post_channel = wait_for_channel(&discord, "post-sync").await;

    let _ = stop_tx.send(());
    assert!(settled(task).await.is_ok());
    restarted.shutdown().await.unwrap();
}

// The sync interval's immediate first tick can mark the relay broken after the outage and
// mask a missing `mark_broken` here (docs/verification-debt.md, spec 3iu M16): the pin
// proves the idle tick resumes pumping after a daemon restart, not the mark by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_idle_tick_marks_relay_broken_and_reconnects() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("config/gateway.toml"),
        "guild_id = \"123\"\nsync = \"60s\"\nidle = \"10ms\"\nmember_check = \"50ms\"\nreconnect = \"50ms\"\n",
        0o600,
    );
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let (stop_tx, task) = spawn_relay(home.path(), &discord);
    let control = wait_for_channel(&discord, "control").await;
    verify_control_ready(&discord, &control).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    daemon.shutdown().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    let restarted = common::start_daemon_in(home.path(), Some("host-a"), Default::default()).await;
    let (_admin, mut post_agent, _post_fix) =
        create_team_agent(home.path(), &restarted, "post-idle", "post-idle-team").await;
    post_agent
        .request(Request::SendMessage {
            to: "human:owner".into(),
            subject: "Post".into(),
            message: "reconnected idle pump".into(),
        })
        .await
        .unwrap();
    let post_channel = wait_for_channel(&discord, "post-idle").await;
    eventually(|| async { (!discord.posts(&post_channel).is_empty()).then_some(()) }).await;

    let _ = stop_tx.send(());
    assert!(settled(task).await.is_ok());
    restarted.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_initial_sync_failure_is_logged_before_the_ready_line() {
    let Some((home, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let discord = FakeDiscord::new("123", 2).await;
    valid_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    a2amx::relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Discord,
        a2amx::relay_files::TokenKind::Bot,
        "fake-token",
    )
    .unwrap();
    write_file(
        &home.path().join("config/gateway.toml"),
        &format!(
            "guild_id = \"123\"\napi_base = \"{}\"\ngateway_url = \"{}\"\n",
            discord.api_base, discord.gateway_url
        ),
        0o600,
    );
    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let (_control, gateway) =
        seed_control_and_fail_new_channels(home.path(), &mut admin, &daemon, &discord).await;

    let home_path = home.path().to_owned();
    let mut child = tokio::task::spawn_blocking(move || {
        ProcessCommand::new(env!("CARGO_BIN_EXE_a2amx"))
            .arg("--home")
            .arg(home_path)
            .args(["gateway", "run"])
            .env("RUST_LOG", "warn")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    })
    .await
    .unwrap();
    let stderr_text = capture_stderr(child.stderr.take().unwrap());
    eventually(|| async {
        stderr_text
            .lock()
            .unwrap()
            .contains("gateway ready")
            .then_some(())
    })
    .await;
    let _ = kill_and_wait(child).await;
    let text = stderr_text.lock().unwrap().clone();
    let warn_pos = text.find("initial gateway sync failed");
    let ready_pos = text.find("gateway ready");
    assert!(
        matches!((warn_pos, ready_pos), (Some(w), Some(r)) if w < r),
        "expected initial gateway sync failed before gateway ready in:\n{text}"
    );
    drop(gateway);
    daemon.shutdown().await.unwrap();
}

#[test]
fn load_reports_permission_denied_when_pairing_cannot_be_inspected() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    let gateway_dir = layout.gateway_state_dir();
    let pairing_path = layout.pairing();
    fs::set_permissions(&gateway_dir, fs::Permissions::from_mode(0o400)).unwrap();
    let result = relay_files::load(home.path());
    fs::set_permissions(&gateway_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let error = result.unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("cannot inspect") && message.contains(&pairing_path.display().to_string()),
        "{message}"
    );
    assert_eq!(
        error
            .downcast_ref::<std::io::Error>()
            .map(std::io::Error::kind),
        Some(std::io::ErrorKind::PermissionDenied),
        "{error:?}"
    );
}
