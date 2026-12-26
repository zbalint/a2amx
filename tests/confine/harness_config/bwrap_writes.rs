use super::*;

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
