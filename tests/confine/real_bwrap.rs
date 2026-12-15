use super::*;

use a2amx::wire::SessionSummary;

mod ctrl_c;
mod grants;
mod refusals;
mod session;

struct Workspace {
    _root: TempDir,
    state: PathBuf,
    cwd: PathBuf,
}

impl Workspace {
    fn new() -> anyhow::Result<Self> {
        Self::from_root(tempfile::tempdir()?)
    }

    fn in_target_tmp() -> anyhow::Result<Self> {
        Self::from_root(tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))?)
    }

    fn from_root(root: TempDir) -> anyhow::Result<Self> {
        let state = root.path().join("state");
        let cwd = root.path().join("workspace");
        std::fs::create_dir_all(&cwd)?;
        Ok(Self {
            _root: root,
            state,
            cwd,
        })
    }
}

struct ConfinedShell {
    daemon: Daemon,
    client: Client,
    session_id: String,
    state: PathBuf,
}

impl ConfinedShell {
    async fn spawn(
        workspace: &Workspace,
        script: &str,
        env: Vec<(String, String)>,
        options: ConfineRequest,
    ) -> anyhow::Result<Option<Self>> {
        let bwrap_dir = bwrap_path_dir(Path::new("/usr/bin/bwrap"));
        let daemon = match start_confine_daemon(&workspace.state, bwrap_dir.path()).await {
            Ok(daemon) => daemon,
            Err(_error) if !require_bwrap() => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut client = Client::connect(&workspace.state)
            .await
            .context("connect client")?;
        let response = client
            .request(confined_shell_request(&workspace.cwd, script, env, options))
            .await
            .context("create confined session")?;
        let session_id = match response {
            Response::Created { session } => session,
            response => {
                daemon.shutdown().await?;
                if !require_bwrap() {
                    return Ok(None);
                }
                anyhow::bail!("confined session creation failed: {response:?}");
            }
        };
        Ok(Some(Self {
            daemon,
            client,
            session_id,
            state: workspace.state.clone(),
        }))
    }

    async fn summary(&mut self) -> anyhow::Result<Option<SessionSummary>> {
        let sessions = match self.client.request(Request::List).await? {
            Response::Sessions { sessions } => sessions,
            response => anyhow::bail!("unexpected list response: {response:?}"),
        };
        Ok(sessions
            .into_iter()
            .find(|session| session.id == self.session_id))
    }

    async fn press_ctrl_c(&self, ready: &Path) -> anyhow::Result<()> {
        common::eventually(|| async { ready.exists().then_some(()) }).await;
        let mut attachment = Client::connect(&self.state)
            .await
            .context("connect attach client")?
            .attach(
                &self.session_id,
                false,
                Size { cols: 80, rows: 24 },
                AttachMode::Plain,
            )
            .await
            .context("attach confined session")?;
        attachment
            .send(ClientFrame::Input(vec![0x03]))
            .await
            .context("send Ctrl-C input")?;
        drop(attachment);
        Ok(())
    }

    async fn wait_for_exit_code(&self, expected: i32) -> SessionSummary {
        common::eventually(|| {
            let state = self.state.clone();
            let session_id = self.session_id.clone();
            async move {
                let mut poll_client = Client::connect(&state).await.ok()?;
                let Response::Sessions { sessions } =
                    poll_client.request(Request::List).await.ok()?
                else {
                    return None;
                };
                sessions
                    .into_iter()
                    .find(|session| session.id == session_id && session.exit_code == Some(expected))
            }
        })
        .await
    }

    async fn shutdown(self) -> anyhow::Result<()> {
        self.daemon.shutdown().await
    }
}
