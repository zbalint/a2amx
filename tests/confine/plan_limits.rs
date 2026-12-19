use super::*;

#[test]
fn write_limit_error_precedes_hide_limit_error() {
    let fixture = Fixture::new();
    let request = ConfineRequest {
        write: (0..65).map(|index| format!("/tmp/path-{index}")).collect(),
        hide: (0..65).map(|index| format!("/tmp/hide-{index}")).collect(),
        ..ConfineRequest::default()
    };
    let error = match confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()) {
        Ok(_) => panic!("entry-count plan must fail"),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains("write has more than 64 entries"),
        "unexpected entry-count error: {error}"
    );
}

#[test]
fn a_list_of_exactly_64_entries_is_accepted() {
    let fixture = Fixture::new();
    let missing: Vec<String> = (0..confine::MAX_LIST_ENTRIES)
        .map(|index| {
            fixture
                .cwd
                .join(format!("missing-{index}"))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let cases = [
        (
            "write",
            ConfineRequest {
                write: missing.clone(),
                ..ConfineRequest::default()
            },
            "write has more than 64 entries",
        ),
        (
            "hide",
            ConfineRequest {
                hide: missing.clone(),
                ..ConfineRequest::default()
            },
            "hide has more than 64 entries",
        ),
        (
            "unhide",
            ConfineRequest {
                unhide: missing.clone(),
                ..ConfineRequest::default()
            },
            "unhide has more than 64 entries",
        ),
    ];

    for (label, mut request, expected_error) in cases {
        let plan = confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host())
            .unwrap_or_else(|error| panic!("{label} 64 entries must be accepted: {error:#}"));
        for path in &missing {
            assert!(
                plan.skipped
                    .iter()
                    .any(|skipped| skipped == Path::new(path)),
                "{label} path was not skipped: {path}"
            );
        }

        let extra = fixture
            .cwd
            .join(format!("missing-{}", confine::MAX_LIST_ENTRIES))
            .to_string_lossy()
            .into_owned();
        match label {
            "write" => request.write.push(extra.clone()),
            "hide" => request.hide.push(extra.clone()),
            "unhide" => request.unhide.push(extra),
            _ => unreachable!("known confinement list label"),
        }
        let error = match confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()) {
            Ok(_) => panic!("{label} 65 entries must be refused"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains(expected_error),
            "unexpected {label} entry-count error: {error}"
        );
    }
}

#[test]
fn hide_limit_error_precedes_unhide_limit_error() {
    let fixture = Fixture::new();
    let missing: Vec<String> = (0..=confine::MAX_LIST_ENTRIES)
        .map(|index| {
            fixture
                .cwd
                .join(format!("missing-{index}"))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let request = ConfineRequest {
        hide: missing.clone(),
        unhide: missing,
        ..ConfineRequest::default()
    };
    let error = match confine::plan(&request, Harness::Generic, &fixture.cwd, &fixture.host()) {
        Ok(_) => panic!("hide and unhide entry-count plan must fail"),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains("hide has more than 64 entries"),
        "unexpected entry-count error: {error}"
    );
    assert!(
        !error.to_string().contains("unhide"),
        "hide entry-count error must precede unhide: {error}"
    );
}

#[test]
fn write_error_precedes_bad_unhide_error() {
    let fixture = Fixture::new();
    let socket = fixture.home.join(".docker/run/docker.sock");
    std::fs::create_dir_all(socket.parent().expect("socket parent")).expect("socket directory");
    std::fs::write(&socket, "socket placeholder").expect("socket fixture");
    let error = match confine::plan(
        &ConfineRequest {
            write: vec!["~/.docker/run/docker.sock".into()],
            unhide: vec![fixture.state.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("container socket write must be refused first"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("write path"));
    assert!(!error.to_string().contains("unhide"));
}

#[test]
fn path_lists_and_argv_sizes_are_capped() {
    let fixture = Fixture::new();
    let too_many = ConfineRequest {
        write: (0..=confine::MAX_LIST_ENTRIES)
            .map(|index| format!("/tmp/path-{index}"))
            .collect(),
        ..ConfineRequest::default()
    };
    assert!(confine::plan(&too_many, Harness::Generic, &fixture.cwd, &fixture.host()).is_err());
    let too_many_unhide = ConfineRequest {
        unhide: (0..=confine::MAX_LIST_ENTRIES)
            .map(|index| format!("/tmp/unhide-{index}"))
            .collect(),
        ..ConfineRequest::default()
    };
    assert!(
        confine::plan(
            &too_many_unhide,
            Harness::Generic,
            &fixture.cwd,
            &fixture.host()
        )
        .is_err()
    );
    let too_long = ConfineRequest {
        hide: vec!["x".repeat(4097)],
        ..ConfineRequest::default()
    };
    assert!(confine::plan(&too_long, Harness::Generic, &fixture.cwd, &fixture.host()).is_err());
    let too_long_unhide = ConfineRequest {
        unhide: vec!["x".repeat(4097)],
        ..ConfineRequest::default()
    };
    assert!(
        confine::plan(
            &too_long_unhide,
            Harness::Generic,
            &fixture.cwd,
            &fixture.host()
        )
        .is_err()
    );
    let too_long_team_file = ConfineRequest {
        team_file: Some("x".repeat(4097)),
        ..ConfineRequest::default()
    };
    assert!(
        confine::plan(
            &too_long_team_file,
            Harness::Generic,
            &fixture.cwd,
            &fixture.host()
        )
        .is_err()
    );
    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    assert!(
        plan.with_bwrap(PathBuf::from("bwrap"))
            .wrap(vec!["x".repeat(128 * 1024 + 1)])
            .is_err()
    );
}

#[test]
fn total_argv_size_checks_sum_arguments_below_per_argument_cap() {
    let fixture = Fixture::new();
    let plan = || {
        confine::plan(
            &ConfineRequest::default(),
            Harness::Generic,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("plan")
        .with_bwrap(PathBuf::from("bwrap"))
    };
    let over_total_cap = vec!["x".repeat(131_000), "y".repeat(131_000)];
    assert!(plan().wrap(over_total_cap).is_err());
    let below_total_cap = vec!["x".repeat(120_000), "y".repeat(120_000)];
    assert!(plan().wrap(below_total_cap).is_ok());
}

#[test]
fn path_list_limits_are_reported_in_order_write_hide_unhide() {
    let fixture = Fixture::new();
    let over: Vec<String> = (0..=confine::MAX_LIST_ENTRIES)
        .map(|i| format!("/tmp/entry-{i}"))
        .collect();

    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                write: over.clone(),
                hide: over.clone(),
                ..ConfineRequest::default()
            },
            "write limit must precede hide limit",
        )
        .to_string(),
        "write has more than 64 entries"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                hide: over.clone(),
                unhide: over.clone(),
                ..ConfineRequest::default()
            },
            "hide limit must precede unhide limit",
        )
        .to_string(),
        "hide has more than 64 entries"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                unhide: over.clone(),
                grants: over,
                ..ConfineRequest::default()
            },
            "unhide limit must precede grants limit",
        )
        .to_string(),
        "unhide has more than 64 entries"
    );
}

