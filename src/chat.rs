//! Chat-provider seam for the remote messaging gateway relay.

use std::future::Future;

use crate::gateway::Event;

pub trait ChatWatch: Send {
    fn recv(&mut self) -> impl Future<Output = anyhow::Result<Event>> + Send;
}

pub trait ChatProvider: Send + Sync + 'static {
    type Watch: ChatWatch + 'static;
    fn name(&self) -> &'static str;
    fn valid_user_id(&self, id: &str) -> bool;
    fn member_count(&self) -> impl Future<Output = anyhow::Result<u64>> + Send;
    fn ensure_category(&self, name: &str) -> impl Future<Output = anyhow::Result<String>> + Send;
    fn ensure_text_channel(
        &self,
        category: &str,
        name: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;
    fn send(&self, channel: &str, text: &str) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn send_tagged(
        &self,
        channel: &str,
        user_ids: &[String],
        text: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn watch(&self) -> Self::Watch;
}
