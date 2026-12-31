#![allow(clippy::expect_used, clippy::unwrap_used, dead_code, unused_imports)]

mod guild;
mod http;
mod ws;

pub use guild::FakeDiscord;
pub use http::{HttpFake, HttpReply, HttpRequest, discord_for_http, http_fake, read_http_request};
pub use ws::{
    WsFake, discord_for_ws, hello, next_close_code, next_json, next_raw_frame, send_json,
    ws_config, ws_fake,
};

#[cfg(test)]
use std::time::Duration;

#[cfg(test)]
mod tests {
    use super::*;
    use a2amx::discord::Discord;

    #[tokio::test]
    async fn push_message_survives_gateway_reconnect() {
        let fake = FakeDiscord::new("123", 2).await;
        let mut watch = Discord::new(fake.discord_config()).watch();

        let first_id = fake.push_message("100", "456", "first").await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(30), watch.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.message_id, first_id);

        assert!(fake.close_gateway().await);

        let second_id = fake.push_message("100", "456", "second").await.unwrap();
        let second = tokio::time::timeout(Duration::from_secs(30), watch.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second.message_id, second_id);
    }
}
