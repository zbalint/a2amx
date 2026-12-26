use super::*;

fn write_binary_gateway(home: &std::path::Path, discord: &FakeDiscord) {
    valid_gateway(home);
    a2amx::relay_files::write_token(
        home,
        a2amx::config::Provider::Discord,
        a2amx::relay_files::TokenKind::Bot,
        "fake-token",
    )
    .unwrap();
    write_file(
        &home.join("config/gateway.toml"),
        &format!(
            "guild_id = \"123\"\napi_base = \"{}\"\ngateway_url = \"{}\"\n",
            discord.api_base, discord.gateway_url
        ),
        0o600,
    );
}

async fn spawn_pair_child(
    home: &std::path::Path,
    stdout: Stdio,
) -> (std::process::Child, Arc<std::sync::Mutex<String>>) {
    let home_path = home.to_owned();
    let mut child = tokio::task::spawn_blocking(move || {
        ProcessCommand::new(env!("CARGO_BIN_EXE_a2amx"))
            .arg("--home")
            .arg(home_path)
            .args(["gateway", "run", "--pair"])
            .stdin(Stdio::piped())
            .stdout(stdout)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    })
    .await
    .unwrap();
    let stderr_text = capture_stderr(child.stderr.take().unwrap());
    (child, stderr_text)
}

async fn announced_code(stderr_text: &Arc<std::sync::Mutex<String>>) -> String {
    eventually(|| async {
        let text = stderr_text.lock().unwrap().clone();
        let line = text
            .lines()
            .find(|line| line.contains("post this code in the control channel:"))?;
        line.rsplit_once(' ').map(|(_, code)| code.to_owned())
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gateway_run_pair_binary_prompts_and_writes_record() {
    // Binary seam with piped input: the announcement lands on standard error, any
    // author may post the code into the control channel, only a terminal-style
    // confirm writes the pairing record, and the run later stops on a signal.
    let (home, _daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    write_binary_gateway(home.path(), &discord);
    let (mut child, stderr_text) = spawn_pair_child(home.path(), Stdio::piped()).await;
    let control = channel_named(&discord, "control").await;
    let code = announced_code(&stderr_text).await;
    assert_eq!(code.len(), 12);
    assert!(
        code.as_bytes()
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte)),
    );
    // Wrong and cross-channel texts are ignored; the matched code confirms from any author.
    discord
        .push_message(&control, "999", "not the code")
        .await
        .unwrap();
    discord.push_message(&control, "999", &code).await.unwrap();
    eventually(|| async {
        let text = stderr_text.lock().unwrap().clone();
        text.contains("bind Discord account 999? [y/N]")
            .then_some(())
    })
    .await;
    child.stdin.as_mut().unwrap().write_all(b"y\n").unwrap();
    eventually(|| async {
        let record = fs::read_to_string(home.path().join("state/gateway/pairing.json")).ok()?;
        serde_json::from_str::<a2amx::relay_files::Pairing>(&record)
            .ok()
            .filter(|pairing| pairing.workspace_id == "123" && pairing.user_id == "999")
            .map(|_| ())
    })
    .await;
    eventually(|| async {
        stderr_text
            .lock()
            .unwrap()
            .contains("paired with Discord account 999; starting the gateway (Ctrl-C stops it)")
            .then_some(())
    })
    .await;
    assert_eq!(
        fs::metadata(home.path().join("state/gateway/pairing.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let _ = kill_and_wait(child).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gateway_run_pair_binary_declined_replacement_keeps_the_record() {
    let (home, _daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    write_binary_gateway(home.path(), &discord);
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"999"}"#,
        0o600,
    );
    let before = fs::read(home.path().join("state/gateway/pairing.json")).unwrap();
    let (mut child, stderr_text) = spawn_pair_child(home.path(), Stdio::null()).await;
    let control = channel_named(&discord, "control").await;
    let code = announced_code(&stderr_text).await;
    discord.push_message(&control, "999", &code).await.unwrap();
    eventually(|| async {
        let text = stderr_text.lock().unwrap().clone();
        (text.contains(
            "warning: this gateway is already paired with Discord account 999 in server 123; confirming a new pairing replaces it, and the old account can no longer message your agents",
        ) && text.contains("replace Discord account 999 with 999? [y/N]"))
            .then_some(())
    })
    .await;
    child.stdin.as_mut().unwrap().write_all(b"n\n").unwrap();
    let status = tokio::task::spawn_blocking(move || child.wait().unwrap())
        .await
        .unwrap();
    assert!(!status.success());
    assert!(
        stderr_text
            .lock()
            .unwrap()
            .contains("pairing not confirmed")
    );
    assert_eq!(
        fs::read(home.path().join("state/gateway/pairing.json")).unwrap(),
        before
    );
}
