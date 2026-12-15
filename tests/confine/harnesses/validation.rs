use super::*;

fn outside_root_error(link: &Path, target: &Path, root: &Path) -> String {
    format!(
        "harness data path {} resolves to {}, outside {}; remove the link, keep the data inside {}, or open it with write = [\"{}\"] if that is intended",
        link.display(),
        target.display(),
        root.display(),
        root.display(),
        target.display(),
    )
}

#[test]
fn write_guard_refuses_the_state_directory_and_allows_the_runtime_directory() {
    let fixture = Fixture::new();
    assert!(
        confine::check_write_allowed(&fixture.state, &fixture.home, &fixture.state, false).is_err()
    );
    assert!(
        confine::check_write_allowed(
            fixture.state.parent().expect("parent"),
            &fixture.home,
            &fixture.state,
            false,
        )
        .is_err()
    );
    assert!(
        confine::check_write_allowed(&fixture.runtime, &fixture.home, &fixture.state, false)
            .is_ok()
    );
    assert!(
        confine::check_write_allowed(
            fixture.state.parent().expect("state ancestor"),
            &fixture.home,
            &fixture.state,
            true,
        )
        .is_ok()
    );
    let state_child = fixture.state.join("nested");
    std::fs::create_dir_all(&state_child).expect("state child");
    assert!(
        confine::check_write_allowed(&state_child, &fixture.home, &fixture.state, true).is_err()
    );
}

#[test]
fn unhide_guard_refuses_home_state_runtime_and_the_admin_token() {
    let fixture = Fixture::new();
    assert!(
        confine::check_unhide_allowed(
            &fixture.home,
            &fixture.state,
            &fixture.runtime,
            &fixture.home
        )
        .is_err()
    );
    assert!(
        confine::check_unhide_allowed(
            fixture.home.parent().expect("home parent"),
            &fixture.state,
            &fixture.runtime,
            &fixture.home
        )
        .is_err()
    );
    std::fs::write(fixture.state.join("run/admin.token"), "admin").expect("admin token");
    for path in [
        fixture.state.join("run/admin.token"),
        fixture.state.clone(),
        fixture.runtime.clone(),
    ] {
        assert!(
            confine::check_unhide_allowed(&path, &fixture.state, &fixture.runtime, &fixture.home)
                .is_err()
        );
    }
}

#[test]
fn a_generic_plan_refuses_home_as_cwd_and_writes_over_the_root_state_or_runtime() {
    let fixture = Fixture::new();
    assert!(
        confine::plan(
            &ConfineRequest::default(),
            Harness::Generic,
            &fixture.home,
            &fixture.host()
        )
        .is_err()
    );
    for write in [
        String::from("/"),
        text(&fixture.state),
        text(&fixture.runtime),
    ] {
        assert!(
            plan_for(
                &fixture,
                Harness::Generic,
                ConfineRequest {
                    write: vec![write],
                    ..ConfineRequest::default()
                },
            )
            .is_err()
        );
    }
}

