use std::ops::ControlFlow;
use std::sync::atomic::Ordering;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};

use crate::harness::Harness;

use super::Session;

const GRACEFUL_TIMEOUT: Duration = Duration::from_secs(10);
const EXIT_KEY_GAP: Duration = Duration::from_millis(300);

pub(super) fn signal_group(pid: Pid, signal: Signal) -> rustix::io::Result<()> {
    match kill_process_group(pid, signal) {
        Err(error) if error != rustix::io::Errno::SRCH => Err(error),
        _ => Ok(()),
    }
}

impl Session {
    pub(crate) async fn kill(&self, graceful: bool) -> anyhow::Result<()> {
        self.daemon_ended.store(true, Ordering::Release);
        if self.exit_code().is_some() {
            return Ok(());
        }
        if graceful && self.graceful_exit().await {
            return Ok(());
        }
        signal_group(self.pid, Signal::HUP)?;
        if tokio::time::timeout(Duration::from_secs(3), self.wait_exit())
            .await
            .is_err()
        {
            if !self.child_done.load(Ordering::Acquire) {
                signal_group(self.pid, Signal::KILL)?;
            }
            self.wait_exit().await;
        }
        Ok(())
    }

    /// Log a graceful-exit outcome; `code` and `error` are optional fields.
    fn log_graceful(&self, outcome: &str, code: Option<&str>, error: Option<&anyhow::Error>) {
        tracing::info!(
            session = %self.id.0,
            outcome = outcome,
            code = code,
            error = error.map(tracing::field::display),
            "graceful exit"
        );
    }

    /// Break(true): the session already exited; Break(false): the input queue is closed.
    async fn press_exit_key(&self) -> ControlFlow<bool> {
        match self.enqueue(vec![0x04]).await {
            Ok(true) => ControlFlow::Continue(()),
            Ok(false) => {
                self.log_graceful("exited", None, None);
                ControlFlow::Break(true)
            }
            Err(error) => {
                self.log_graceful("skipped", Some("input_closed"), Some(&error));
                ControlFlow::Break(false)
            }
        }
    }

    async fn graceful_exit(&self) -> bool {
        if self.harness == Harness::Generic {
            return false;
        }
        let _guard = match self.begin_reset() {
            Ok(guard) => guard,
            Err(error) => {
                self.log_graceful("skipped", Some(error.code), None);
                return false;
            }
        };
        // shortcut: a human can start typing between this gate check and the key;
        // re-check inside the input lock if a composer corruption is observed.
        if let Some((code, _)) = self.reset_gate_reason() {
            self.log_graceful("skipped", Some(code), None);
            return false;
        }
        if let ControlFlow::Break(done) = self.press_exit_key().await {
            return done;
        }
        if matches!(self.harness, Harness::Claude | Harness::Agy) {
            // shortcut: fixed 300 ms against Claude and Agy's pending-exit window; use a
            // screen-based wait if either harness release shortens that window.
            tokio::time::sleep(EXIT_KEY_GAP).await;
            if let ControlFlow::Break(done) = self.press_exit_key().await {
                return done;
            }
        }
        let exited = tokio::time::timeout(GRACEFUL_TIMEOUT, self.wait_exit())
            .await
            .is_ok();
        self.log_graceful(if exited { "exited" } else { "timeout" }, None, None);
        exited
    }

    pub(crate) async fn wait_exit(&self) {
        loop {
            let notified = self.notify().notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.exit_code().is_some() {
                return;
            }
            notified.await;
        }
    }
}

#[cfg(test)]
mod tests;
