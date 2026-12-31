use super::*;

#[test]
fn cargo_grant_keeps_credentials_hidden_and_path_bin_protected() {
    let fixture = Fixture::new();
    let cargo = fixture.home.join(".cargo");
    let credentials = cargo.join("credentials.toml");
    let cargo_bin = cargo.join("bin");
    std::fs::create_dir_all(&cargo_bin).expect("cargo bin");
    std::fs::write(&credentials, "credentials").expect("cargo credentials");
    std::fs::write(cargo_bin.join("cargo-install"), "binary").expect("cargo binary");
    let path_var = OsString::from(format!("{}:/usr/bin", cargo_bin.display()));
    let plan = confine::plan_with_path(
        &ConfineRequest {
            grants: vec!["cargo".into()],
            ..ConfineRequest::default()
        },
        confine::PlanTarget {
            harness: Harness::Generic,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        Some(path_var),
    )
    .expect("cargo grant plan");
    let cargo = std::fs::canonicalize(cargo).expect("cargo canonical");
    let credentials = std::fs::canonicalize(credentials).expect("credentials canonical");
    let cargo_bin = std::fs::canonicalize(cargo_bin).expect("cargo bin canonical");
    assert!(plan.writable.contains(&cargo));
    assert!(plan.hidden_paths().contains(&credentials));
    assert!(plan.protected.contains(&cargo_bin));
    assert!(!plan.writable.contains(&credentials));
}

#[test]
fn cargo_token_grant_lifts_only_its_credential_files() {
    let fixture = Fixture::new();
    let cargo = fixture.home.join(".cargo");
    let credentials = cargo.join("credentials");
    let credentials_toml = cargo.join("credentials.toml");
    std::fs::create_dir_all(&cargo).expect("cargo directory");
    std::fs::write(&credentials, "credentials").expect("cargo credentials");
    std::fs::write(&credentials_toml, "credentials").expect("cargo credentials toml");
    let cargo = std::fs::canonicalize(cargo).expect("cargo canonical");
    let credentials = std::fs::canonicalize(credentials).expect("credentials canonical");
    let credentials_toml =
        std::fs::canonicalize(credentials_toml).expect("credentials toml canonical");

    let cargo_only = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cargo".into()],
            ..ConfineRequest::default()
        },
        "cargo-only grant plan",
    );
    assert!(cargo_only.writable.contains(&cargo));
    assert!(cargo_only.hidden_paths().contains(&credentials));
    assert!(cargo_only.hidden_paths().contains(&credentials_toml));

    let cargo_and_token = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cargo".into(), "cargo-token".into()],
            ..ConfineRequest::default()
        },
        "cargo and token grant plan",
    );
    for path in [&cargo, &credentials, &credentials_toml] {
        assert!(
            cargo_and_token.writable.contains(path),
            "not writable: {path:?}"
        );
        assert!(
            !cargo_and_token.hidden_paths().contains(path),
            "still hidden: {path:?}"
        );
    }

    let token_only = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cargo-token".into()],
            ..ConfineRequest::default()
        },
        "token-only grant plan",
    );
    assert!(!token_only.writable.contains(&cargo));
    assert!(token_only.writable.contains(&credentials));
    assert!(token_only.writable.contains(&credentials_toml));
}
#[test]
fn cache_grant_keeps_the_default_hides() {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    let token = cache.join("huggingface/token");
    std::fs::create_dir_all(token.parent().expect("token parent")).expect("cache directories");
    std::fs::write(&token, "token").expect("huggingface token");
    let cache = std::fs::canonicalize(cache).expect("cache canonical");
    let token = std::fs::canonicalize(token).expect("token canonical");

    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cache".into()],
            ..ConfineRequest::default()
        },
        "cache grant plan",
    );
    assert!(plan.writable.contains(&cache));
    assert!(plan.hidden_paths().contains(&token));
}

