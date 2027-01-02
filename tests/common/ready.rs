use std::path::Path;

use a2amx::client::Client;
use a2amx::wire::{Request, Response};

/// Wait until the daemon reports the session ready for input.
pub async fn wait_until_session_ready(home: &Path, target: &str) {
    super::eventually(|| async {
        let mut controller = Client::connect(home).await.ok()?;
        let response = controller
            .request(Request::Explain {
                session: target.to_owned(),
            })
            .await
            .ok()?;
        let Response::Explain { info } = response else {
            return None;
        };
        (info.ready == Some(true)).then_some(())
    })
    .await;
}
