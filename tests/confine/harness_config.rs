use super::*;
use a2amx::confine::Plan;

const CLAUDE_DATA_DIRS: [&str; 13] = [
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
];

fn plan_as(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> Plan {
    confine::plan(request, harness, &fixture.cwd, &fixture.host())
        .unwrap_or_else(|error| panic!("confine plan for {request:?} failed: {error}"))
}

fn plan_failure(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> String {
    confine::plan(request, harness, &fixture.cwd, &fixture.host())
        .err()
        .expect("confine plan unexpectedly succeeded")
        .to_string()
}

fn plan_on_path(
    fixture: &Fixture,
    harness: Harness,
    request: &ConfineRequest,
    path: Option<OsString>,
) -> Plan {
    confine::plan_with_path(
        request,
        confine::PlanTarget {
            harness,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        path,
    )
    .unwrap_or_else(|error| panic!("confine plan with path for {request:?} failed: {error}"))
}

fn canonical_home(fixture: &Fixture, name: &str) -> PathBuf {
    std::fs::canonicalize(fixture.home.join(name)).expect("canonical home entry")
}

fn wrapped(plan: &Plan) -> Vec<String> {
    plan.wrap(vec!["true".into()]).expect("wrapped command")
}

fn bind_position(argv: &[String], flag: &str, path: &Path) -> Option<usize> {
    let text = path.to_string_lossy();
    argv.windows(3)
        .position(|window| window[0] == flag && window[1] == text && window[2] == text)
}

fn tmpfs_position(argv: &[String], path: &Path) -> Option<usize> {
    let text = path.to_string_lossy();
    argv.windows(2)
        .position(|window| window[0] == "--tmpfs" && window[1] == text)
}

struct WriteProbe {
    dir: TempDir,
    claude_root: PathBuf,
    credentials: PathBuf,
    settings: PathBuf,
    cwd: PathBuf,
    host: Host,
    bwrap: PathBuf,
    what: String,
}

impl WriteProbe {
    fn new(data_dirs: &[&str], what: &str) -> anyhow::Result<Option<Self>> {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))?;
        let home = dir.path().join("home");
        let state = dir.path().join("state");
        let runtime = dir.path().join("runtime");
        let cwd = dir.path().join("workspace");
        let claude_root = home.join(".claude");
        let credentials = claude_root.join(".credentials.json");
        let settings = claude_root.join("settings.json");
        for path in [&home, &state, &runtime, &cwd, &claude_root] {
            std::fs::create_dir_all(path)?;
        }
        for name in data_dirs {
            std::fs::create_dir_all(claude_root.join(name))?;
        }
        std::fs::write(&credentials, "old")?;
        std::fs::write(&settings, "settings")?;
        let layout = a2amx::layout::Layout::new(state);
        layout.ensure()?;
        std::fs::write(layout.confine_empty(), [])?;
        confine::ensure_data_dirs(Harness::Claude, &home)?;
        let host = Host {
            home,
            layout,
            runtime_dir: runtime,
        };
        let bwrap = match confine::resolve_bwrap(None) {
            Ok(path) => path,
            Err(error) if !require_bwrap() => {
                eprintln!("skipping {what}: {error:#}");
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        Ok(Some(Self {
            dir,
            claude_root,
            credentials,
            settings,
            cwd,
            host,
            bwrap,
            what: what.to_owned(),
        }))
    }

    fn run(&self, plan: Plan, script: &str) -> anyhow::Result<Option<i32>> {
        let argv = plan.with_bwrap(self.bwrap.clone()).wrap(vec![
            "sh".into(),
            "-c".into(),
            script.into(),
        ])?;
        let status = Command::new(&argv[0])
            .args(&argv[1..])
            .status()
            .with_context(|| format!("run real bubblewrap {}", self.what))?;
        Ok(status.code())
    }
}

fn grant_plan_with_nested_inputs(fixture: &Fixture) -> (Plan, PathBuf, PathBuf) {
    populate_claude_overlay(fixture, true);
    let claude_root = canonical_home(fixture, ".claude");
    std::fs::create_dir_all(claude_root.join("ide")).expect("Claude IDE directory");
    let path_dir = claude_root.join("local/bin");
    std::fs::create_dir_all(&path_dir).expect("PATH directory");
    let path_var = OsString::from(format!("{}:/usr/bin", path_dir.display()));
    let plan = plan_on_path(
        fixture,
        Harness::Claude,
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            unhide: vec!["~/.claude/settings.json".into()],
            ..ConfineRequest::default()
        },
        Some(path_var),
    );
    let path_dir = std::fs::canonicalize(path_dir).expect("PATH canonical");
    (plan, claude_root, path_dir)
}

#[test]
fn harness_config_default_replaces_data_overlays() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_root = canonical_home(&claude, ".claude");
    let claude_plan = plan_as(&claude, Harness::Claude, &ConfineRequest::default());
    assert!(claude_plan.writable.contains(&claude_root));
    assert!(claude_plan.overlay_parents().is_empty());
    let argv = wrapped(&claude_plan);
    assert!(bind_position(&argv, "--bind", &claude_root).is_some());

    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let omp_root = canonical_home(&omp, ".omp");
    let omp_plan = plan_as(&omp, Harness::Omp, &ConfineRequest::default());
    assert!(omp_plan.writable.contains(&omp_root));
    assert!(omp_plan.overlay_parents().is_empty());
}

#[test]
fn overlay_is_not_planned_over_a_hidden_written_or_unhidden_parent() {
    let fixture = Fixture::new();
    populate_claude_overlay(&fixture, true);
    let parent = canonical_home(&fixture, ".claude");
    for (request, operation) in [
        (
            ConfineRequest {
                hide: vec!["~/.claude".into()],
                ..ConfineRequest::default()
            },
            "--tmpfs",
        ),
        (
            ConfineRequest {
                write: vec!["~/.claude".into()],
                ..ConfineRequest::default()
            },
            "--bind",
        ),
        (
            ConfineRequest {
                unhide: vec!["~/.claude".into()],
                ..ConfineRequest::default()
            },
            "--ro-bind",
        ),
    ] {
        let plan = plan_as(&fixture, Harness::Claude, &request);
        assert!(!plan.overlay_parents().contains(&parent));
        let argv = wrapped(&plan);
        let retained = if operation == "--tmpfs" {
            tmpfs_position(&argv, &parent).is_some()
        } else {
            bind_position(&argv, operation, &parent).is_some()
        };
        assert!(retained, "operator mount was lost: {request:?}");
    }

    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let omp_root = canonical_home(&omp, ".omp");
    let plan = plan_as(
        &omp,
        Harness::Omp,
        &ConfineRequest {
            hide: vec!["~/.omp".into()],
            ..ConfineRequest::default()
        },
    );
    assert!(!plan.overlay_parents().contains(&omp_root));
    let argv = wrapped(&plan);
    assert!(tmpfs_position(&argv, &omp_root).is_some());
}

#[test]
fn harness_config_default_saves_missing_data_files() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, false);
    let plan = plan_as(&claude, Harness::Claude, &ConfineRequest::default());
    assert!(plan.unsaved_files().is_empty());
    assert!(plan.overlay_parents().is_empty());

    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let plan = plan_as(&omp, Harness::Omp, &ConfineRequest::default());
    assert!(plan.unsaved_files().is_empty());
    assert!(plan.overlay_parents().is_empty());
}

