use a2amx::grant;

fn sample_rows() -> [grant::Grant; 2] {
    [
        grant::Grant {
            name: "ssh",
            exposes: "keys",
            escape: Some("remote hosts"),
            team_default_ok: true,
            sockets: &[],
            env: &[],
            own_config: false,
            unhides: &[],
            detect: &[],
            create: &[],
            stand_ins: &[],
        },
        grant::Grant {
            name: "cargo",
            exposes: "toolchain",
            escape: None,
            team_default_ok: true,
            sockets: &[],
            env: &[],
            own_config: false,
            unhides: &[],
            detect: &[],
            create: &[],
            stand_ins: &[],
        },
    ]
}

#[test]
fn consent_lines_include_exposure_and_escape_details() {
    let rows = sample_rows();
    let lines = grant::consent_lines(
        &[
            a2amx::wire::GrantReason {
                grant: "ssh".to_owned(),
                reason: "git remote uses ssh".to_owned(),
            },
            a2amx::wire::GrantReason {
                grant: "unknown".to_owned(),
                reason: "unlisted reason".to_owned(),
            },
        ],
        &rows,
    );
    assert_eq!(
        lines,
        "ssh: git remote uses ssh (keys)\n  can escape: remote hosts\nunknown: unlisted reason\n"
    );
}

#[test]
fn consent_question_names_the_project() {
    assert_eq!(
        grant::consent_question(std::path::Path::new("/w/p")),
        "Accept these for auto mode in this project (/w/p)? [y/N] "
    );
}

#[test]
fn escape_notice_names_session_grant_and_escape_text() {
    let rows = sample_rows();
    assert_eq!(
        grant::escape_notice(
            "worker",
            &["ssh".to_owned(), "cargo".to_owned(), "unknown".to_owned()],
            &rows,
        ),
        vec!["session worker: grant ssh can escape: remote hosts"]
    );
    assert!(grant::escape_notice("worker", &["cargo".to_owned()], &rows).is_empty());
}

#[test]
fn container_runtime_grants_carry_an_escape_text() {
    let runtime_grants = ["docker", "podman", "containerd", "crio", "lxd"];
    for name in runtime_grants {
        let row = grant::lookup(name).expect("container runtime grant");
        assert!(
            row.escape.is_some_and(|escape| !escape.is_empty()),
            "{name} has no escape text"
        );
    }
    for row in grant::all() {
        if !runtime_grants.contains(&row.name) {
            assert!(
                row.escape.is_none(),
                "{} unexpectedly carries escape text",
                row.name
            );
        }
    }
}

#[test]
fn escape_notice_renders_for_a_real_container_grant() {
    let notices = grant::escape_notice("worker", &["docker".to_owned()], grant::all());
    assert_eq!(notices.len(), 1);
    assert!(notices[0].starts_with("session worker: grant docker can escape: "));
}
