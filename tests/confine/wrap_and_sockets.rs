use super::*;

#[test]
fn docker_grant_masks_the_runtime_directory_with_tmpfs() {
    let fixture = Fixture::new();
    let allowed = wrap_with_bwrap(
        &fixture,
        ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        &["true"],
    );
    assert!(
        allowed
            .windows(2)
            .any(|window| window == ["--tmpfs", fixture.runtime.to_string_lossy().as_ref()])
    );
}

#[test]
fn wrap_enables_user_ipc_and_pid_namespaces() {
    let fixture = Fixture::new();
    let wrapped = wrap_with_bwrap(&fixture, ConfineRequest::default(), &["true"]);
    for flag in ["--unshare-user", "--unshare-ipc", "--unshare-pid"] {
        assert!(wrapped.iter().any(|argument| argument == flag), "{flag}");
    }
}

#[test]
fn remount_ro_options_follow_all_mount_operations() {
    let fixture = Fixture::new();
    let hidden = fixture.cwd.join("hidden");
    std::fs::create_dir_all(&hidden).expect("hidden directory");
    let plan = confine::plan(
        &ConfineRequest {
            hide: vec![hidden.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    let wrapped = plan
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("wrap");
    let last_mount = wrapped
        .iter()
        .enumerate()
        .filter(|(_, argument)| {
            matches!(
                argument.as_str(),
                "--bind" | "--ro-bind" | "--tmpfs" | "--dev-bind" | "--proc" | "--dir"
            )
        })
        .map(|(index, _)| index)
        .max()
        .expect("mount operation");
    let remounts = wrapped
        .iter()
        .enumerate()
        .filter(|(_, argument)| argument.as_str() == "--remount-ro")
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    assert!(!remounts.is_empty());
    assert!(remounts.iter().all(|index| *index > last_mount));
}

#[test]
fn unhide_cannot_lift_container_socket_restriction() {
    let fixture = Fixture::new();
    let docker_socket = fixture.home.join(".docker/run/docker.sock");
    std::fs::create_dir_all(docker_socket.parent().expect("docker parent")).expect("docker dir");
    std::fs::write(&docker_socket, "socket placeholder").expect("docker socket fixture");
    let error = match confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.docker/run/docker.sock".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("container socket unhide must be refused"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("docker grant"));
    let wrong_grant = match confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.docker/run/docker.sock".into()],
            grants: vec!["podman".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("podman must not authorize a docker socket"),
        Err(error) => error,
    };
    assert!(
        wrong_grant
            .to_string()
            .contains("requires the docker grant")
    );
    let allowed = confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.docker/run/docker.sock".into()],
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("allow-docker switch");
    assert!(
        allowed
            .readonly
            .contains(&std::fs::canonicalize(&docker_socket).expect("socket canonical"))
    );
    let plan = confine::plan(
        &ConfineRequest {
            unhide: vec!["~/.docker".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("parent unhide");
    assert!(
        plan.hidden_paths()
            .contains(&std::fs::canonicalize(docker_socket).expect("socket canonical"))
    );
}
#[test]
fn unhide_guard_canonicalizes_symlinked_state_runtime_and_container_paths() {
    let fixture = Fixture::new();
    let state_link = fixture.cwd.join("state-link");
    let runtime_link = fixture.cwd.join("runtime-link");
    symlink(&fixture.state, &state_link).expect("state symlink");
    symlink(&fixture.runtime, &runtime_link).expect("runtime symlink");
    for link in [&state_link, &runtime_link] {
        assert!(
            confine::check_unhide_allowed(link, &fixture.state, &fixture.runtime, &fixture.home)
                .is_err(),
            "symlinked protected path must be refused: {}",
            link.display()
        );
    }

    let socket = fixture.home.join(".docker/run/docker.sock");
    std::fs::create_dir_all(socket.parent().expect("socket parent")).expect("socket directory");
    std::fs::write(&socket, "socket").expect("socket fixture");
    let socket_link = fixture.cwd.join("socket-link");
    symlink(&socket, &socket_link).expect("socket symlink");
    assert!(
        confine::plan(
            &ConfineRequest {
                unhide: vec![socket_link.to_string_lossy().into_owned()],
                ..ConfineRequest::default()
            },
            Harness::Generic,
            &fixture.cwd,
            &fixture.host()
        )
        .is_err(),
        "symlinked container socket must be refused"
    );

    let secret = fixture._root.path().join("secret");
    std::fs::write(&secret, "secret").expect("secret fixture");
    let secret_link = fixture.cwd.join("secret-link");
    symlink(&secret, &secret_link).expect("secret symlink");
    let plan = confine::plan(
        &ConfineRequest {
            unhide: vec![secret_link.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("symlinked secret unhide");
    let secret = std::fs::canonicalize(secret).expect("secret canonical");
    assert!(plan.readonly.contains(&secret));
    assert!(!plan.readonly.contains(&secret_link));
}

#[test]
fn writable_paths_override_exact_hides_but_not_container_sockets() {
    let fixture = Fixture::new();
    let ssh = std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh canonical");
    let plan = confine::plan(
        &ConfineRequest {
            write: vec!["~/.ssh".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("ssh write");
    assert!(plan.writable.contains(&ssh));
    assert!(!plan.hidden_paths().contains(&ssh));
    assert!(!plan.default_hidden.contains(&ssh));

    let socket = fixture.home.join(".docker/run/docker.sock");
    std::fs::create_dir_all(socket.parent().expect("socket parent")).expect("socket directory");
    std::fs::write(&socket, "socket placeholder").expect("socket fixture");
    let error = match confine::plan(
        &ConfineRequest {
            write: vec!["~/.docker/run/docker.sock".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("container socket write must be refused"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("docker grant"));
    let allowed = confine::plan(
        &ConfineRequest {
            write: vec!["~/.docker/run/docker.sock".into()],
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("container socket write allowed");
    assert!(
        allowed
            .writable
            .contains(&std::fs::canonicalize(socket).expect("socket canonical"))
    );
}

#[test]
fn container_socket_hides_are_bound_and_can_be_disabled() {
    let fixture = Fixture::new();
    let sockets = [
        fixture.home.join(".docker/run/docker.sock"),
        fixture.home.join(".docker/desktop/docker.sock"),
    ];
    for socket in &sockets {
        std::fs::create_dir_all(socket.parent().expect("socket parent")).expect("socket dir");
        std::fs::write(socket, "socket placeholder").expect("socket fixture");
    }
    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("container hide plan");
    for socket in &sockets {
        let socket = std::fs::canonicalize(socket).expect("socket canonical");
        assert!(plan.hidden_paths().contains(&socket));
    }
    let wrapped = plan
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("wrapped container plan");
    for socket in &sockets {
        let socket = std::fs::canonicalize(socket).expect("socket canonical");
        assert!(wrapped.windows(3).any(|window| {
            window
                == [
                    "--ro-bind",
                    fixture.empty.to_string_lossy().as_ref(),
                    socket.to_string_lossy().as_ref(),
                ]
        }));
    }
    let allowed = confine::plan(
        &ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("allow docker plan");
    for socket in &sockets {
        let socket = std::fs::canonicalize(socket).expect("socket canonical");
        assert!(!allowed.hidden_paths().contains(&socket));
    }
    let allowed_wrapped = allowed
        .with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("wrapped allow docker plan");
    for socket in &sockets {
        let socket = std::fs::canonicalize(socket).expect("socket canonical");
        assert!(
            !allowed_wrapped
                .iter()
                .any(|argument| argument == socket.to_string_lossy().as_ref())
        );
    }
}