#[test]
fn without_overlays_keeps_the_default_harness_root_bind() {
    let fixture = Fixture::new();
    populate_claude_overlay(&fixture, true);
    let plan = plan_as(&fixture, Harness::Claude, &ConfineRequest::default());
    let without = plan.without_overlays("x");
    assert!(without.overlay_parents().is_empty());
    assert!(
        without
            .writable
            .contains(&canonical_home(&fixture, ".claude"))
    );
    assert!(
        confine::notice(&without).contains("harness login cannot be renewed in this session: x")
    );
}

#[test]
fn harness_data_files_are_saved_through_default_root() -> anyhow::Result<()> {
    let Some(probe) = WriteProbe::new(&["plugins"], "overlay write test")? else {
        return Ok(());
    };
    let hooks_target = probe.dir.path().join("external-hooks");
    std::fs::create_dir_all(&hooks_target)?;
    std::os::unix::fs::symlink(&hooks_target, probe.claude_root.join("hooks"))?;
    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Claude,
        &probe.cwd,
        &probe.host,
    )?;
    let script = format!(
        "set -u; credentials='{}'; root='{}'; settings='{}'; tmp=\"$credentials.tmp.1\"; \
         printf renewed > \"$tmp\"; mv \"$tmp\" \"$credentials\"; \
         printf new > \"$root/new-file\"; printf changed > \"$settings\"",
        probe.credentials.display(),
        probe.claude_root.display(),
        probe.settings.display()
    );
    let code = probe.run(plan, &script)?;
    assert_eq!(code, Some(0));
    assert_eq!(std::fs::read_to_string(&probe.credentials)?, "renewed");
    assert!(probe.dir.path().join("home/.claude/new-file").exists());
    assert!(
        !probe
            .dir
            .path()
            .join("home/.claude/.credentials.json.tmp.1")
            .exists()
    );
    assert_eq!(std::fs::read_to_string(&probe.settings)?, "changed");
    Ok(())
}

