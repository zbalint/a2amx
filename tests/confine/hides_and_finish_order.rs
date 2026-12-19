use super::*;

const HIDE_NAMES_COMMON: [&str; 28] = [
    "~/.ssh",
    "~/.gnupg",
    "~/.aws",
    "~/.config/gcloud",
    "~/.kube",
    "~/.docker",
    "~/.netrc",
    "~/.local/share/keyrings",
    "~/.config/chromium",
    "~/.config/google-chrome",
    "~/.mozilla/firefox",
    "~/.config/gh",
    "~/.git-credentials",
    "~/.config/git/credentials",
    "~/.npmrc",
    "~/.pypirc",
    "~/.cargo/credentials",
    "~/.cargo/credentials.toml",
    "~/.azure",
    "~/.terraform.d",
    "~/.vault-token",
    "~/.pgpass",
    "~/.password-store",
    "~/.config/op",
    "~/.cache/huggingface/token",
    "~/.config/rclone",
    "~/.s3cfg",
    "~/.claude/ide",
];

#[test]
fn unhide_removes_default_hidden_paths() {
    let fixture = Fixture::new();
    let aws = std::fs::canonicalize(fixture.home.join(".aws")).expect("aws canonical");
    let defaults = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("default hide plan");
    assert!(defaults.hidden_paths().contains(&aws));
    assert!(defaults.default_hidden.contains(&aws));

    let unhidden = confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.aws".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("unhide plan");
    assert!(!unhidden.hidden_paths().contains(&aws));
    assert!(!unhidden.default_hidden.contains(&aws));
}

#[test]
fn other_harness_credentials_are_default_hidden() {
    let fixture = Fixture::new();
    let claude_credentials = fixture.home.join(".claude/.credentials.json");
    let codex_credentials = fixture.home.join(".codex/auth.json");
    std::fs::create_dir_all(claude_credentials.parent().expect("Claude parent"))
        .expect("Claude directory");
    std::fs::create_dir_all(codex_credentials.parent().expect("Codex parent"))
        .expect("Codex directory");
    std::fs::write(&claude_credentials, "fixture").expect("Claude credentials");
    std::fs::write(&codex_credentials, "fixture").expect("Codex credentials");

    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("credential hide plan");
    for path in [claude_credentials, codex_credentials] {
        let path = std::fs::canonicalize(path).expect("credential canonical");
        assert!(plan.hidden_paths().contains(&path));
        assert!(plan.default_hidden.contains(&path));
    }
}

#[test]
fn default_hide_names_are_the_literal_list_for_each_harness() {
    let cases: [(&str, Harness, &[&str], usize); 4] = [
        (
            "generic",
            Harness::Generic,
            &[
                "~/.claude/.credentials.json",
                "~/.codex/auth.json",
                "~/.gemini/antigravity-cli/antigravity-oauth-token",
                "~/.config/antigravity",
                "/run/dbus",
            ],
            33,
        ),
        (
            "claude",
            Harness::Claude,
            &[
                "~/.codex/auth.json",
                "~/.gemini/antigravity-cli/antigravity-oauth-token",
                "~/.config/antigravity",
                "/run/dbus",
            ],
            32,
        ),
        (
            "codex",
            Harness::Codex,
            &[
                "~/.claude/.credentials.json",
                "~/.gemini/antigravity-cli/antigravity-oauth-token",
                "~/.config/antigravity",
                "/run/dbus",
            ],
            32,
        ),
        (
            "agy",
            Harness::Agy,
            &[
                "~/.claude/.credentials.json",
                "~/.codex/auth.json",
                "/run/dbus",
            ],
            31,
        ),
    ];

    for (label, harness, tail, total) in cases {
        let expected = [HIDE_NAMES_COMMON.as_slice(), tail]
            .concat()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), total, "{label} hide list length");
        assert_eq!(
            confine::default_hide_names(harness),
            expected,
            "{label} hide list"
        );
    }
}

