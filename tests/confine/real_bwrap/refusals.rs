use super::*;

async fn refused_message(
    workspace: &Workspace,
    bwrap_dir: &Path,
    env_path: Option<PathBuf>,
) -> anyhow::Result<String> {
    let daemon = start_confine_daemon_with_env(&workspace.state, bwrap_dir, env_path).await?;
    let mut client = Client::connect(&workspace.state).await?;
    let response = client
        .request(confined_shell_request(
            &workspace.cwd,
            "printf ran > marker",
            vec![],
            ConfineRequest::default(),
        ))
        .await?;
    let Response::Error { message } = response else {
        panic!("expected a refusal, got {response:?}");
    };
    assert!(!workspace.cwd.join("marker").exists());
    daemon.shutdown().await?;
    Ok(message)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn confined_request_without_cwd_is_refused() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let bwrap_dir = bwrap_path_dir(Path::new("/usr/bin/bwrap"));
    let daemon = match start_confine_daemon(&workspace.state, bwrap_dir.path()).await {
        Ok(daemon) => daemon,
        Err(_error) if !require_bwrap() => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut client = Client::connect(&workspace.state)
        .await
        .context("connect client")?;
    let request = Request::Confine {
        confine: ConfineRequest::default(),
        request: Box::new(Request::NewSession(NewSession {
            argv: vec!["true".into()],
            cols: 80,
            rows: 24,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            activity: None,
            heartbeat: None,
            name: None,
            harness: Harness::Generic,
            deliver: None,
            team: None,
            role: None,
            remote: None,
        })),
    };
    let response = client.request(request).await?;
    assert!(matches!(
        response,
        Response::Error { message } if message.contains("explicit cwd")
    ));
    daemon.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_bwrap_probe_refuses_confined_session() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let stub_dir = stub_path_dir(42);
    let message = refused_message(&workspace, stub_dir.path(), None).await?;
    assert!(message.contains("bubblewrap") || message.contains("exit"));
    Ok(())
}

const PROBE_FAIL_STUB_SCRIPT: &str =
    "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then exit 0; fi\nexit 42\n";
const BWRAP_PROBE_FAIL_STUB_SCRIPT: &str =
    "#!/bin/sh\ncase \"$1\" in\n--version|--ignore-signal*) exit 0 ;;\n*) exit 42 ;;\nesac\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bwrap_probe_that_fails_after_version_refuses_confined_session() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let stub_dir = bwrap_stub_dir(PROBE_FAIL_STUB_SCRIPT);
    let _message = refused_message(&workspace, stub_dir.path(), None).await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_bwrap_path_refuses_confined_session() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let empty_dir = tempfile::tempdir()?;
    let _message = refused_message(&workspace, empty_dir.path(), None).await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn confined_generic_session_is_refused_when_env_lacks_the_signal_flags() -> anyhow::Result<()>
{
    let workspace = Workspace::new()?;
    let bwrap_dir = bwrap_stub_dir(BWRAP_PROBE_FAIL_STUB_SCRIPT);
    let env_dir = stub_path_dir(42);
    let message = refused_message(
        &workspace,
        bwrap_dir.path(),
        Some(env_dir.path().join("bwrap")),
    )
    .await?;
    assert!(message.contains("--ignore-signal"));
    assert!(message.contains("--default-signal"));
    Ok(())
}