#[test]
fn grants_and_keep_env_limits_are_reported_in_order() {
    let fixture = Fixture::new();
    let over: Vec<String> = (0..=confine::MAX_LIST_ENTRIES)
        .map(|i| format!("/tmp/entry-{i}"))
        .collect();

    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                grants: over,
                keep_env: vec!["GITHUB_TOKEN".into(); 65],
                ..ConfineRequest::default()
            },
            "grants limit must precede keep_env limit",
        )
        .to_string(),
        "grants has more than 64 entries"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                keep_env: {
                    let mut list = vec!["NOT_A_CRED".into()];
                    list.extend(std::iter::repeat_n("GITHUB_TOKEN".to_owned(), 64));
                    list
                },
                ..ConfineRequest::default()
            },
            "keep_env limit must precede keep_env entry validation",
        )
        .to_string(),
        "keep_env has more than 64 entries"
    );
}

#[test]
fn keep_env_errors_report_the_first_offender_in_list_order() {
    let fixture = Fixture::new();

    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                keep_env: vec!["NOT_A_CRED".into()],
                write: vec!["relative".into()],
                ..ConfineRequest::default()
            },
            "keep_env unknown entry must precede relative write",
        )
        .to_string(),
        "keep_env \"NOT_A_CRED\" is not unset by default, so there is nothing to keep"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                keep_env: vec![
                    "GITHUB_TOKEN".into(),
                    "GITHUB_TOKEN".into(),
                    "NOT_A_CRED".into(),
                ],
                ..ConfineRequest::default()
            },
            "repeated keep_env entry must be reported before later unknown entry",
        )
        .to_string(),
        "keep_env \"GITHUB_TOKEN\" is repeated"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                keep_env: vec![
                    "NOT_A_CRED".into(),
                    "GITHUB_TOKEN".into(),
                    "GITHUB_TOKEN".into(),
                ],
                ..ConfineRequest::default()
            },
            "unknown keep_env entry must be reported before later repeat",
        )
        .to_string(),
        "keep_env \"NOT_A_CRED\" is not unset by default, so there is nothing to keep"
    );
}