#[test]
fn huggingface_token_grant_opens_only_the_token() {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    let token = cache.join("huggingface/token");
    std::fs::create_dir_all(token.parent().expect("token parent")).expect("cache directories");
    std::fs::write(&token, "token").expect("huggingface token");
    let cache = std::fs::canonicalize(cache).expect("cache canonical");
    let token = std::fs::canonicalize(token).expect("token canonical");

    let cache_and_token = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cache".into(), "huggingface-token".into()],
            ..ConfineRequest::default()
        },
        "cache and token grant plan",
    );
    assert!(cache_and_token.writable.contains(&cache));
    assert!(!cache_and_token.hidden_paths().contains(&token));
    let wrapped = cache_and_token
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("cache and token wrapper");
    for name in ["HF_TOKEN", "HUGGING_FACE_HUB_TOKEN"] {
        assert!(
            !argv_has(&wrapped, &["--unsetenv", name]),
            "{name} remains unset"
        );
    }

    let token_only = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["huggingface-token".into()],
            ..ConfineRequest::default()
        },
        "token-only grant plan",
    );
    assert!(!token_only.writable.contains(&cache));
    assert!(token_only.writable.contains(&token));
    assert!(!token_only.hidden_paths().contains(&token));
}

#[test]
fn cache_grant_with_narrower_grants() {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    for path in [
        cache.join("go-build"),
        cache.join("pip"),
        cache.join("uv"),
        cache.join("pypoetry"),
        cache.join("virtualenv"),
        fixture.home.join(".local/share/uv"),
        fixture.home.join(".local/share/pipx"),
    ] {
        std::fs::create_dir_all(path).expect("cache grant directory");
    }
    let cache = std::fs::canonicalize(cache).expect("cache canonical");
    let plan = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["cache".into(), "go".into(), "python".into()],
            ..ConfineRequest::default()
        },
        "overlapping cache grants plan",
    );
    assert!(plan.writable.contains(&cache));
}

#[test]
fn cache_grant_refuses_a_state_directory_under_it() {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    std::fs::create_dir_all(&cache).expect("cache directory");
    let state = cache.join("state");
    let layout = a2amx::layout::Layout::new(state);
    layout.ensure().unwrap();
    let _empty = confine::ensure_empty_file(&layout).expect("cache state empty file");
    let mut host = fixture.host();
    host.layout = layout;
    let request = ConfineRequest {
        grants: vec!["cache".into()],
        ..ConfineRequest::default()
    };
    let error = match confine::plan(&request, Harness::Generic, &fixture.cwd, &host) {
        Ok(_) => panic!("cache grant must reject a nested state directory"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("overlaps the a2amx directory"));

    let raw_write = confine::plan(
        &ConfineRequest {
            write: vec!["~/.cache".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &host,
    );
    assert!(raw_write.is_ok());
}

#[test]
fn cache_grant_preflight_refuses_a_state_directory_under_it() {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    std::fs::create_dir_all(&cache).expect("cache directory");
    let state = cache.join("state");
    let layout = a2amx::layout::Layout::new(state);
    layout.ensure().unwrap();
    let _empty = confine::ensure_empty_file(&layout).expect("cache state empty file");
    let mut host = fixture.host();
    host.layout = layout;
    let request = ConfineRequest {
        grants: vec!["cache".into()],
        ..ConfineRequest::default()
    };
    let preflight = confine::ensure_grant_dirs(&request, Harness::Generic, &host, true);
    let error = match confine::plan_with_preflight(
        &request,
        confine::PlanTarget {
            harness: Harness::Generic,
            cwd: &fixture.cwd,
            host: &host,
        },
        None,
        preflight,
    ) {
        Ok(_) => panic!("cache grant must reject a nested state directory"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("overlaps the a2amx directory"));
}

#[test]
fn missing_node_grant_path_is_skipped_after_preflight_without_creation() {
    let fixture = Fixture::new();
    let npm = fixture.home.join(".npm");
    let request = ConfineRequest {
        grants: vec!["node".into()],
        ..ConfineRequest::default()
    };
    let preflight = confine::ensure_grant_dirs(&request, Harness::Generic, &fixture.host(), false);
    assert!(preflight.is_empty());
    let plan = confine::plan_with_preflight(
        &request,
        confine::PlanTarget {
            harness: Harness::Generic,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        None,
        preflight,
    )
    .expect("missing node grant path plan");
    assert!(!npm.exists());
    assert!(plan.skipped_paths().contains(&npm));
}
