use super::*;

struct HiddenGitCwd {
    aws: PathBuf,
    sub_cwd: PathBuf,
    hidden_git: PathBuf,
    ssh: PathBuf,
}

fn hidden_git_cwd(fixture: &Fixture) -> HiddenGitCwd {
    let aws = std::fs::canonicalize(fixture.home.join(".aws")).expect("aws");
    let sub_cwd = aws.join("repo");
    std::fs::create_dir_all(&sub_cwd).expect("sub_cwd");
    let hidden_git = fixture.home.join(".ssh/git-common");
    std::fs::create_dir_all(hidden_git.join("objects")).expect("objects");
    std::fs::write(hidden_git.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
    std::fs::write(
        sub_cwd.join(".git"),
        format!("gitdir: {}\n", hidden_git.display()),
    )
    .expect("gitfile");
    let ssh = std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh");
    HiddenGitCwd {
        aws,
        sub_cwd,
        hidden_git,
        ssh,
    }
}

#[test]
fn hidden_working_directory_and_git_directory_errors_name_both_and_explicit_writes_suppress_them() {
    let fixture = Fixture::new();
    let hidden = hidden_git_cwd(&fixture);
    let err = match confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &hidden.sub_cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("hidden cwd and git dir must fail"),
        Err(e) => e.to_string(),
    };
    let sub_cwd_canon = std::fs::canonicalize(&hidden.sub_cwd).expect("sub_cwd canon");
    let hidden_git_canon = std::fs::canonicalize(&hidden.hidden_git).expect("hidden_git canon");
    assert_eq!(
        err,
        format!(
            "working directory {0} resolves to the hidden path {1}; open it with write = [\"{0}\"] if that is intended; git directory {2} resolves to the hidden path {3}; open it with write = [\"{2}\"] if that is intended",
            sub_cwd_canon.display(),
            hidden.aws.display(),
            hidden_git_canon.display(),
            hidden.ssh.display()
        )
    );

    let suppressed = confine::plan(
        &ConfineRequest {
            write: vec![
                sub_cwd_canon.to_string_lossy().into_owned(),
                hidden_git_canon.to_string_lossy().into_owned(),
            ],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &hidden.sub_cwd,
        &fixture.host(),
    )
    .expect("explicit writes suppress implicit-write-hidden error");
    assert!(suppressed.writable.contains(&sub_cwd_canon));
}

#[test]
fn harness_config_conflicts_are_reported_before_hidden_implicit_writes() {
    let fixture = Fixture::new();
    let hidden = hidden_git_cwd(&fixture);
    let claude_root = fixture.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let claude_canon = std::fs::canonicalize(&claude_root).expect("claude canon");

    let err_hc_hide = match confine::plan(
        &ConfineRequest {
            grants: vec!["harness-config".into(), "aws".into()],
            hide: vec!["~/.claude".into(), "~/.aws".into()],
            ..ConfineRequest::default()
        },
        Harness::Claude,
        &hidden.sub_cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("must fail"),
        Err(e) => e.to_string(),
    };
    assert_eq!(
        err_hc_hide,
        format!(
            "confinement grant \"harness-config\" conflicts with the hide of {}",
            claude_canon.display()
        )
    );

    let err_hc_unhide = match confine::plan(
        &ConfineRequest {
            grants: vec!["harness-config".into(), "aws".into()],
            hide: vec!["~/.aws".into()],
            unhide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
        Harness::Claude,
        &hidden.sub_cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("must fail"),
        Err(e) => e.to_string(),
    };
    assert_eq!(
        err_hc_unhide,
        format!(
            "confinement grant \"harness-config\" conflicts with the unhide of {}",
            claude_canon.display()
        )
    );
}

#[test]
fn grant_hide_conflict_is_reported_before_hidden_implicit_writes() {
    let fixture = Fixture::new();
    let hidden = hidden_git_cwd(&fixture);

    let err_grant_unhide = match confine::plan(
        &ConfineRequest {
            grants: vec!["aws".into()],
            hide: vec!["~/.aws".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &hidden.sub_cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("must fail"),
        Err(e) => e.to_string(),
    };
    assert_eq!(
        err_grant_unhide,
        format!(
            "confinement grant \"aws\" conflicts with the hide of {}",
            hidden.aws.display()
        )
    );
}

#[test]
fn plan_outputs_are_sorted_and_effective_grants_have_no_duplicates() {
    let fixture = Fixture::new();
    let claude_root = fixture.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");

    let plan = confine::plan(
        &ConfineRequest {
            grants: vec!["ssh".into(), "cache".into()],
            write: vec![
                fixture.cwd.join("z-missing").to_string_lossy().into_owned(),
                fixture.cwd.join("a-missing").to_string_lossy().into_owned(),
            ],
            hide: vec![fixture.cwd.join("m-missing").to_string_lossy().into_owned()],
            keep_env: vec!["NPM_TOKEN".into(), "GH_TOKEN".into()],
            ..ConfineRequest::default()
        },
        Harness::Claude,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("sorted plan");
    assert_eq!(plan.grants, vec!["cache", "ssh"]);
    assert_eq!(
        plan.effective_grants,
        vec!["cache", "harness-config", "ssh"]
    );
    assert_eq!(plan.keep_env, vec!["GH_TOKEN", "NPM_TOKEN"]);
    let assert_sorted = |list: &[PathBuf], name: &str| {
        let mut sorted = list.to_vec();
        sorted.sort();
        assert_eq!(list, sorted.as_slice(), "{name} not sorted");
    };
    assert_sorted(&plan.readonly, "readonly");
    assert_sorted(&plan.writable, "writable");
    assert_sorted(&plan.hidden, "hidden");
    assert_sorted(&plan.mandatory_hidden, "mandatory_hidden");
    assert_sorted(&plan.default_hidden, "default_hidden");
    assert_sorted(&plan.container_hidden, "container_hidden");
    assert_sorted(&plan.skipped, "skipped");
    let unresolved_keys: Vec<_> = plan
        .unresolved
        .iter()
        .map(|u| (u.option, u.path.clone()))
        .collect();
    let mut sorted_unresolved = unresolved_keys.clone();
    sorted_unresolved.sort();
    assert_eq!(unresolved_keys, sorted_unresolved);
}

#[test]
fn readonly_retain_precedes_grant_conflict_check() {
    let fixture = Fixture::new();
    let claude_root = fixture.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let claude_canon = std::fs::canonicalize(&claude_root).expect("claude canon");
    let plan = confine::plan(
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            write: vec!["~/.claude".into()],
            unhide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
        Harness::Claude,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("explicit write removes harness-config root from readonly before conflict check");
    assert!(plan.writable.contains(&claude_canon));
    assert!(!plan.readonly.contains(&claude_canon));
    assert!(plan.unresolved.is_empty());
}

#[test]
fn readonly_sort_orders_multiple_entries_and_absent_team_file_leaves_skipped_empty() {
    let fixture = Fixture::new();
    let plan = confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.ssh/config".into(), "~/.aws".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan with multiple readonly entries");
    assert!(
        plan.readonly.len() >= 2,
        "readonly must have at least two entries: {:?}",
        plan.readonly
    );
    let mut sorted_readonly = plan.readonly.clone();
    sorted_readonly.sort();
    assert_eq!(plan.readonly, sorted_readonly, "readonly must be sorted");

    let no_team_file = confine::plan(
        &ConfineRequest {
            no_default_hides: true,
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan without team_file");
    let mut expected_skipped: Vec<PathBuf> = [
        "/mnt/wslg",
        "/run/WSL",
        "/run/buildkit/buildkitd.sock",
        "/run/crio/crio.sock",
        "/run/k3s/containerd/containerd.sock",
        "/run/libvirt/libvirt-sock",
        "/run/podman/podman.sock",
        "/var/lib/incus/unix.socket",
        "/var/lib/lxd/unix.socket",
        "/var/snap/lxd/common/lxd/unix.socket",
    ]
    .into_iter()
    .map(PathBuf::from)
    .chain([
        fixture.home.join(".docker/desktop/docker.sock"),
        fixture.home.join(".docker/run/docker.sock"),
    ])
    .filter(|path| !path.exists())
    .collect();
    expected_skipped.sort();
    assert_eq!(no_team_file.skipped, expected_skipped);
}

#[test]
fn implicit_write_inside_container_socket_names_both_default_and_container_hide() {
    let fixture = Fixture::new();
    let docker_dir = fixture.home.join(".docker");
    let socket_dir = docker_dir.join("run/docker.sock");
    let sub_cwd = socket_dir.join("repo");
    std::fs::create_dir_all(&sub_cwd).expect("sub_cwd inside docker socket dir");
    let docker_canon = std::fs::canonicalize(&docker_dir).expect("docker canon");
    let socket_canon = std::fs::canonicalize(&socket_dir).expect("socket canon");
    let sub_cwd_canon = std::fs::canonicalize(&sub_cwd).expect("sub_cwd canon");

    let err = match confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &sub_cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("cwd inside docker socket dir must fail"),
        Err(e) => e.to_string(),
    };
    assert_eq!(
        err,
        format!(
            "working directory {0} resolves to the hidden path {1}; open it with write = [\"{0}\"] if that is intended; working directory {0} resolves to the hidden path {2}; open it with write = [\"{0}\"] if that is intended",
            sub_cwd_canon.display(),
            docker_canon.display(),
            socket_canon.display(),
        )
    );
}
