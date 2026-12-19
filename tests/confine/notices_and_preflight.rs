use super::*;

#[test]
fn notice_describes_restrictions_and_keeps_closing_sentence() {
    let fixture = Fixture::new();
    let restricted = confine::plan(
        &ConfineRequest {
            hide: vec![fixture.cwd.join("missing").to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    let restricted_notice = confine::notice(&restricted);
    for fragment in [
        "Skipped missing paths:",
        "Container engines are restricted.",
        "/tmp is private",
    ] {
        assert!(restricted_notice.contains(fragment), "{fragment}");
    }
    assert!(restricted_notice.ends_with(confine::CLOSING_NOTICE));
    let allowed = confine::plan(
        &ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    assert!(
        confine::notice(&allowed)
            .contains("Container engines allowed: docker. Other container engines are restricted.")
    );
}

#[test]
fn notice_caps_each_category_at_twenty_entries() {
    let fixture = Fixture::new();
    for (count, suffix) in [(21, "and 1 more"), (25, "and 5 more")] {
        let mut plan = confine::plan(
            &ConfineRequest::default(),
            Harness::Generic,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("plan");
        plan.writable.clear();
        plan.hidden.clear();
        plan.writable
            .extend((0..count).map(|index| PathBuf::from(format!("/cap-writable-{index}"))));
        plan.hidden
            .extend((0..count).map(|index| PathBuf::from(format!("/cap-hidden-{index}"))));
        let text = confine::notice(&plan);
        assert_eq!(text.matches("/cap-writable-").count(), 20);
        assert_eq!(text.matches("/cap-hidden-").count(), 20);
        assert!(text.contains(suffix));
        assert!(text.len() <= 12 * 1024);
        assert!(text.ends_with(confine::CLOSING_NOTICE));
    }
    let mut under_cap = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("under-cap plan");
    under_cap.writable.clear();
    under_cap
        .writable
        .extend((0..19).map(|index| PathBuf::from(format!("/under-cap-{index}"))));
    assert!(!confine::notice(&under_cap).contains("and 0 more"));
}
#[test]
fn notice_always_names_the_working_directory() {
    let fixture = Fixture::new();
    let mut plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    plan.writable.clear();
    plan.writable
        .extend((0..25).map(|index| PathBuf::from(format!("/a-{index:02}"))));
    plan.writable.push(plan.cwd.clone());
    let text = confine::notice(&plan);
    let writable_line = text
        .lines()
        .find(|line| line.starts_with("Writable locations: "))
        .expect("writable notice line");
    assert!(writable_line.starts_with(&format!("Writable locations: {},", plan.cwd.display())));
    assert!(writable_line.contains("and 6 more"));

    plan.writable.retain(|path| path != &plan.cwd);
    let text = confine::notice(&plan);
    let writable_line = text
        .lines()
        .find(|line| line.starts_with("Writable locations: "))
        .expect("writable notice line");
    assert!(!writable_line.contains(&plan.cwd.display().to_string()));
}
#[test]
fn notice_truncation_handles_multibyte_paths_without_panicking() {
    let fixture = Fixture::new();
    let mut plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    for index in 0..20 {
        plan.writable.push(PathBuf::from(format!(
            "/path-{index}-{}",
            "é".repeat(2_000)
        )));
    }
    let text = confine::notice(&plan);
    assert!(text.len() <= 12 * 1024);
    assert!(text.ends_with(confine::CLOSING_NOTICE));
}

#[test]
fn prompt_notice_preserves_bubblewrap_separator() {
    let wrapped = vec![
        "bwrap".into(),
        "--ro-bind".into(),
        "/".into(),
        "/".into(),
        "--".into(),
        "claude".into(),
        "--append-system-prompt=old".into(),
        "--".into(),
        "after".into(),
    ];
    let result =
        a2amx::harness::append_system_prompt(wrapped, "notice", Harness::Claude, Path::new("."))
            .expect("append");
    assert_eq!(
        result[4..],
        [
            "--",
            "claude",
            "--append-system-prompt=old\n\nnotice",
            "--",
            "after",
        ]
    );
}
#[test]
fn append_system_prompt_extends_the_last_occurrence() {
    let result = a2amx::harness::append_system_prompt(
        vec![
            "claude".into(),
            "--append-system-prompt".into(),
            "one".into(),
            "--append-system-prompt=two".into(),
        ],
        "notice",
        Harness::Claude,
        Path::new("."),
    )
    .expect("append");
    assert_eq!(result[2], "one");
    assert_eq!(result[3], "--append-system-prompt=two\n\nnotice");
}

fn prompt_error(argv: &[&str], harness: Harness, cwd: &Path) -> String {
    let args: Vec<String> = argv.iter().copied().map(String::from).collect();
    a2amx::harness::validate_prompt_options(&args, harness, cwd)
        .unwrap_err()
        .to_string()
}

fn append_notice(argv: &[&str], harness: Harness, cwd: &Path) -> anyhow::Result<Vec<String>> {
    let args: Vec<String> = argv.iter().copied().map(String::from).collect();
    a2amx::harness::append_system_prompt(args, "notice", harness, cwd)
}

fn prompt_accepted(argv: &[&str], harness: Harness, cwd: &Path) -> bool {
    let args: Vec<String> = argv.iter().copied().map(String::from).collect();
    a2amx::harness::validate_prompt_options(&args, harness, cwd).is_ok()
}

#[test]
fn append_system_prompt_refuses_the_claude_file_option() {
    assert!(
        append_notice(
            &[
                "bwrap",
                "--",
                "claude",
                "--append-system-prompt-file=prompt.txt"
            ],
            Harness::Claude,
            Path::new("."),
        )
        .is_err()
    );
}

#[test]
fn append_system_prompt_refuses_an_omp_value_naming_an_existing_file() {
    let file = tempfile::NamedTempFile::new().expect("prompt file");
    let path = file.path().to_string_lossy();
    assert!(
        append_notice(
            &["bwrap", "--", "omp", "--append-system-prompt", &path],
            Harness::Omp,
            Path::new("."),
        )
        .is_err()
    );
}

#[test]
fn append_system_prompt_refuses_an_omp_value_naming_a_relative_existing_file() {
    let root = tempfile::tempdir().expect("prompt directory");
    std::fs::write(root.path().join("prompt.txt"), "prompt").expect("relative prompt");
    assert!(
        append_notice(
            &["bwrap", "--", "omp", "--append-system-prompt=prompt.txt"],
            Harness::Omp,
            root.path(),
        )
        .is_err()
    );
}

#[test]
fn prompt_options_after_the_argument_separator_are_not_checked() {
    assert!(prompt_accepted(
        &["claude", "--", "--append-system-prompt-file=prompt.txt"],
        Harness::Claude,
        Path::new("."),
    ));
    let root = tempfile::tempdir().expect("prompt directory");
    std::fs::write(root.path().join("prompt.txt"), "prompt").expect("relative prompt");
    assert!(prompt_accepted(
        &["omp", "--", "--append-system-prompt=prompt.txt"],
        Harness::Omp,
        root.path(),
    ));
}

#[test]
fn a_missing_append_system_prompt_value_is_refused_with_its_message() {
    assert_eq!(
        prompt_error(
            &["claude", "--append-system-prompt"],
            Harness::Claude,
            Path::new("."),
        ),
        "--append-system-prompt is missing its value"
    );
}

#[test]
fn the_append_system_prompt_file_option_is_refused_with_its_message_also_in_the_value_position() {
    assert_eq!(
        prompt_error(
            &["claude", "--append-system-prompt-file", "prompt.txt"],
            Harness::Claude,
            Path::new("."),
        ),
        "confinement cannot be combined with --append-system-prompt-file"
    );
    assert_eq!(
        prompt_error(
            &[
                "claude",
                "--append-system-prompt",
                "--append-system-prompt-file"
            ],
            Harness::Claude,
            Path::new("."),
        ),
        "confinement cannot be combined with --append-system-prompt-file"
    );
}

#[test]
fn omp_existing_file_value_is_refused_before_a_trailing_missing_value() {
    let root = tempfile::tempdir().expect("prompt directory");
    std::fs::write(root.path().join("prompt.txt"), "prompt").expect("relative prompt");
    assert_eq!(
        prompt_error(
            &[
                "omp",
                "--append-system-prompt=prompt.txt",
                "--append-system-prompt"
            ],
            Harness::Omp,
            root.path(),
        ),
        "confinement cannot use an existing file as OMP's append-system-prompt value"
    );
}

#[test]
fn omp_empty_append_system_prompt_value_is_accepted() {
    let root = tempfile::tempdir().expect("prompt directory");
    assert!(prompt_accepted(
        &["omp", "--append-system-prompt="],
        Harness::Omp,
        root.path(),
    ));
}

#[test]
fn codex_and_agy_accept_append_system_prompt_file_values() {
    let root = tempfile::tempdir().expect("prompt directory");
    std::fs::write(root.path().join("prompt.txt"), "prompt").expect("relative prompt");
    for harness in [Harness::Codex, Harness::Agy] {
        assert!(prompt_accepted(
            &["cmd", "--append-system-prompt=prompt.txt"],
            harness,
            root.path(),
        ));
    }
}

#[test]
fn append_system_prompt_returns_generic_argv_unchanged() {
    let generic_argv = ["sh", "--append-system-prompt"];
    assert_eq!(
        append_notice(&generic_argv, Harness::Generic, Path::new(".")).unwrap(),
        generic_argv
    );
}

#[test]
fn preflight_rejects_missing_bwrap() {
    let missing = Path::new("/definitely/missing/a2amx-bwrap");
    assert!(confine::preflight(missing).is_err());
}

#[test]
fn launch_argv_prefixes_generic_with_env_wrappers() {
    let fixture = Fixture::new();
    let plan = |harness| {
        confine::plan(
            &ConfineRequest::default(),
            harness,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("plan")
        .with_bwrap(PathBuf::from("/usr/bin/bwrap"))
    };
    let generic = confine::launch_argv(
        &plan(Harness::Generic),
        "",
        vec!["sh".into(), "-c".into(), "true".into()],
        Harness::Generic,
    )
    .expect("generic launch argv");
    assert_eq!(
        generic[..3],
        ["/usr/bin/env", "--ignore-signal=INT", "/usr/bin/bwrap"]
    );
    assert!(generic.windows(4).any(|window| {
        window
            .iter()
            .map(String::as_str)
            .eq(["--", "/usr/bin/env", "--default-signal=INT", "sh"])
    }));

    for harness in [Harness::Claude, Harness::Omp] {
        let argv = confine::launch_argv(
            &plan(harness),
            "",
            vec!["sh".into(), "-c".into(), "true".into()],
            harness,
        )
        .expect("harness launch argv");
        assert_eq!(argv.first().map(String::as_str), Some("/usr/bin/bwrap"));
        assert!(
            !argv
                .iter()
                .any(|argument| argument == "--default-signal=INT")
        );
    }
}

#[test]
fn preflight_env_refuses_an_env_without_the_flags() {
    let failing = stub_path_dir(42);
    let failing_env = failing.path().join("bwrap");
    let error = confine::preflight_env(&failing_env).expect_err("failing env probe");
    let message = error.to_string();
    assert!(message.contains("--ignore-signal"));
    assert!(message.contains("--default-signal"));

    let passing = stub_path_dir(0);
    assert!(confine::preflight_env(&passing.path().join("bwrap")).is_ok());

    let recorder = tempfile::tempdir().expect("env recorder directory");
    let recorder_script = recorder.path().join("env");
    write_executable(
        &recorder_script,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"${0%/*}/args\"\n",
    );
    confine::preflight_env(&recorder_script).expect("recording env probe");
    let recorded = std::fs::read_to_string(recorder.path().join("args"))
        .expect("env recorder output")
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let recorder_path = recorder_script.to_string_lossy().into_owned();
    assert_eq!(
        recorded,
        vec![
            "--ignore-signal=INT".to_owned(),
            recorder_path.clone(),
            "--default-signal=INT".to_owned(),
            recorder_path,
        ]
    );

    let missing = Path::new("/definitely/missing/a2amx-env");
    let error = confine::preflight_env(missing).expect_err("missing env probe");
    assert!(error.to_string().contains("a2amx-env"));
}

#[test]
fn find_executable_ignores_relative_and_empty_entries() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected = std::fs::canonicalize(manifest.join("scripts/prepush-fast.sh"))
        .expect("tracked executable");
    assert!(
        confine::find_executable("prepush-fast.sh", OsStr::new("scripts")).is_none(),
        "relative PATH entry must be ignored"
    );
    assert!(
        confine::find_executable("scripts/prepush-fast.sh", OsStr::new("")).is_none(),
        "empty PATH entry must be ignored"
    );
    assert!(
        confine::find_executable("scripts/prepush-fast.sh", OsStr::new(":")).is_none(),
        "empty PATH entries must be ignored"
    );
    let absolute_path = OsString::from(format!("{}:/usr/bin", manifest.join("scripts").display()));
    assert_eq!(
        confine::find_executable("prepush-fast.sh", &absolute_path),
        Some(expected)
    );
}

#[test]
fn resolve_bwrap_refuses_a_relative_file_path() {
    let error = confine::resolve_bwrap(Some(OsStr::new("scripts/prepush-fast.sh")))
        .expect_err("relative file path must not select bwrap");
    assert_eq!(error.to_string(), "bubblewrap was not found in PATH");
    let error =
        confine::resolve_bwrap(Some(OsStr::new("scripts"))).expect_err("directory is not bwrap");
    assert_eq!(error.to_string(), "bubblewrap was not found in PATH");
}