#[test]
fn harness_config_grant_binds_the_claude_root_before_nested_mounts() {
    let fixture = Fixture::new();
    let (plan, claude_root, path_dir) = grant_plan_with_nested_inputs(&fixture);
    assert!(plan.writable.contains(&claude_root));
    assert!(plan.overlay_parents().is_empty());
    let argv = wrapped(&plan);
    let root_index =
        bind_position(&argv, "--bind", &claude_root).expect("Claude root writable bind");
    assert!(plan.protected.contains(&path_dir));
    let path_dir_index =
        bind_position(&argv, "--ro-bind", &path_dir).expect("nested 3bo protected launch input");
    assert!(root_index < path_dir_index);
    let ide_index = tmpfs_position(&argv, &claude_root.join("ide")).expect("Claude IDE hide");
    assert!(root_index < ide_index);
    let settings_index = bind_position(&argv, "--ro-bind", &claude_root.join("settings.json"))
        .expect("Claude read-only settings bind");
    assert!(root_index < settings_index);
}

#[test]
fn harness_config_grant_leaves_claude_data_paths_to_the_root_bind() {
    let fixture = Fixture::new();
    let (plan, claude_root, _) = grant_plan_with_nested_inputs(&fixture);
    let argv = wrapped(&plan);
    for path in [
        claude_root.join("projects"),
        claude_root.join("history.jsonl"),
        claude_root.join(".credentials.json"),
    ] {
        assert!(
            !argv
                .iter()
                .any(|argument| argument == path.to_string_lossy().as_ref()),
            "harness data path must be covered by the root bind: {}",
            path.display()
        );
    }
    assert!(confine::notice(&plan).contains(&format!(
        "{}: harness config, writable and persistent (grant harness-config).",
        claude_root.display()
    )));
}

#[test]
fn plain_claude_plan_notes_the_default_harness_config_root() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_root = canonical_home(&claude, ".claude");
    let plain = plan_as(&claude, Harness::Claude, &ConfineRequest::default());
    assert!(confine::notice(&plain).contains("harness config, writable and persistent"));
    assert!(plain.writable.contains(&claude_root));
    assert!(plain.overlay_parents().is_empty());
}

#[test]
fn omp_harness_config_grant_opens_the_own_directory() {
    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let omp_root = canonical_home(&omp, ".omp");
    let omp_plan = plan_as(
        &omp,
        Harness::Omp,
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            ..ConfineRequest::default()
        },
    );
    assert!(omp_plan.writable.contains(&omp_root));
    assert!(confine::notice(&omp_plan).contains(&format!(
        "{}: harness config, writable and persistent (grant harness-config).",
        omp_root.display()
    )));
    assert!(omp_plan.overlay_parents().is_empty());
    let argv = wrapped(&omp_plan);
    assert!(bind_position(&argv, "--bind", &omp_root).is_some());
    for path in [
        omp_root.join("agent/a.db"),
        omp_root.join("stats.db"),
        omp_root.join("config.yml"),
    ] {
        assert!(
            !argv
                .iter()
                .any(|argument| argument == path.to_string_lossy().as_ref()),
            "OMP harness data path must be covered by the root bind: {}",
            path.display()
        );
    }
    assert!(
        !argv
            .iter()
            .any(|argument| { argument == omp_root.join("agent").to_string_lossy().as_ref() })
    );
}

