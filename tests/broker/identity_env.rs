use super::sessions_and_naming::created_id;
use super::*;

const PROBE_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"${A2AMX_SESSION-unset}\" \"${A2AMX_ROLE-unset}\" > \"$OUT\"; sleep 30";
const CONFINED_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"${A2AMX_SESSION-unset}\" \"${A2AMX_ROLE-unset}\" > probe.out; sleep 30";

fn env_probe(out_path: &Path) -> NewSession {
    NewSession {
        env: vec![("OUT".into(), out_path.to_string_lossy().into_owned())],
        ..common::new_session(None, &["sh", "-c", PROBE_SCRIPT])
    }
}

async fn probe_output(path: &Path) -> String {
    common::eventually(|| async {
        let content = std::fs::read_to_string(path).ok()?;
        (content.matches('\n').count() >= 2).then_some(content)
    })
    .await
}

async fn probe_identity(admin: &mut Client, session: NewSession, out: &Path) -> (String, String) {
    let response = admin.request(Request::NewSession(session)).await.unwrap();
    let id = created_id(response);
    let text = probe_output(out).await;
    (id, text)
}

#[tokio::test]
async fn session_identity_env_named_with_role() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let (_, text) = probe_identity(
        &mut admin,
        NewSession {
            name: Some("agent-impl".into()),
            role: Some("developer".into()),
            ..env_probe(out.path())
        },
        out.path(),
    )
    .await;
    assert_eq!(text, "agent-impl@host-a\ndeveloper\n");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_unnamed_without_role() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let (id, text) = probe_identity(&mut admin, env_probe(out.path()), out.path()).await;
    assert_eq!(text, format!("{id}@host-a\n\n"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_overrides_request_env() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let mut probe = env_probe(out.path());
    probe.name = Some("real-name".into());
    probe.env.extend([
        ("A2AMX_SESSION".into(), "leak".into()),
        ("A2AMX_ROLE".into(), "leak".into()),
    ]);
    let (_, text) = probe_identity(&mut admin, probe, out.path()).await;
    assert_eq!(text, "real-name@host-a\n\n");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_ignores_daemon_ambient_role() {
    let state = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let runtime = tempfile::tempdir().unwrap();
    let _daemon = common::spawn_daemon_process_with_env(
        state.path(),
        home.path(),
        runtime.path(),
        &[("A2AMX_ROLE", "ambient")],
    );
    let mut admin = Client::connect(state.path()).await.unwrap();
    let out = tempfile::tempdir().unwrap();
    let out_file = out.path().join("probe.out");
    let (_, text) = probe_identity(
        &mut admin,
        NewSession {
            name: Some("unroled".into()),
            ..env_probe(&out_file)
        },
        &out_file,
    )
    .await;
    let role_line = text.split('\n').nth(1).expect("role line");
    assert_eq!(role_line, "");
}

#[tokio::test]
async fn session_identity_env_confined_session() {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let out = work.path().join("probe.out");
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let response = admin
        .request(Request::Confine {
            confine: Default::default(),
            request: Box::new(Request::NewSession(NewSession {
                cwd: Some(work.path().to_string_lossy().into_owned()),
                name: Some("confined-impl".into()),
                role: Some("tester".into()),
                ..common::new_session(None, &["sh", "-c", CONFINED_SCRIPT])
            })),
        })
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let text = probe_output(&out).await;
    assert_eq!(text, "confined-impl@host-a\ntester\n");
    daemon.shutdown().await.unwrap();
}
