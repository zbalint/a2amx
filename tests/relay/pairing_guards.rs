use a2amx::discord::Discord;

use super::*;

async fn start_pairing_for_code(
    home: &std::path::Path,
    discord: &FakeDiscord,
) -> (
    tokio::task::JoinHandle<anyhow::Result<()>>,
    String,
    String,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    valid_gateway(home);
    let loaded = relay_files::load(home).unwrap();
    let (code_tx, code_rx) = tokio::sync::oneshot::channel();
    let code_tx = std::sync::Mutex::new(Some(code_tx));
    let confirm_called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let confirm_called_for_io = std::sync::Arc::clone(&confirm_called);
    let task = tokio::spawn(pair_only(
        loaded,
        Discord::new(discord.discord_config()),
        a2amx::relay::PairIo {
            announce: Box::new(move |line| {
                if let Some(code) = line.strip_prefix("post this code in the control channel: ")
                    && let Some(tx) = code_tx.lock().unwrap().take()
                {
                    let _ = tx.send(code.to_owned());
                }
            }),
            confirm: Box::new(move |_| {
                confirm_called_for_io.store(true, std::sync::atomic::Ordering::SeqCst);
                true
            }),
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
    (task, code, control, confirm_called)
}

#[tokio::test]
async fn pairing_rejects_the_code_from_another_channel() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control, _) = start_pairing_for_code(home.path(), &discord).await;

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
    let (task, code, control, _) = start_pairing_for_code(home.path(), &discord).await;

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

#[tokio::test]
async fn pairing_rejects_a_21_digit_author_before_confirmation_or_write() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control, confirm_called) = start_pairing_for_code(home.path(), &discord).await;

    let author = "1".repeat(21);
    discord
        .push_message(&control, &author, &code)
        .await
        .unwrap();
    let error = settled(task).await.unwrap_err().to_string();
    assert_eq!(
        error,
        "pairing refused: the message author is not a Discord user ID"
    );
    assert!(!confirm_called.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!home.path().join("state/gateway/pairing.json").exists());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pairing_accepts_a_20_digit_author() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control, confirm_called) = start_pairing_for_code(home.path(), &discord).await;

    let author = "1".repeat(20);
    discord
        .push_message(&control, &author, &code)
        .await
        .unwrap();
    assert!(settled(task).await.is_ok());
    assert!(confirm_called.load(std::sync::atomic::Ordering::SeqCst));

    let record = fs::read_to_string(home.path().join("state/gateway/pairing.json")).unwrap();
    let pairing: a2amx::relay_files::Pairing = serde_json::from_str(&record).unwrap();
    assert_eq!(pairing.user_id, author);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn pairing_rejects_an_empty_author_before_confirmation_or_write() {
    let (home, daemon) = start_daemon().await;
    let discord = FakeDiscord::new("123", 2).await;
    let (task, code, control, confirm_called) = start_pairing_for_code(home.path(), &discord).await;

    discord.push_message(&control, "", &code).await.unwrap();
    let error = settled(task).await.unwrap_err().to_string();
    assert_eq!(
        error,
        "pairing refused: the message author is not a Discord user ID"
    );
    assert!(!confirm_called.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!home.path().join("state/gateway/pairing.json").exists());
    daemon.shutdown().await.unwrap();
}