#[test]
fn harness_config_is_default_for_claude() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_root = canonical_home(&claude, ".claude");
    let implicit = plan_on_path(&claude, Harness::Claude, &ConfineRequest::default(), None);
    assert!(implicit.writable.contains(&claude_root));
    assert!(implicit.grants.is_empty());
    assert!(confine::notice(&implicit).contains(&format!(
        "{}: harness config, writable and persistent (default for this harness).",
        claude_root.display()
    )));

    let opt_out = plan_as(&claude, Harness::Claude, &ConfineRequest::default());
    assert!(opt_out.writable.contains(&claude_root));
}

#[test]
fn harness_config_stays_writable_for_claude_without_default_hides() {
    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    let claude_root = canonical_home(&claude, ".claude");
    let ide = claude_root.join("ide");
    std::fs::create_dir_all(&ide).expect("Claude IDE directory");
    let no_default_hides = plan_on_path(
        &claude,
        Harness::Claude,
        &ConfineRequest {
            no_default_hides: true,
            ..ConfineRequest::default()
        },
        None,
    );
    assert!(no_default_hides.writable.contains(&claude_root));
    assert!(!no_default_hides.hidden_paths().contains(&ide));
}

#[test]
fn harness_config_is_default_for_omp() {
    let omp = Fixture::new();
    populate_omp_overlay(&omp);
    let omp_root = canonical_home(&omp, ".omp");
    let omp_plan = plan_on_path(&omp, Harness::Omp, &ConfineRequest::default(), None);
    assert!(omp_plan.writable.contains(&omp_root));
    assert!(omp_plan.grants.is_empty());
    assert!(confine::notice(&omp_plan).contains(&format!(
        "{}: harness config, writable and persistent (default for this harness).",
        omp_root.display()
    )));
}

#[test]
fn generic_default_plan_succeeds() {
    let generic = Fixture::new();
    let _ = plan_on_path(&generic, Harness::Generic, &ConfineRequest::default(), None);
}

#[test]
fn operator_harness_root_hide_or_unhide_skips_implicit_grant() {
    let fixture = Fixture::new();
    populate_claude_overlay(&fixture, true);
    let root = canonical_home(&fixture, ".claude");
    for (field, entry) in [("hide", "~/.claude"), ("unhide", "~/.claude")] {
        let request = if field == "hide" {
            ConfineRequest {
                hide: vec![entry.into()],
                ..ConfineRequest::default()
            }
        } else {
            ConfineRequest {
                unhide: vec![entry.into()],
                ..ConfineRequest::default()
            }
        };
        let plan = plan_as(&fixture, Harness::Claude, &request);
        assert!(!plan.writable.contains(&root));
        assert!(plan.grants.is_empty());
        assert!(plan.unresolved.iter().any(|item| {
            item.option == "harness-config"
                && item.path == root
                && item.reason == "operator hide or unhide of the harness root"
        }));
        let notice = confine::notice(&plan);
        assert!(!notice.contains("harness config"));
        assert!(!notice.contains("unresolved"));
    }
}

