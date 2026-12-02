use super::*;

async fn start_pairing_for_code(
    home: &std::path::Path,
    discord: &FakeDiscord,
) -> (tokio::task::JoinHandle<anyhow::Result<()>>, String, String) {
    valid_gateway(home);
    let loaded = relay_files::load(home).unwrap();
    let (code_tx, code_rx) = tokio::sync::oneshot::channel();
    let code_tx = std::sync::Mutex::new(Some(code_tx));
    let task = tokio::spawn(pair_only(
        loaded,
        discord.discord_config(),
        a2amx::relay::PairIo {
            announce: Box::new(move |line| {
                if let Some(code) = line.strip_prefix("post this code in the control channel: ")
                    && let Some(tx) = code_tx.lock().unwrap().take()
                {
                    let _ = tx.send(code.to_owned());
                }
            }),
            confirm: Box::new(|_| true),
        },
    ));
    let code = code_rx.await.unwrap();
    let control = eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, name, _)| *kind == 0 && name == "control")
            .map(|(id, _, _, _)| id)
    })
    .await;
    (task, code, control)
}

#[tokio::test]
async fn pairing_rejects_the_code_from_another_channel() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control) = start_pairing_for_code(home.path(), &discord).await;

    discord
        .push_message("other-channel-999", "789", &code)
        .await
        .unwrap();
    discord.push_message(&control, "888", &code).await.unwrap();
    assert!(settled(task).await.is_ok());

    let record = fs::read_to_string(home.path().join("state/gateway/pairing.json")).unwrap();
    let pairing: a2amx::relay_files::Pairing = serde_json::from_str(&record).unwrap();
    assert_eq!(pairing.user_id, "888");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pairing_ignores_chatter_from_another_author_before_the_code() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control) = start_pairing_for_code(home.path(), &discord).await;

    discord
        .push_message(&control, "111", "chatter from another author")
        .await
        .unwrap();
    discord.push_message(&control, "789", &code).await.unwrap();
    assert!(settled(task).await.is_ok());

    let record = fs::read_to_string(home.path().join("state/gateway/pairing.json")).unwrap();
    let pairing: a2amx::relay_files::Pairing = serde_json::from_str(&record).unwrap();
    assert_eq!(pairing.user_id, "789");
    daemon.shutdown().await.unwrap();
}
