use super::*;

fn assert_lifted_writable(plan: &confine::Plan, path: &Path) {
    assert!(
        plan.writable.iter().any(|entry| entry.as_path() == path),
        "not writable: {path:?}"
    );
    assert!(
        !plan.readonly.iter().any(|entry| entry.as_path() == path),
        "still readonly: {path:?}"
    );
    assert!(
        !plan.protected.iter().any(|entry| entry.as_path() == path),
        "still protected: {path:?}"
    );
}

fn gh_config_dir(fixture: &Fixture) -> PathBuf {
    let gh = fixture.home.join(".config/gh");
    std::fs::create_dir_all(&gh).expect("gh directory");
    std::fs::write(gh.join("hosts.yml"), "github.com:\n").expect("gh hosts");
    std::fs::canonicalize(gh).expect("gh canonical")
}

#[test]
fn credential_grants_lift_named_paths_writable() {
    let fixture = Fixture::new();
    let gh = gh_config_dir(&fixture);

    let restricted = plan_ok(&fixture, ConfineRequest::default(), "restricted plan");
    assert!(restricted.hidden_paths().contains(&gh));

    let granted = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["gh".into()],
            ..ConfineRequest::default()
        },
        "gh plan",
    );
    assert_lifted_writable(&granted, &gh);
    assert!(!granted.hidden_paths().contains(&gh));
    let gh_string = gh.to_string_lossy().into_owned();
    let wrapped = granted
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("gh wrapper");
    assert!(argv_has(
        &wrapped,
        &["--bind", gh_string.as_str(), gh_string.as_str()]
    ));
    assert!(!argv_has(
        &wrapped,
        &["--ro-bind", gh_string.as_str(), gh_string.as_str()]
    ));
    assert!(!argv_has(&wrapped, &["--tmpfs", gh_string.as_str()]));
}

#[test]
fn credential_grant_stays_writable_inside_writable_parent() {
    let fixture = Fixture::new();
    let gh = gh_config_dir(&fixture);
    let config = std::fs::canonicalize(fixture.home.join(".config")).expect("config canonical");

    let granted = plan_ok(
        &fixture,
        ConfineRequest {
            write: vec!["~/.config".into()],
            grants: vec!["gh".into()],
            ..ConfineRequest::default()
        },
        "gh writable-parent plan",
    );
    assert!(granted.writable.contains(&config));
    assert_lifted_writable(&granted, &gh);
    let config_string = config.to_string_lossy().into_owned();
    let gh_string = gh.to_string_lossy().into_owned();
    let wrapped = granted
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("gh writable-parent wrapper");
    assert!(argv_has(
        &wrapped,
        &["--bind", config_string.as_str(), config_string.as_str()]
    ));
    assert!(argv_has(
        &wrapped,
        &["--bind", gh_string.as_str(), gh_string.as_str()]
    ));
    assert!(!argv_has(
        &wrapped,
        &["--ro-bind", gh_string.as_str(), gh_string.as_str()]
    ));
}

#[test]
fn exact_write_lifts_a_granted_credential_path() {
    let fixture = Fixture::new();
    let gh = gh_config_dir(&fixture);
    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            write: vec!["~/.config/gh".into()],
            grants: vec!["gh".into()],
            ..ConfineRequest::default()
        },
        "exact-write plan",
    );
    assert!(plan.writable.contains(&gh));
    assert!(!plan.readonly.contains(&gh));
}

#[test]
fn gh_grant_opens_only_its_paths_and_conflicts_with_exact_hides() {
    let fixture = Fixture::new();
    let gh = gh_config_dir(&fixture);
    let config = fixture.home.join(".config");
    std::fs::write(
        fixture.home.join(".git-credentials"),
        "https://user:pass@example\n",
    )
    .expect("git credentials");
    let git_config = config.join("git");
    std::fs::create_dir_all(&git_config).expect("git config directory");
    std::fs::write(
        git_config.join("credentials"),
        "https://user:pass@example\n",
    )
    .expect("git config credentials");
    let config = std::fs::canonicalize(config).expect("config canonical");
    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["gh".into()],
            ..ConfineRequest::default()
        },
        "gh-only plan",
    );
    assert!(!plan.hidden_paths().contains(&gh));
    assert!(plan.hidden_paths().contains(&fixture.home.join(".ssh")));
    assert!(!plan.writable.contains(&config));
    assert!(!plan.readonly.contains(&config));
    assert!(
        plan.hidden_paths()
            .contains(&fixture.home.join(".git-credentials"))
    );
    assert!(
        plan.hidden_paths()
            .iter()
            .any(|path| path.ends_with(".config/git/credentials"))
    );

    for request in [
        ConfineRequest {
            grants: vec!["gh".into()],
            hide: vec!["~/.config/gh".into()],
            ..ConfineRequest::default()
        },
        ConfineRequest {
            grants: vec!["gh".into()],
            hide: vec!["~/.config/gh".into()],
            write: vec!["~/.config/gh".into()],
            ..ConfineRequest::default()
        },
    ] {
        let error = plan_error(&fixture, request, "exact hide must conflict with gh grant");
        assert!(
            error
                .to_string()
                .contains("confinement grant \"gh\" conflicts with the hide of"),
            "unexpected conflict: {error}"
        );
    }
}

#[test]
fn git_credentials_grant_lifts_both_files_only() {
    let fixture = Fixture::new();
    let gh = gh_config_dir(&fixture);
    std::fs::write(
        fixture.home.join(".git-credentials"),
        "https://user:pass@example\n",
    )
    .expect("git credentials");
    let git_config = fixture.home.join(".config/git");
    std::fs::create_dir_all(&git_config).expect("git config directory");
    std::fs::write(
        git_config.join("credentials"),
        "https://user:pass@example\n",
    )
    .expect("git config credentials");
    let git_credentials = std::fs::canonicalize(fixture.home.join(".git-credentials"))
        .expect("git credentials canonical");
    let git_config_credentials =
        std::fs::canonicalize(git_config.join("credentials")).expect("git config credentials");
    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["git-credentials".into()],
            ..ConfineRequest::default()
        },
        "git credentials plan",
    );
    for path in [&git_credentials, &git_config_credentials] {
        assert_lifted_writable(&plan, path);
    }
    assert!(!plan.hidden_paths().contains(&git_credentials));
    assert!(!plan.hidden_paths().contains(&git_config_credentials));
    assert!(plan.hidden_paths().contains(&gh));
    let wrapped = plan
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("git credentials wrapper");
    for path in [&git_credentials, &git_config_credentials] {
        let path = path.to_string_lossy();
        let path = path.as_ref();
        assert!(argv_has(&wrapped, &["--bind", path, path]));
        assert!(!argv_has(&wrapped, &["--ro-bind", path, path]));
    }
}

#[test]
fn granted_paths_may_be_missing_without_becoming_unresolved() {
    let fixture = Fixture::new();
    let missing = fixture.home.join(".config/gh");
    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["gh".into()],
            ..ConfineRequest::default()
        },
        "missing credential path plan",
    );
    assert!(plan.unresolved.is_empty());
    assert!(plan.skipped_paths().contains(&missing));
}
