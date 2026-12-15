use super::*;

const CREDENTIAL_ENV: [&str; 42] = [
    "DBUS_SESSION_BUS_ADDRESS",
    "SSH_AUTH_SOCK",
    "GPG_AGENT_INFO",
    "WSL_INTEROP",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "CONTAINER_HOST",
    "CONTAINER_CONNECTION",
    "CONTAINERD_ADDRESS",
    "BUILDKIT_HOST",
    "LIBVIRT_DEFAULT_URI",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITLAB_TOKEN",
    "GITLAB_PRIVATE_TOKEN",
    "CI_JOB_TOKEN",
    "BITBUCKET_TOKEN",
    "NPM_TOKEN",
    "NODE_AUTH_TOKEN",
    "PYPI_TOKEN",
    "TWINE_PASSWORD",
    "CARGO_REGISTRY_TOKEN",
    "CARGO_REGISTRIES_CRATES_IO_TOKEN",
    "AZURE_CLIENT_SECRET",
    "ARM_CLIENT_SECRET",
    "VAULT_TOKEN",
    "HF_TOKEN",
    "HUGGING_FACE_HUB_TOKEN",
    "SONAR_TOKEN",
    "SENTRY_AUTH_TOKEN",
    "DIGITALOCEAN_ACCESS_TOKEN",
    "HCLOUD_TOKEN",
    "CLOUDFLARE_API_TOKEN",
    "NETLIFY_AUTH_TOKEN",
    "VERCEL_TOKEN",
    "FLY_API_TOKEN",
    "HEROKU_API_KEY",
    "PGPASSWORD",
    "MYSQL_PWD",
];

fn assert_launch_argv_matches_plan_wrap(harness: Harness, program: &str) {
    let fixture = Fixture::new();
    let plan = plan_for(&fixture, harness, ConfineRequest::default())
        .expect("harness plan")
        .with_bwrap(PathBuf::from("bwrap"));
    let argv = confine::launch_argv(
        &plan,
        "confinement notice",
        vec![program.into(), "--remote".into()],
        harness,
    )
    .expect("harness launch argv");
    let expected = plan
        .wrap(vec![program.into(), "--remote".into()])
        .expect("expected wrapped argv");
    assert_eq!(argv, expected);
}

#[test]
fn codex_launch_argv_matches_plan_wrap() {
    assert_launch_argv_matches_plan_wrap(Harness::Codex, "codex");
}

#[test]
fn agy_launch_argv_matches_plan_wrap() {
    assert_launch_argv_matches_plan_wrap(Harness::Agy, "agy");
}