#[test]
fn harness_config_grant_refuses_generic_hide_and_unhide() {
    let generic = Fixture::new();
    let error = plan_failure(
        &generic,
        Harness::Generic,
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            ..ConfineRequest::default()
        },
    );
    assert_eq!(
        error,
        "confinement grant \"harness-config\" needs a Claude, OMP, Codex, or Agy session"
    );

    let claude = Fixture::new();
    populate_claude_overlay(&claude, true);
    for (operation, expected) in [
        (
            ConfineRequest {
                grants: vec!["harness-config".into()],
                hide: vec!["~/.claude".into()],
                ..ConfineRequest::default()
            },
            "confinement grant \"harness-config\" conflicts with the hide of",
        ),
        (
            ConfineRequest {
                grants: vec!["harness-config".into()],
                unhide: vec!["~/.claude".into()],
                ..ConfineRequest::default()
            },
            "confinement grant \"harness-config\" conflicts with the unhide of",
        ),
    ] {
        let error = plan_failure(&claude, Harness::Claude, &operation);
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn harness_config_grant_persists_regular_writes() -> anyhow::Result<()> {
    let Some(probe) = WriteProbe::new(&CLAUDE_DATA_DIRS, "harness-config write test")? else {
        return Ok(());
    };
    let plain = confine::plan(
        &ConfineRequest::default(),
        Harness::Claude,
        &probe.cwd,
        &probe.host,
    )?;
    let granted = confine::plan(
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            ..ConfineRequest::default()
        },
        Harness::Claude,
        &probe.cwd,
        &probe.host,
    )?;
    let script = format!(
        "set -u; settings='{}'; credentials='{}'; tmp=\"$credentials.tmp.1\"; \
         printf changed > \"$settings\"; printf renewed > \"$tmp\"; mv \"$tmp\" \"$credentials\"",
        probe.settings.display(),
        probe.credentials.display()
    );
    let code = probe.run(granted, &script)?;
    assert_eq!(code, Some(0));
    assert_eq!(std::fs::read_to_string(&probe.settings)?, "changed");
    assert_eq!(std::fs::read_to_string(&probe.credentials)?, "renewed");
    assert!(
        !probe
            .credentials
            .with_file_name(".credentials.json.tmp.1")
            .exists()
    );

    std::fs::write(&probe.settings, "settings")?;
    let script = format!(
        "if printf changed > '{}'; then exit 1; else exit 0; fi",
        probe.settings.display()
    );
    let code = probe.run(plain, &script)?;
    assert_eq!(code, Some(1));
    assert_eq!(std::fs::read_to_string(&probe.settings)?, "changed");
    Ok(())
}

#[test]
fn harness_config_effective_grants_cover_all_harnesses_and_missing_root() {
    for harness in [Harness::Claude, Harness::Omp, Harness::Codex] {
        let fixture = Fixture::new();
        let plan = plan_as(&fixture, harness, &ConfineRequest::default());
        assert!(plan.grants.is_empty());
        assert_eq!(plan.effective_grants, vec!["harness-config"]);
    }
    for harness in [Harness::Generic, Harness::Agy] {
        let fixture = Fixture::new();
        let plan = plan_as(&fixture, harness, &ConfineRequest::default());
        assert!(plan.effective_grants.is_empty());
    }
}

#[test]
fn codex_harness_config_checks_codex_root_not_claude() {
    let fixture = Fixture::new();
    let claude_root = fixture.home.join(".claude");
    let codex_root = fixture.home.join(".codex");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    std::fs::create_dir_all(&codex_root).expect("codex root");
    let codex_canon = std::fs::canonicalize(&codex_root).expect("codex canon");

    let claude_hidden = plan_as(
        &fixture,
        Harness::Codex,
        &ConfineRequest {
            hide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
    );
    assert_eq!(claude_hidden.effective_grants, vec!["harness-config"]);
    assert!(claude_hidden.unresolved.is_empty());

    let codex_hidden = plan_as(
        &fixture,
        Harness::Codex,
        &ConfineRequest {
            hide: vec!["~/.codex".into()],
            ..ConfineRequest::default()
        },
    );
    assert!(codex_hidden.effective_grants.is_empty());
    assert_eq!(codex_hidden.unresolved.len(), 1);
    assert_eq!(codex_hidden.unresolved[0].option, "harness-config");
    assert_eq!(codex_hidden.unresolved[0].path, codex_canon);
    assert_eq!(
        codex_hidden.unresolved[0].reason,
        "operator hide or unhide of the harness root"
    );
}

#[test]
fn harness_config_hide_conflict_precedes_unhide_conflict() {
    let fixture = Fixture::new();
    let claude_root = fixture.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let claude_canon = std::fs::canonicalize(&claude_root).expect("claude canon");
    let err = confine::plan_with_path(
        &ConfineRequest {
            grants: vec!["harness-config".into()],
            hide: vec!["~/.claude".into()],
            ..ConfineRequest::default()
        },
        confine::PlanTarget {
            harness: Harness::Claude,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        Some(claude_canon.as_os_str().to_os_string()),
    )
    .err()
    .expect("harness-config hide + PATH unhide must fail")
    .to_string();
    assert_eq!(
        err,
        format!(
            "confinement grant \"harness-config\" conflicts with the hide of {}",
            claude_canon.display()
        )
    );
}
