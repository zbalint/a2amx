use super::*;

#[test]
fn restricted_plan_unsets_the_docker_and_container_host_variables() {
    let fixture = Fixture::new();
    let restricted = plan_ok(&fixture, ConfineRequest::default(), "restricted plan");
    let restricted_wrapped = restricted
        .wrap(vec!["true".into()])
        .expect("restricted wrapper");
    assert!(argv_has(
        &restricted_wrapped,
        &["--unsetenv", "DOCKER_HOST"]
    ));
    assert!(argv_has(
        &restricted_wrapped,
        &["--unsetenv", "CONTAINER_HOST"]
    ));
}

#[test]
fn docker_grant_unhides_the_docker_socket_and_the_host_socket_path() {
    let fixture = Fixture::new();
    let docker_socket = fixture.home.join(".docker/run/docker.sock");
    std::fs::create_dir_all(docker_socket.parent().expect("docker parent")).expect("docker dir");
    std::fs::write(&docker_socket, "socket placeholder").expect("docker socket fixture");
    let docker = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        "docker plan",
    );
    let docker_socket = std::fs::canonicalize(docker_socket).expect("docker socket canonical");
    assert!(!docker.hidden_paths().contains(&docker_socket));
    let docker_host_socket = PathBuf::from("/run/docker.sock");
    assert!(!docker.hidden_paths().contains(&docker_host_socket));
    assert!(!docker.skipped_paths().contains(&docker_host_socket));
}

#[test]
fn docker_grant_keeps_the_podman_socket_hidden_or_skipped() {
    let fixture = Fixture::new();
    let docker = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        "docker plan",
    );
    let podman = PathBuf::from("/run/podman/podman.sock");
    let docker_host_socket = PathBuf::from("/run/docker.sock");
    let podman_canonical = std::fs::canonicalize(&podman).ok();
    let docker_canonical = std::fs::canonicalize(&docker_host_socket).ok();
    if let (Some(podman_target), Some(docker_target)) =
        (podman_canonical.as_ref(), docker_canonical.as_ref())
    {
        if podman_target == docker_target {
            assert!(!docker.hidden_paths().contains(podman_target));
            assert!(!docker.skipped_paths().contains(&podman));
        } else {
            assert!(
                docker.hidden_paths().contains(podman_target)
                    || docker.skipped_paths().contains(&podman),
                "podman socket must stay hidden or skipped"
            );
        }
    } else {
        let hidden_podman = podman_canonical
            .as_ref()
            .is_some_and(|target| docker.hidden_paths().contains(target));
        assert!(
            hidden_podman || docker.skipped_paths().contains(&podman),
            "podman socket must stay hidden or skipped"
        );
    }
}

#[test]
fn docker_grant_keeps_docker_variables_and_still_unsets_container_host() {
    let fixture = Fixture::new();
    let docker = plan_ok(
        &fixture,
        ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        "docker plan",
    );
    let docker_wrapped = docker.wrap(vec!["true".into()]).expect("docker wrapper");
    assert!(!argv_has(&docker_wrapped, &["--unsetenv", "DOCKER_HOST"]));
    assert!(!argv_has(
        &docker_wrapped,
        &["--unsetenv", "DOCKER_CONTEXT"]
    ));
    assert!(argv_has(&docker_wrapped, &["--unsetenv", "CONTAINER_HOST"]));
}