#[test]
fn codex_wrap_without_a_socket_dir_emits_the_exact_argv() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".codex")).expect("Codex home");
    let without_codex_dir = plan_for(
        &fixture,
        Harness::Codex,
        ConfineRequest {
            write: vec!["/tmp".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Codex plan without socket dir")
    .with_bwrap(PathBuf::from("bwrap"));
    let legacy_wrapped = without_codex_dir
        .wrap(vec!["codex".into()])
        .expect("legacy TUI argv");
    let root = text(fixture.host().layout.root());
    let state = text(&fixture.host().layout.state_dir());
    let runtime = text(&fixture.runtime);
    let run = text(&fixture.host().layout.run_dir());
    let secrets = text(&fixture.host().layout.secrets_dir());
    let home = text(&fixture.home);
    let cwd = text(&fixture.cwd);
    let empty = text(&fixture.host().layout.confine_empty());
    let mut expected = vec![
        "bwrap".into(),
        "--die-with-parent".into(),
        "--unshare-user".into(),
        "--unshare-ipc".into(),
        "--unshare-pid".into(),
        "--ro-bind".into(),
        "/".into(),
        "/".into(),
        "--dev".into(),
        "/dev".into(),
        "--proc".into(),
        "/proc".into(),
        "--size".into(),
        "1073741824".into(),
        "--tmpfs".into(),
        "/tmp".into(),
    ];
    for name in CREDENTIAL_ENV {
        expected.extend(["--unsetenv".into(), name.into()]);
    }
    expected.extend(["--bind".into(), "/tmp".into(), "/tmp".into()]);
    // These hides exist only on hosts that have the path (WSL, a desktop bus), like the plan.
    let host_paths: Vec<String> = ["/mnt/wslg", "/run/WSL", "/run/dbus"]
        .into_iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .map(|path| text(&path))
        .collect();
    for path in &host_paths {
        expected.extend(["--tmpfs".into(), path.clone()]);
    }
    expected.extend([
        "--ro-bind".into(),
        empty.clone(),
        "/run/docker.sock".into(),
        "--ro-bind".into(),
        empty.clone(),
        "/run/snapd-snap.socket".into(),
        "--ro-bind".into(),
        empty.clone(),
        "/run/snapd.socket".into(),
        "--ro-bind".into(),
        empty.clone(),
        "/run/containerd/containerd.sock".into(),
        "--ro-bind".into(),
        empty,
        "/run/containerd/containerd.sock.ttrpc".into(),
        "--tmpfs".into(),
        runtime.clone(),
        "--ro-bind".into(),
        root.clone(),
        root,
        "--bind".into(),
        cwd.clone(),
        cwd.clone(),
        "--tmpfs".into(),
        format!("{home}/.aws"),
        "--tmpfs".into(),
        format!("{home}/.ssh"),
        "--tmpfs".into(),
        run.clone(),
        "--tmpfs".into(),
        state.clone(),
        "--bind".into(),
        format!("{home}/.codex"),
        format!("{home}/.codex"),
        "--tmpfs".into(),
        secrets.clone(),
    ]);
    for path in &host_paths {
        expected.extend(["--remount-ro".into(), path.clone()]);
    }
    expected.extend([
        "--remount-ro".into(),
        runtime,
        "--remount-ro".into(),
        format!("{home}/.aws"),
        "--remount-ro".into(),
        format!("{home}/.ssh"),
        "--remount-ro".into(),
        run,
        "--remount-ro".into(),
        state,
        "--remount-ro".into(),
        secrets,
        "--chdir".into(),
        cwd,
        "--".into(),
        "codex".into(),
    ]);
    assert_eq!(legacy_wrapped, expected);
}

#[test]
fn codex_wrap_binds_the_socket_dir_read_only_for_the_tui_and_read_write_for_the_app_server() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".codex")).expect("Codex home");
    let plan = plan_for(
        &fixture,
        Harness::Codex,
        ConfineRequest {
            write: vec!["/tmp".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Codex plan")
    .with_bwrap(PathBuf::from("bwrap"))
    .with_codex_dir(fixture.host().layout.codex_session_dir("s1"));
    let wrapped = plan.wrap(vec!["codex".into()]).expect("TUI argv");
    let server = plan
        .wrap_app_server(vec!["codex".into()])
        .expect("app-server argv");
    let socket = text(&fixture.host().layout.codex_session_dir("s1").join("sock"));
    let target = format!("/tmp/codex-daemon-{}", rustix::process::geteuid().as_raw());
    let tui = ["--ro-bind", socket.as_str(), target.as_str()];
    let rw = ["--bind", socket.as_str(), target.as_str()];
    assert!(wrapped.windows(3).any(|window| window == tui));
    assert!(server.windows(3).any(|window| window == rw));
    let chdir = wrapped
        .iter()
        .position(|value| value == "--chdir")
        .expect("--chdir");
    assert_eq!(&wrapped[chdir - 3..chdir], tui);
    let server_chdir = server
        .iter()
        .position(|value| value == "--chdir")
        .expect("server --chdir");
    assert_eq!(&server[server_chdir - 3..server_chdir], rw);
}

#[test]
fn only_the_app_server_binds_the_session_identity_after_the_codex_home_and_before_the_remounts() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".codex")).expect("Codex home");
    let plan = plan_for(
        &fixture,
        Harness::Codex,
        ConfineRequest {
            write: vec!["/tmp".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Codex plan")
    .with_bwrap(PathBuf::from("bwrap"))
    .with_codex_dir(fixture.host().layout.codex_session_dir("s1"));
    let wrapped = plan.wrap(vec!["codex".into()]).expect("TUI argv");
    let server = plan
        .wrap_app_server(vec!["codex".into()])
        .expect("app-server argv");
    let session = text(&fixture.host().layout.codex_session_dir("s1"));
    let identity = ["--ro-bind", session.as_str(), session.as_str()];
    let identity_start = server
        .windows(3)
        .position(|window| window == identity)
        .expect("server identity bind");
    assert!(!wrapped.windows(3).any(|window| window == identity));
    let first_remount = server
        .iter()
        .position(|value| value == "--remount-ro")
        .expect("first remount");
    assert!(identity_start < first_remount);
    let codex_home_path = text(&fixture.home.join(".codex"));
    let home_bind = server
        .windows(3)
        .position(|window| {
            window[0] == "--bind" && window[1] == codex_home_path && window[2] == codex_home_path
        })
        .expect("Codex home bind");
    assert!(identity_start > home_bind);
}
