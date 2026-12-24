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

#[test]
fn state_omp_cannot_be_operator_unhidden() {
    let fixture = Fixture::new();
    let omp_state = fixture.host().layout.omp_dir();
    std::fs::create_dir_all(&omp_state).expect("omp state");
    for harness in [Harness::Generic, Harness::Claude] {
        let result = confine::plan(
            &ConfineRequest {
                unhide: vec![omp_state.to_string_lossy().into_owned()],
                ..ConfineRequest::default()
            },
            harness,
            &fixture.cwd,
            &fixture.host(),
        );
        assert!(result.is_err(), "{harness:?} must not unhide state/omp");
    }
    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Omp,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("omp plan");
    let wrapped = plan
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("wrapped omp plan");
    let state = std::fs::canonicalize(omp_state).expect("omp state canonical");
    assert!(wrapped.windows(3).any(|window| {
        window
            == [
                "--ro-bind",
                state.to_string_lossy().as_ref(),
                state.to_string_lossy().as_ref(),
            ]
    }));
}
