use super::*;

#[test]
fn harness_config_default_opens_only_the_harness_root() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_root = canon(&claude.home.join(".claude"));
    let claude_plan =
        plan_for(&claude, Harness::Claude, ConfineRequest::default()).expect("Claude plan");
    assert!(claude_plan.writable.contains(&claude_root));
    assert!(claude_plan.overlay_parents().is_empty());
    assert!(claude_plan.grants.is_empty());

    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let omp_root = canon(&omp.home.join(".omp"));
    let omp_plan = plan_for(&omp, Harness::Omp, ConfineRequest::default()).expect("OMP plan");
    assert!(omp_plan.writable.contains(&omp_root));
    assert!(omp_plan.overlay_parents().is_empty());

    let generic = Fixture::new();
    let generic_plan =
        plan_for(&generic, Harness::Generic, ConfineRequest::default()).expect("Generic plan");
    assert!(!generic_plan.writable.contains(&generic.home.join(".cargo")));
    assert!(!generic_plan.writable.contains(&generic.home.join(".cache")));
}

#[test]
fn confine_info_grants_are_sorted_deduplicated_and_include_implicit_harness_config() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, false);
    let plan = plan_for(
        &claude,
        Harness::Claude,
        ConfineRequest {
            grants: vec!["ssh".into(), "cache".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Claude plan");
    assert_eq!(plan.grants, vec!["cache", "ssh"]);
    let info = plan.confine_info();
    assert_eq!(info.grants, vec!["cache", "harness-config", "ssh"]);
    assert_eq!(info.write, Vec::<String>::new());

    // An impersonal request that already names harness-config must not duplicate it.
    let granted = plan_for(
        &claude,
        Harness::Claude,
        ConfineRequest {
            grants: vec!["harness-config".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("explicit harness-config plan");
    assert_eq!(granted.confine_info().grants, vec!["harness-config"]);
}

#[test]
fn codex_plan_opens_its_own_root_for_writing() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".codex")).expect("Codex home");
    let plan =
        plan_for(&fixture, Harness::Codex, ConfineRequest::default()).expect("Codex confinement");
    assert!(
        plan.writable
            .iter()
            .any(|path| path == &fixture.home.join(".codex"))
    );
}

#[test]
fn codex_plan_leaves_the_auth_file_visible() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".codex")).expect("Codex home");
    std::fs::write(fixture.home.join(".codex/auth.json"), "{}").expect("Codex auth");
    let plan = plan_for(&fixture, Harness::Codex, ConfineRequest::default()).expect("Codex plan");
    let codex_home = fixture.home.join(".codex");
    assert!(!plan.hidden_paths().contains(&codex_home.join("auth.json")));
}

#[test]
fn agy_plan_opens_only_the_antigravity_data_directory() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    let antigravity = gemini.join("antigravity-cli");
    let config = gemini.join("config");
    let token = antigravity.join("antigravity-oauth-token");
    let scope = fixture.home.join(".config/antigravity");
    std::fs::create_dir_all(&config).expect("Gemini config");
    std::fs::create_dir_all(&antigravity).expect("Antigravity data");
    std::fs::create_dir_all(&scope).expect("credential scope");
    std::fs::write(&token, "fixture").expect("OAuth token");

    let plan =
        plan_for(&fixture, Harness::Agy, ConfineRequest::default()).expect("Agy confinement");
    let antigravity = canon(&antigravity);
    let gemini = canon(&gemini);
    let config = canon(&config);
    let token = canon(&token);
    let scope = canon(&scope);
    assert!(plan.writable.contains(&antigravity));
    assert!(
        !plan
            .writable
            .iter()
            .any(|path| path == &gemini || config.starts_with(path))
    );
    assert!(!plan.hidden_paths().contains(&token));
    assert!(!plan.hidden_paths().contains(&scope));
    assert!(!plan.skipped_paths().contains(&token));
    assert!(!plan.skipped_paths().contains(&scope));
}

