use std::os::unix::fs::{PermissionsExt, symlink};

use a2amx::confine::{self, ConfineRequest};
use a2amx::harness::Harness;

use super::Fixture;

#[test]
fn prepare_refuses_a_data_link_into_the_state_dir_and_creates_nothing() {
    let fixture = Fixture::new();
    let omp_root = fixture.home.join(".omp");
    std::fs::create_dir_all(&omp_root).expect("omp root");
    symlink(&fixture.state, omp_root.join("agent")).expect("omp agent symlink to state");
    std::fs::write(fixture.state.join("messages.db"), "db").expect("seed messages.db");

    let error =
        confine::prepare_harness_data(&ConfineRequest::default(), Harness::Omp, &fixture.host())
            .expect_err("prepare_harness_data should refuse link into state dir");
    let state_canon = std::fs::canonicalize(&fixture.state).expect("state canonical");
    assert_eq!(
        error.to_string(),
        format!(
            "writable path {} overlaps the a2amx directory",
            state_canon.display()
        )
    );
    for child in [
        "sessions",
        "projects",
        "cache",
        "blobs",
        "messages.db-wal",
        "messages.db-shm",
    ] {
        assert!(
            !fixture.state.join(child).exists(),
            "state dir must not contain {child} after refusal"
        );
    }
}

#[test]
fn prepare_creates_missing_data_dirs_and_db_sidecars() {
    let fixture = Fixture::new();
    let agent = fixture.home.join(".omp").join("agent");
    std::fs::create_dir_all(&agent).expect("omp agent dir");
    std::fs::write(agent.join("a.db"), "agent").expect("seed a.db");

    confine::prepare_harness_data(&ConfineRequest::default(), Harness::Omp, &fixture.host())
        .expect("prepare_harness_data should succeed on fresh home");

    let sessions = agent.join("sessions");
    assert!(sessions.is_dir(), "agent/sessions should exist");
    let mode = std::fs::metadata(&sessions)
        .expect("sessions metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert!(agent.join("a.db-wal").is_file(), "a.db-wal should exist");
    assert!(agent.join("a.db-shm").is_file(), "a.db-shm should exist");
}

#[test]
fn prepare_creates_through_a_link_the_operator_opened() {
    let fixture = Fixture::new();
    let omp_root = fixture.home.join(".omp");
    std::fs::create_dir_all(&omp_root).expect("omp root");
    let target = fixture._root.path();
    symlink(target, omp_root.join("agent")).expect("omp agent symlink to temp root");

    let request = ConfineRequest {
        write: vec![target.to_string_lossy().into_owned()],
        ..ConfineRequest::default()
    };
    confine::prepare_harness_data(&request, Harness::Omp, &fixture.host())
        .expect("prepare_harness_data should allow operator-opened link");

    assert!(
        target.join("sessions").is_dir(),
        "sessions should be created inside opened target"
    );
}

#[test]
fn prepare_refuses_the_same_link_without_the_operator_write() {
    let fixture = Fixture::new();
    let omp_root = fixture.home.join(".omp");
    std::fs::create_dir_all(&omp_root).expect("omp root");
    let target = fixture._root.path();
    symlink(target, omp_root.join("agent")).expect("omp agent symlink to temp root");

    let error =
        confine::prepare_harness_data(&ConfineRequest::default(), Harness::Omp, &fixture.host())
            .expect_err("prepare_harness_data should refuse unopened link to $HOME ancestor");
    assert_eq!(error.to_string(), "writable path $HOME is not allowed");
    for child in ["sessions", "projects", "cache", "blobs"] {
        assert!(
            !target.join(child).exists(),
            "target must not contain {child} after refusal"
        );
    }
}

#[test]
fn prepare_refuses_a_claude_home_file_link_to_outside_home_and_creates_nothing() {
    let fixture = Fixture::new();
    let claude_root = fixture.home.join(".claude");
    std::fs::create_dir_all(&claude_root).expect("claude root");
    let outside = fixture.cwd.join("outside.json");
    std::fs::write(&outside, "{}").expect("outside file");
    let claude_json = fixture.home.join(".claude.json");
    symlink(&outside, &claude_json).expect("claude.json symlink");

    let error =
        confine::prepare_harness_data(&ConfineRequest::default(), Harness::Claude, &fixture.host())
            .expect_err("prepare_harness_data should refuse ~/.claude.json link outside home");
    let home_canon = std::fs::canonicalize(&fixture.home).expect("home canonical");
    let claude_json_in_home = home_canon.join(".claude.json");
    let outside_canon = std::fs::canonicalize(&outside).expect("outside canonical");
    assert_eq!(
        error.to_string(),
        format!(
            "harness data path {} resolves to {}, outside {}; remove the link, keep the data inside {}, or open it with write = [\"{}\"] if that is intended",
            claude_json_in_home.display(),
            outside_canon.display(),
            home_canon.display(),
            home_canon.display(),
            outside_canon.display(),
        )
    );
    for child in [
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
        assert!(
            !claude_root.join(child).exists(),
            "claude root must not contain {child} after refusal"
        );
    }
}