#[test]
fn default_hidden_paths_hide_the_other_harnesses_credentials() {
    let fixture = Fixture::new();
    let claude_credentials = fixture.home.join(".claude/.credentials.json");
    let codex_credentials = fixture.home.join(".codex/auth.json");
    let agy_token = fixture
        .home
        .join(".gemini/antigravity-cli/antigravity-oauth-token");
    let agy_scope = fixture.home.join(".config/antigravity");
    std::fs::create_dir_all(claude_credentials.parent().expect("Claude parent"))
        .expect("Claude directory");
    std::fs::create_dir_all(codex_credentials.parent().expect("Codex parent"))
        .expect("Codex directory");
    std::fs::create_dir_all(agy_token.parent().expect("agy token parent")).expect("agy directory");
    std::fs::create_dir_all(&agy_scope).expect("agy scope directory");
    std::fs::write(&claude_credentials, "fixture").expect("Claude credentials");
    std::fs::write(&codex_credentials, "fixture").expect("Codex credentials");
    std::fs::write(&agy_token, "fixture").expect("agy token");

    let dbus = std::fs::canonicalize("/run/dbus").ok();
    for (harness, expected_credentials) in [
        (
            Harness::Claude,
            vec![&codex_credentials, &agy_token, &agy_scope],
        ),
        (
            Harness::Generic,
            vec![
                &claude_credentials,
                &codex_credentials,
                &agy_token,
                &agy_scope,
            ],
        ),
        (
            Harness::Codex,
            vec![&claude_credentials, &agy_token, &agy_scope],
        ),
    ] {
        let plan = confine::plan(
            &ConfineRequest::default(),
            harness,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("default hide plan");
        let mut expected = vec![
            std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh canonical"),
            std::fs::canonicalize(fixture.home.join(".aws")).expect("aws canonical"),
        ];
        expected.extend(
            expected_credentials
                .into_iter()
                .map(|path| std::fs::canonicalize(path).expect("credential canonical")),
        );
        if let Some(dbus) = &dbus {
            expected.push(dbus.clone());
        }
        expected.sort();
        assert_eq!(plan.default_hidden, expected);
    }
}

#[test]
fn git_config_worktree_is_protected_inside_writable_common_dir() {
    let fixture = Fixture::new();
    let repo = fixture.cwd.join("repo");
    let common = repo.join(".git");
    let config_worktree = common.join("config.worktree");
    std::fs::create_dir_all(&common).expect("git directory");
    std::fs::write(&config_worktree, "[core]\n").expect("worktree config");

    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &repo,
        &fixture.host(),
    )
    .expect("config.worktree plan");
    let common = std::fs::canonicalize(common).expect("common canonical");
    let config_worktree =
        std::fs::canonicalize(config_worktree).expect("worktree config canonical");
    assert!(plan.writable.contains(&common));
    assert!(plan.readonly.contains(&config_worktree));
    assert!(plan.protected.contains(&config_worktree));
}

#[test]
fn mandatory_hides_remain_when_default_hides_are_disabled() {
    let fixture = Fixture::new();
    let request = ConfineRequest {
        no_default_hides: true,
        ..ConfineRequest::default()
    };
    let plan =
        confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()).expect("plan");
    assert!(
        plan.hidden_paths()
            .contains(&fixture.host().layout.state_dir())
    );
    assert!(
        plan.hidden_paths()
            .contains(&fixture.host().layout.run_dir())
    );
    assert!(
        plan.hidden_paths()
            .contains(&fixture.host().layout.secrets_dir())
    );
    for mandatory in ["/run/WSL", "/mnt/wslg"] {
        if let Ok(path) = std::fs::canonicalize(mandatory) {
            assert!(
                plan.hidden_paths().contains(&path),
                "missing mandatory hide: {path:?}"
            );
        }
    }
    assert!(
        plan.hidden_paths()
            .iter()
            .all(|path| path != &fixture.home.join(".aws"))
    );
}

#[test]
fn omp_exposes_only_state_omp_on_top_of_mandatory_state_hide() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.host().layout.omp_dir()).expect("omp state");
    let plan = confine::plan(
        &ConfineRequest {
            no_default_hides: true,
            ..ConfineRequest::default()
        },
        Harness::Omp,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    let omp = fixture
        .host()
        .layout
        .omp_dir()
        .to_string_lossy()
        .into_owned();
    let wrapped = plan
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("wrap");

    let state_hide = wrapped.windows(2).position(|window| {
        window
            == [
                "--tmpfs",
                fixture.host().layout.state_dir().to_string_lossy().as_ref(),
            ]
    });
    assert!(
        state_hide.is_some(),
        "state hide must precede the OMP exposure"
    );
    assert!(
        wrapped
            .windows(4)
            .any(|window| { window == ["--ro-bind", omp.as_str(), omp.as_str(), "--chdir"] })
            || wrapped
                .windows(3)
                .any(|window| window == ["--ro-bind", omp.as_str(), omp.as_str()])
    );
}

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