#[test]
fn the_harness_config_grant_opens_the_whole_agy_root() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    let antigravity = gemini.join("antigravity-cli");
    let config = gemini.join("config");
    let token = antigravity.join("antigravity-oauth-token");
    let scope = fixture.home.join(".config/antigravity");
    std::fs::create_dir_all(&config).expect("Gemini config");
    std::fs::create_dir_all(&antigravity).expect("Antigravity data");
    std::fs::create_dir_all(&scope).expect("credential scope");
    std::fs::write(&token, "fixture").expect("OAuth token");

    let antigravity = canon(&antigravity);
    let gemini = canon(&gemini);
    let granted = plan_for(
        &fixture,
        Harness::Agy,
        ConfineRequest {
            grants: vec!["harness-config".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Agy harness-config grant");
    assert!(granted.writable.contains(&gemini));
    assert!(!granted.writable.contains(&antigravity));
}

#[test]
fn claude_data_plan_lists_exactly_its_directories_and_files_as_writable() {
    // Claude: unhide ~/.claude so effective_grants does not collapse data mounts into harness-config.
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_home_file = claude.home.join(".claude.json");
    std::fs::write(&claude_home_file, "{}").expect("claude.json");
    let claude_plan = plan_for(
        &claude,
        Harness::Claude,
        ConfineRequest {
            unhide: vec!["~/.claude".into()],
            no_default_hides: true,
            ..ConfineRequest::default()
        },
    )
    .expect("Claude data plan");
    let claude_root = claude.home.join(".claude");
    let mut expected_claude_writable = vec![canon(&claude.cwd)];
    for name in [
        "projects",
        "todos",
        "shell-snapshots",
        "session-env",
        "sessions",
        "statsig",
        "file-history",
        "paste-cache",
        "debug",
        "cache",
        "telemetry",
        "plans",
        "backups",
    ] {
        expected_claude_writable.push(canon(&claude_root.join(name)));
    }
    for name in ["history.jsonl", "stats-cache.json", ".credentials.json"] {
        expected_claude_writable.push(canon(&claude_root.join(name)));
    }
    expected_claude_writable.push(canon(&claude_home_file));
    expected_claude_writable.sort();
    assert_eq!(claude_plan.writable, expected_claude_writable);
    let claude_home_skipped: Vec<PathBuf> = claude_plan
        .skipped_paths()
        .iter()
        .filter(|path| path.starts_with(&claude_root) || *path == &claude_home_file)
        .cloned()
        .collect();
    assert_eq!(claude_home_skipped, Vec::<PathBuf>::new());
}

#[test]
fn omp_data_plan_lists_databases_with_their_sidecars_in_sorted_order() {
    // OMP: 7 dirs, BTreeSet-ordered *.db + -wal/-shm, stats.db only when a file, non-.db ignored, .db dir still listed.
    let omp = Fixture::new();
    let omp_root = omp.home.join(".omp");
    let omp_agent = omp_root.join("agent");
    std::fs::create_dir_all(&omp_agent).expect("omp agent");
    std::fs::write(omp_agent.join("b.db"), "b").expect("b.db");
    std::fs::write(omp_agent.join("a.db"), "a").expect("a.db");
    std::fs::write(omp_agent.join("a.db-wal"), "wal").expect("a.db-wal");
    std::fs::write(omp_agent.join("notes.txt"), "txt").expect("non-db");
    std::fs::create_dir_all(omp_agent.join("dir.db")).expect("dir.db");
    std::fs::write(omp_root.join("stats.db"), "stats").expect("stats.db");
    let omp_plan = plan_for(
        &omp,
        Harness::Omp,
        ConfineRequest {
            unhide: vec!["~/.omp".into()],
            no_default_hides: true,
            ..ConfineRequest::default()
        },
    )
    .expect("OMP data plan");
    let omp_root_canon = canon(&omp_root);
    let omp_agent_canon = canon(&omp_agent);
    let mut expected_omp_writable = vec![
        canon(&omp.cwd),
        omp_agent_canon.join("a.db"),
        omp_agent_canon.join("a.db-wal"),
        omp_root.join("agent/a.db-shm"),
        omp_agent_canon.join("b.db"),
        omp_root.join("agent/b.db-wal"),
        omp_root.join("agent/b.db-shm"),
        omp_agent_canon.join("dir.db"),
        omp_root_canon.join("stats.db"),
        omp_root.join("stats.db-wal"),
        omp_root.join("stats.db-shm"),
    ];
    for name in [
        "cache",
        "logs",
        "run",
        "agent/sessions",
        "agent/projects",
        "agent/cache",
        "agent/blobs",
    ] {
        expected_omp_writable.push(omp_root.join(name));
    }
    expected_omp_writable.sort();
    assert_eq!(omp_plan.writable, expected_omp_writable);
    let mut expected_omp_skipped = vec![
        omp_root.join("agent/a.db-shm"),
        omp_root.join("agent/b.db-wal"),
        omp_root.join("agent/b.db-shm"),
        omp_root.join("agent/dir.db-wal"),
        omp_root.join("agent/dir.db-shm"),
        omp_root.join("stats.db-wal"),
        omp_root.join("stats.db-shm"),
    ];
    expected_omp_skipped.sort();
    let omp_home_skipped: Vec<PathBuf> = omp_plan
        .skipped_paths()
        .iter()
        .filter(|path| path.starts_with(&omp_root))
        .cloned()
        .collect();
    assert_eq!(omp_home_skipped, expected_omp_skipped);
}

#[test]
fn omp_without_a_stats_database_lists_no_stats_paths() {
    // OMP without stats.db (or stats.db as a directory): stats.db and its sidecars are not listed.
    let omp_no_stats = Fixture::new();
    std::fs::create_dir_all(omp_no_stats.home.join(".omp/stats.db")).expect("stats.db dir");
    let omp_no_stats_plan = plan_for(
        &omp_no_stats,
        Harness::Omp,
        ConfineRequest {
            unhide: vec!["~/.omp".into()],
            no_default_hides: true,
            ..ConfineRequest::default()
        },
    )
    .expect("OMP no stats plan");
    assert!(
        !omp_no_stats_plan
            .writable
            .iter()
            .any(|p| p.ends_with("stats.db"))
    );
    let omp_no_stats_skipped: Vec<PathBuf> = omp_no_stats_plan
        .skipped_paths()
        .iter()
        .filter(|path| path.starts_with(omp_no_stats.home.join(".omp")))
        .cloned()
        .collect();
    assert_eq!(omp_no_stats_skipped, Vec::<PathBuf>::new());
}

#[test]
fn agy_data_plan_adds_only_the_antigravity_directory() {
    // Agy: only antigravity-cli is added.
    let agy = Fixture::new();
    std::fs::create_dir_all(agy.home.join(".gemini/antigravity-cli")).expect("agy data");
    let agy_plan = plan_for(&agy, Harness::Agy, ConfineRequest::default()).expect("Agy plan");
    let mut expected_agy = vec![
        canon(&agy.cwd),
        canon(&agy.home.join(".gemini/antigravity-cli")),
    ];
    expected_agy.sort();
    assert_eq!(agy_plan.writable, expected_agy);
}

#[test]
fn generic_data_plan_opens_only_the_workspace() {
    // Generic and Codex open nothing as harness data.
    let generic = Fixture::new();
    let generic_plan =
        plan_for(&generic, Harness::Generic, ConfineRequest::default()).expect("Generic plan");
    assert_eq!(generic_plan.writable, vec![canon(&generic.cwd)]);
}

#[test]
fn codex_data_plan_opens_only_the_workspace_even_when_its_root_is_hidden() {
    // Codex opens nothing as harness data, even with its root hidden.
    let codex = Fixture::new();
    std::fs::create_dir_all(codex.home.join(".codex")).expect("codex root");
    let codex_plan = plan_for(
        &codex,
        Harness::Codex,
        ConfineRequest {
            hide: vec!["~/.codex".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("Codex plan");
    assert_eq!(codex_plan.writable, vec![canon(&codex.cwd)]);
}

#[test]
fn a_missing_claude_root_opens_only_the_workspace() {
    // Missing root and non-directory root do nothing for data mounts.
    let missing = Fixture::new();
    let missing_plan =
        plan_for(&missing, Harness::Claude, ConfineRequest::default()).expect("missing root plan");
    assert_eq!(missing_plan.writable, vec![canon(&missing.cwd)]);
}

#[test]
fn a_claude_root_that_is_a_file_opens_only_the_workspace() {
    let file_root = Fixture::new();
    std::fs::write(file_root.home.join(".claude"), "not a dir").expect("file root");
    let file_root_plan = plan_for(
        &file_root,
        Harness::Claude,
        ConfineRequest {
            unhide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("file root plan");
    assert_eq!(file_root_plan.writable, vec![canon(&file_root.cwd)]);
}

#[test]
fn a_missing_data_file_is_skipped_not_writable() {
    // Missing data file is recorded in skipped (not writable).
    let missing_file = Fixture::new();
    std::fs::create_dir_all(missing_file.home.join(".claude")).expect("claude root");
    let missing_file_plan = plan_for(
        &missing_file,
        Harness::Claude,
        ConfineRequest {
            unhide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
    )
    .expect("missing data file plan");
    assert!(
        missing_file_plan
            .skipped_paths()
            .contains(&missing_file.home.join(".claude/history.jsonl"))
    );
    assert!(
        !missing_file_plan
            .writable
            .contains(&missing_file.home.join(".claude/history.jsonl"))
    );
}
