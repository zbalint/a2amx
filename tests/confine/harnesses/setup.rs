use super::*;

fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .expect("link metadata")
        .file_type()
        .is_symlink()
}

fn assert_symlink_with_mode(link: &Path, target: &Path, mode: u32) {
    assert!(is_symlink(link));
    assert_eq!(mode_of(target), mode);
}

fn assert_no_data_dir_under_parent_mode(mode: u32) {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("gemini");
    std::fs::set_permissions(&gemini, std::fs::Permissions::from_mode(mode)).expect("chmod gemini");

    let result = confine::ensure_data_dirs(Harness::Agy, &fixture.home);
    std::fs::set_permissions(&gemini, std::fs::Permissions::from_mode(0o755))
        .expect("restore 0755 gemini");

    assert!(result.is_err());
    assert!(!gemini.join("antigravity-cli").exists());
}

#[test]
fn ensure_data_dirs_creates_agy_data_only_when_root_exists() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("Gemini root");
    confine::ensure_data_dirs(Harness::Agy, &fixture.home).expect("Agy data dirs");
    let antigravity = gemini.join("antigravity-cli");
    assert!(antigravity.is_dir());
    assert_eq!(mode_of(&antigravity), 0o700);

    let absent = Fixture::new();
    confine::ensure_data_dirs(Harness::Agy, &absent.home).expect("absent Gemini root");
    assert!(!absent.home.join(".gemini/antigravity-cli").exists());
}

#[test]
fn omp_sidecars_cover_existing_agent_and_stats_databases_only() {
    let root = tempfile::tempdir().expect("sidecar tempdir");
    let home = root.path().join("home");
    let omp = home.join(".omp");
    let agent = omp.join("agent");
    std::fs::create_dir_all(&agent).expect("agent directory");
    let agent_db = agent.join("a.db");
    let stats_db = omp.join("stats.db");
    std::fs::write(&agent_db, "agent").expect("agent database");
    std::fs::write(&stats_db, "stats").expect("stats database");
    std::fs::write(agent.join("sidecar.db-wal"), "wal").expect("existing sidecar");

    confine::ensure_data_files(Harness::Omp, &home).expect("omp sidecars");
    for database in [&agent_db, &stats_db] {
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{}", database.display(), suffix));
            assert!(sidecar.is_file(), "missing sidecar: {sidecar:?}");
            assert_eq!(mode_of(&sidecar), 0o600);
        }
    }
    assert!(!agent.join("sidecar.db-wal-wal").exists());
}

#[test]
fn claude_and_generic_get_no_omp_sidecars() {
    let root = tempfile::tempdir().expect("sidecar tempdir");
    let claude_home = root.path().join("claude-home");
    std::fs::create_dir_all(claude_home.join(".claude")).expect("claude home");
    std::fs::create_dir_all(claude_home.join(".omp/agent")).expect("claude omp agent");
    std::fs::write(claude_home.join(".omp/agent/a.db"), "agent").expect("claude omp db");
    confine::ensure_data_files(Harness::Claude, &claude_home).expect("claude files");
    assert!(!claude_home.join(".omp/agent/a.db-wal").exists());
    assert!(!claude_home.join(".omp/agent/a.db-shm").exists());
    let generic_home = root.path().join("generic-home");
    std::fs::create_dir_all(generic_home.join(".omp/agent")).expect("generic omp agent");
    std::fs::write(generic_home.join(".omp/agent/a.db"), "agent").expect("generic omp db");
    confine::ensure_data_files(Harness::Generic, &generic_home).expect("generic files");
    assert!(!generic_home.join(".omp/agent/a.db-wal").exists());
    assert!(!generic_home.join(".omp/agent/a.db-shm").exists());
}

#[test]
fn an_existing_data_dir_keeps_its_mode() {
    // ensure_data_dirs: existing dir with 0755 keeps 0755; data path as file is refused with exact text.
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("gemini");
    let agy_dir = gemini.join("antigravity-cli");
    std::fs::create_dir_all(&agy_dir).expect("agy dir");
    std::fs::set_permissions(&agy_dir, std::fs::Permissions::from_mode(0o755)).expect("chmod 0755");
    confine::ensure_data_dirs(Harness::Agy, &fixture.home).expect("existing dir");
    assert_eq!(mode_of(&agy_dir), 0o755);
}

#[test]
fn a_data_path_that_is_a_file_is_refused() {
    let file_err = Fixture::new();
    let gemini_file = file_err.home.join(".gemini");
    std::fs::create_dir_all(&gemini_file).expect("gemini");
    let agy_file = gemini_file.join("antigravity-cli");
    std::fs::write(&agy_file, "not a dir").expect("file");
    let error =
        confine::ensure_data_dirs(Harness::Agy, &file_err.home).expect_err("data path is a file");
    assert_eq!(
        error.to_string(),
        format!(
            "harness data path is not a directory: {}",
            agy_file.display()
        )
    );
}