#[test]
fn entry_syntax_errors_precede_each_later_list_and_the_team_file_limit() {
    let fixture = Fixture::new();

    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                write: vec!["relative/first".into(), "$HOME/second".into()],
                hide: vec!["relative/hide".into()],
                ..ConfineRequest::default()
            },
            "write relative error must precede later write and hide errors",
        )
        .to_string(),
        "write entry \"relative/first\" must be an absolute path or start with ~/"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                hide: vec!["$HOME/bad-hide".into()],
                unhide: vec!["$HOME/bad-unhide".into()],
                ..ConfineRequest::default()
            },
            "hide syntax error must precede unhide syntax error",
        )
        .to_string(),
        "hide entry \"$HOME/bad-hide\": environment variables are not expanded; write the path out, or use ~/ for your home"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                unhide: vec!["$HOME/bad-unhide".into()],
                team_file: Some("x".repeat(confine::MAX_PATH_BYTES + 1)),
                ..ConfineRequest::default()
            },
            "unhide syntax error must precede team_file byte limit",
        )
        .to_string(),
        "unhide entry \"$HOME/bad-unhide\": environment variables are not expanded; write the path out, or use ~/ for your home"
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                team_file: Some(format!("rel/{}", "x".repeat(confine::MAX_PATH_BYTES))),
                ..ConfineRequest::default()
            },
            "team_file byte limit must precede relative check",
        )
        .to_string(),
        format!("team_file path exceeds {} bytes", confine::MAX_PATH_BYTES)
    );
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest {
                team_file: Some("relative/team.toml".into()),
                grants: vec!["no-such-grant".into()],
                ..ConfineRequest::default()
            },
            "relative team_file must precede unknown grant",
        )
        .to_string(),
        "team_file entry \"relative/team.toml\" must be an absolute path or start with ~/"
    );
}

#[test]
fn unknown_grants_are_reported_before_host_directory_checks_and_each_host_directory_is_checked() {
    let fixture = Fixture::new();

    let mut bad_home_host = fixture.host();
    bad_home_host.home = fixture._root.path().join("missing-home");
    let err = confine::plan(
        &ConfineRequest {
            grants: vec!["no-such-grant".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &bad_home_host,
    )
    .err()
    .expect("unknown grant must fail before host directory check");
    assert!(
        err.to_string()
            .starts_with("unknown confinement grant \"no-such-grant\"; valid grants:"),
        "grant::validate must run before builder errors"
    );
    let err = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &bad_home_host,
    )
    .err()
    .expect("missing home must fail");
    assert!(
        err.to_string().contains("home "),
        "builder error must check home"
    );

    let mut bad_root_host = fixture.host();
    bad_root_host.layout = a2amx::layout::Layout::new(fixture._root.path().join("missing-root"));
    let err = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &bad_root_host,
    )
    .err()
    .expect("missing root must fail");
    assert!(
        err.to_string().contains("a2amx root "),
        "builder error must check root"
    );

    let mut bad_runtime_host = fixture.host();
    bad_runtime_host.runtime_dir = fixture._root.path().join("missing-runtime");
    let err = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &bad_runtime_host,
    )
    .err()
    .expect("missing runtime directory must fail");
    assert!(
        err.to_string().contains("runtime directory "),
        "builder error must check runtime directory"
    );
}

#[test]
fn cwd_checks_precede_the_empty_file_check() {
    let fixture = Fixture::new();

    std::fs::write(&fixture.empty, b"not-empty").expect("non-empty confine-empty");
    assert_eq!(
        plan_error(
            &fixture,
            ConfineRequest::default(),
            "non-empty confine-empty must fail",
        )
        .to_string(),
        "confinement empty file must be an empty run file"
    );
    let missing_cwd = fixture._root.path().join("missing-cwd");
    let err = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &missing_cwd,
        &fixture.host(),
    )
    .err()
    .expect("missing cwd must fail before empty file check");
    assert!(
        err.to_string().contains("cwd "),
        "missing cwd must fail before empty file check"
    );
    let file_cwd = fixture._root.path().join("file-cwd");
    std::fs::write(&file_cwd, "not a dir").expect("file cwd");
    let err = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &file_cwd,
        &fixture.host(),
    )
    .err()
    .expect("file cwd must fail before empty file check");
    assert_eq!(
        err.to_string(),
        format!(
            "cwd is not a directory: {}",
            std::fs::canonicalize(&file_cwd).expect("canon").display()
        )
    );
}