#[test]
fn a_claude_data_link_outside_the_root_is_refused_before_setup() {
    let claude = Fixture::new();
    let claude_root = claude.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let claude_projects = claude_root.join("projects");
    symlink(&claude.state, &claude_projects).expect("claude projects symlink");
    let claude_error = plan_for(&claude, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("claude projects symlink outside root");
    let claude_root_canon = canon(&claude_root);
    let claude_state_canon = canon(&claude.state);
    // Validation's inside-root check fires before mount_data_dir.
    assert_eq!(
        claude_error.to_string(),
        outside_root_error(&claude_projects, &claude_state_canon, &claude_root_canon)
    );
}

#[test]
fn an_omp_data_link_into_the_state_directory_is_refused_before_setup() {
    let omp = Fixture::new();
    let omp_root = omp.home.join(".omp");
    std::fs::create_dir_all(&omp_root).expect("omp root");
    let omp_agent = omp_root.join("agent");
    symlink(&omp.state, &omp_agent).expect("omp agent symlink");
    let omp_error = plan_for(&omp, Harness::Omp, ConfineRequest::default())
        .err()
        .expect("omp agent symlink overlapping state");
    let omp_state_canon = canon(&omp.state);
    // `.omp/agent` is its own expected_source, so its inside check passes and check_write_allowed fires.
    assert_eq!(
        omp_error.to_string(),
        format!(
            "writable path {} overlaps the a2amx directory",
            omp_state_canon.display()
        )
    );
}

#[test]
fn a_dangling_data_directory_link_is_refused() {
    // Dangling symlink in a data directory path is refused with exact text.
    let dangling = Fixture::new();
    let claude_root = dangling.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let projects = claude_root.join("projects");
    symlink(dangling.home.join("does-not-exist"), &projects).expect("dangling symlink");
    let error = plan_for(&dangling, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("dangling data dir symlink");
    assert_eq!(
        error.to_string(),
        format!(
            "harness data path cannot be canonicalized: {}",
            projects.display()
        )
    );
}

#[test]
fn a_claude_json_link_to_a_directory_is_refused_with_home_as_the_root() {
    // ~/.claude.json symlink to a directory is refused with home as root.
    let dir_link = Fixture::new();
    let sub = dir_link.home.join("sub");
    std::fs::create_dir_all(&sub).expect("sub dir");
    let claude_json = dir_link.home.join(".claude.json");
    symlink(&sub, &claude_json).expect("claude.json dir symlink");
    let error = plan_for(&dir_link, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("claude.json dir symlink");
    let home_canon = canon(&dir_link.home);
    let sub_canon = canon(&sub);
    assert_eq!(
        error.to_string(),
        outside_root_error(&claude_json, &sub_canon, &home_canon)
    );
}

#[test]
fn a_claude_json_link_to_a_nested_file_is_refused_with_home_as_the_root() {
    // ~/.claude.json symlink to a file in a subdirectory is refused with home as root.
    let nested_file = Fixture::new();
    let nested_dir = nested_file.home.join("sub");
    std::fs::create_dir_all(&nested_dir).expect("sub dir");
    let nested_target = nested_dir.join("other.json");
    std::fs::write(&nested_target, "{}").expect("nested target");
    let claude_json = nested_file.home.join(".claude.json");
    symlink(&nested_target, &claude_json).expect("nested claude.json symlink");
    let error = plan_for(&nested_file, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("claude.json nested file symlink");
    let home_canon = canon(&nested_file.home);
    let nested_canon = canon(&nested_target);
    assert_eq!(
        error.to_string(),
        outside_root_error(&claude_json, &nested_canon, &home_canon)
    );
}

#[test]
fn an_explicit_write_still_fails_against_the_runtime_directory() {
    // Explicit write skips inside check, but check_write_allowed and check_write_runtime_allowed still fire.
    let runtime_link = Fixture::new();
    let claude_root = runtime_link.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let runtime_target = runtime_link.runtime.join("rt-dir");
    std::fs::create_dir_all(&runtime_target).expect("rt dir");
    symlink(&runtime_target, claude_root.join("projects")).expect("rt symlink");
    let error = plan_for(
        &runtime_link,
        Harness::Claude,
        ConfineRequest {
            write: vec![text(&runtime_target)],
            ..ConfineRequest::default()
        },
    )
    .err()
    .expect("explicit write still checked against runtime_dir");
    let runtime_target_canon = canon(&runtime_target);
    assert_eq!(
        error.to_string(),
        format!(
            "writable path {} overlaps the runtime directory",
            runtime_target_canon.display()
        )
    );
}

#[test]
fn the_inside_root_check_fires_before_the_state_directory_guard() {
    // Check order: inside check fires BEFORE check_write_allowed when not explicit.
    let state_link = Fixture::new();
    let claude_root = state_link.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let state_target = state_link.state.join("sub");
    std::fs::create_dir_all(&state_target).expect("state sub");
    let projects = claude_root.join("projects");
    symlink(&state_target, &projects).expect("state symlink");
    let error = plan_for(&state_link, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("inside check fires before check_write_allowed");
    assert!(error.to_string().contains("outside"));
}

#[test]
fn data_sources_are_checked_before_data_directories() {
    // Path order: sources -> dirs -> files.
    // OMP: source (~/.omp/agent -> state) fails before dir (~/.omp/cache -> outside).
    let src_vs_dir = Fixture::new();
    let omp_root = src_vs_dir.home.join(".omp");
    std::fs::create_dir_all(&omp_root).expect("omp root");
    symlink(&src_vs_dir.state, omp_root.join("agent")).expect("omp agent state symlink");
    let outside_cache = src_vs_dir._root.path().join("outside-cache");
    std::fs::create_dir_all(&outside_cache).expect("outside cache");
    symlink(&outside_cache, omp_root.join("cache")).expect("omp cache escape");
    let error = plan_for(&src_vs_dir, Harness::Omp, ConfineRequest::default())
        .err()
        .expect("source checked before dirs");
    assert!(
        error.to_string().contains("overlaps the a2amx directory"),
        "expected source (.omp/agent -> state) to fail before dir (.omp/cache): {error}"
    );
}

#[test]
fn data_directories_are_checked_before_data_files() {
    let dir_vs_file = Fixture::new();
    let claude_root = dir_vs_file.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let escape_dir = dir_vs_file._root.path().join("escape-dir");
    let escape_file = dir_vs_file._root.path().join("escape-file");
    std::fs::create_dir_all(&escape_dir).expect("escape dir");
    std::fs::write(&escape_file, "x").expect("escape file");
    let projects = claude_root.join("projects");
    symlink(&escape_dir, &projects).expect("projects escape");
    symlink(&escape_file, claude_root.join("history.jsonl")).expect("history escape");
    let error = plan_for(&dir_vs_file, Harness::Claude, ConfineRequest::default())
        .err()
        .expect("dirs checked before files");
    assert!(
        error.to_string().contains(&projects.display().to_string()),
        "expected projects to fail before history.jsonl: {error}"
    );
}

#[test]
fn a_codex_root_link_into_the_state_directory_is_not_refused_or_opened() {
    // F7: symlinked ~/.codex pointing into state is neither refused by validation nor opened as data.
    let codex = Fixture::new();
    let state_codex = codex.state.join("codex-dir");
    std::fs::create_dir_all(&state_codex).expect("state codex");
    symlink(&state_codex, codex.home.join(".codex")).expect("codex symlink");
    let codex_plan = plan_for(
        &codex,
        Harness::Codex,
        ConfineRequest {
            hide: vec!["~/.codex".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("symlinked ~/.codex is not refused by harness data validation");
    assert_eq!(codex_plan.writable, vec![canon(&codex.cwd)]);
}

#[test]
fn a_claude_json_link_to_a_file_in_home_is_accepted_and_writable() {
    // F8a: symlink at ~/.claude.json pointing to a regular file directly in home is accepted and canonical target is writable.
    let claude_link = Fixture::new();
    std::fs::create_dir_all(claude_link.home.join(".claude")).expect("claude root");
    let real_claude_json = claude_link.home.join("real-claude.json");
    std::fs::write(&real_claude_json, "{}").expect("real claude.json");
    symlink(&real_claude_json, claude_link.home.join(".claude.json"))
        .expect("claude.json home symlink");
    let claude_link_plan = plan_for(&claude_link, Harness::Claude, ConfineRequest::default())
        .expect("symlinked ~/.claude.json to file in home is accepted");
    assert!(
        claude_link_plan
            .writable
            .contains(&canon(&real_claude_json))
    );
}

#[test]
fn an_explicit_write_under_the_state_directory_still_fails_the_guard() {
    // F8b: explicit write entry for a harness data path skips inside check but still hits check_write_allowed
    // in validate_harness_data_paths before bind_operator_writes processes an earlier runtime write entry.
    let explicit_state = Fixture::new();
    let claude_root = explicit_state.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let runtime_first = explicit_state.runtime.join("rt-first");
    std::fs::create_dir_all(&runtime_first).expect("runtime first");
    let state_target = explicit_state.state.join("explicit-target");
    std::fs::create_dir_all(&state_target).expect("state target");
    symlink(&state_target, claude_root.join("projects")).expect("projects state symlink");
    let error = plan_for(
        &explicit_state,
        Harness::Claude,
        ConfineRequest {
            write: vec![text(&runtime_first), text(&state_target)],
            ..ConfineRequest::default()
        },
    )
    .err()
    .expect("explicit write under state dir must still fail check_write_allowed");
    let state_target_canon = canon(&state_target);
    assert_eq!(
        error.to_string(),
        format!(
            "writable path {} overlaps the a2amx directory",
            state_target_canon.display()
        )
    );
}