#[test]
fn an_existing_sidecar_keeps_its_mode_and_a_db_directory_gets_none() {
    // ensure_data_files: keeps existing sidecar mode 0644, and skips a .db directory.
    let omp = Fixture::new();
    let agent = omp.home.join(".omp/agent");
    std::fs::create_dir_all(&agent).expect("agent");
    let db = agent.join("a.db");
    std::fs::write(&db, "db").expect("db");
    let wal = agent.join("a.db-wal");
    std::fs::write(&wal, "wal").expect("wal");
    std::fs::set_permissions(&wal, std::fs::Permissions::from_mode(0o644)).expect("chmod 0644");
    std::fs::create_dir_all(agent.join("dir.db")).expect("dir.db");
    confine::ensure_data_files(Harness::Omp, &omp.home).expect("ensure_data_files");
    assert_eq!(mode_of(&wal), 0o644);
    assert!(!agent.join("dir.db-wal").exists());
    assert!(!agent.join("a.db-wal-wal").exists());
    assert!(!agent.join("a.db-wal-shm").exists());
}

#[test]
fn existing_data_dir_symlinked_elsewhere_keeps_its_target_mode() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("gemini");
    let target = fixture.home.join("outside-agy");
    std::fs::create_dir_all(&target).expect("outside target");
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))
        .expect("chmod 0755 target");
    let agy_dir = gemini.join("antigravity-cli");
    symlink(&target, &agy_dir).expect("agy symlink");

    confine::ensure_data_dirs(Harness::Agy, &fixture.home).expect("ensure_data_dirs");
    assert_symlink_with_mode(&agy_dir, &target, 0o755);
}

#[test]
fn dangling_data_dir_symlink_is_left_for_the_plan() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("gemini");
    let target = fixture.home.join("missing-agy-target");
    let agy_dir = gemini.join("antigravity-cli");
    symlink(&target, &agy_dir).expect("dangling agy symlink");

    confine::ensure_data_dirs(Harness::Agy, &fixture.home).expect("ensure_data_dirs");
    assert!(is_symlink(&agy_dir));
    assert!(std::fs::symlink_metadata(&target).is_err());
}

#[test]
fn missing_data_dir_is_created_private_with_default_parents() {
    let fixture = Fixture::new();
    let omp = fixture.home.join(".omp");
    std::fs::create_dir_all(&omp).expect("omp");
    let agent = omp.join("agent");
    assert!(!agent.exists());

    confine::ensure_data_dirs(Harness::Omp, &fixture.home).expect("ensure_data_dirs");
    assert!(agent.is_dir());
    let sessions = agent.join("sessions");
    assert!(sessions.is_dir());
    assert_eq!(mode_of(&sessions), 0o700);
}

#[test]
fn sidecar_symlinked_to_a_file_keeps_that_files_mode() {
    let fixture = Fixture::new();
    let agent = fixture.home.join(".omp/agent");
    std::fs::create_dir_all(&agent).expect("agent");
    std::fs::write(agent.join("a.db"), "db").expect("db");
    let target = fixture.home.join("outside-wal");
    std::fs::write(&target, "wal").expect("outside wal");
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644))
        .expect("chmod 0644 target");
    let wal = agent.join("a.db-wal");
    symlink(&target, &wal).expect("wal symlink");

    confine::ensure_data_files(Harness::Omp, &fixture.home).expect("ensure_data_files");
    assert_symlink_with_mode(&wal, &target, 0o644);
}

#[test]
fn dangling_sidecar_symlink_still_fails_the_launch() {
    let fixture = Fixture::new();
    let agent = fixture.home.join(".omp/agent");
    std::fs::create_dir_all(&agent).expect("agent");
    std::fs::write(agent.join("a.db"), "db").expect("db");
    let target = fixture.home.join("missing-wal-target");
    let wal = agent.join("a.db-wal");
    symlink(&target, &wal).expect("dangling wal symlink");

    let error =
        confine::ensure_data_files(Harness::Omp, &fixture.home).expect_err("dangling sidecar");
    assert_eq!(
        error
            .downcast_ref::<std::io::Error>()
            .map(std::io::Error::kind),
        Some(std::io::ErrorKind::AlreadyExists)
    );
    assert!(std::fs::symlink_metadata(&target).is_err());
}

#[test]
fn data_dir_symlink_loop_still_fails() {
    let fixture = Fixture::new();
    let gemini = fixture.home.join(".gemini");
    std::fs::create_dir_all(&gemini).expect("gemini");
    let agy_dir = gemini.join("antigravity-cli");
    symlink(&agy_dir, &agy_dir).expect("self-looping symlink");

    assert!(confine::ensure_data_dirs(Harness::Agy, &fixture.home).is_err());
}

#[test]
fn unsearchable_parent_fails_the_launch_with_the_metadata_error() {
    assert_no_data_dir_under_parent_mode(0o000);
}

#[test]
fn read_only_parent_fails_the_launch_with_the_create_error() {
    assert_no_data_dir_under_parent_mode(0o500);
}
