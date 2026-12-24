use super::grants_links_and_env::CREDENTIAL_ENV;
use super::*;

fn unsets(argv: &[String], name: &str) -> bool {
    argv.windows(2).any(|window| window == ["--unsetenv", name])
}

#[test]
fn wrap_unsets_base_and_container_environment() {
    let fixture = Fixture::new();
    let restricted = wrap_with_bwrap(&fixture, ConfineRequest::default(), &["sh", "-c", "true"]);
    for name in [
        "DBUS_SESSION_BUS_ADDRESS",
        "SSH_AUTH_SOCK",
        "GPG_AGENT_INFO",
        "WSL_INTEROP",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "DOCKER_HOST",
        "DOCKER_CONTEXT",
        "CONTAINER_HOST",
        "CONTAINER_CONNECTION",
        "CONTAINERD_ADDRESS",
        "BUILDKIT_HOST",
        "LIBVIRT_DEFAULT_URI",
    ] {
        assert!(unsets(&restricted, name));
    }
}

#[test]
fn docker_grant_keeps_docker_host_and_context_and_unsets_the_other_container_names() {
    let fixture = Fixture::new();
    let allowed = wrap_with_bwrap(
        &fixture,
        ConfineRequest {
            grants: vec!["docker".into()],
            ..ConfineRequest::default()
        },
        &["true"],
    );
    assert!(!unsets(&allowed, "DOCKER_HOST"));
    assert!(!unsets(&allowed, "DOCKER_CONTEXT"));
    for name in [
        "CONTAINER_HOST",
        "CONTAINER_CONNECTION",
        "CONTAINERD_ADDRESS",
        "BUILDKIT_HOST",
        "LIBVIRT_DEFAULT_URI",
    ] {
        assert!(unsets(&allowed, name));
    }
}

#[test]
fn wrap_unsets_every_credential_environment_variable_by_default() {
    let fixture = Fixture::new();
    let wrapped = wrap_with_bwrap(&fixture, ConfineRequest::default(), &["true"]);
    for name in CREDENTIAL_ENV {
        assert!(
            unsets(&wrapped, name),
            "missing credential environment variable {name}"
        );
    }
    for name in [
        "ANTHROPIC_API_KEY",
        "A2AMX_TOKEN",
        "A2AMX_ADDR",
        "OPENAI_API_KEY",
    ] {
        assert!(
            !unsets(&wrapped, name),
            "harness environment variable {name} was unset"
        );
    }
}

#[test]
fn wrap_keeps_requested_credentials_and_never_unsets_harness_environment() {
    let fixture = Fixture::new();
    let kept = wrap_with_bwrap(
        &fixture,
        ConfineRequest {
            keep_env: vec!["GITHUB_TOKEN".into()],
            ..ConfineRequest::default()
        },
        &["true"],
    );
    for name in CREDENTIAL_ENV
        .into_iter()
        .filter(|name| *name != "GITHUB_TOKEN")
    {
        assert!(
            unsets(&kept, name),
            "missing unset for non-kept credential {name}"
        );
    }
    assert!(!unsets(&kept, "GITHUB_TOKEN"));
    for name in [
        "ANTHROPIC_API_KEY",
        "A2AMX_TOKEN",
        "A2AMX_ADDR",
        "OPENAI_API_KEY",
    ] {
        assert!(
            !unsets(&kept, name),
            "harness environment variable {name} was unset"
        );
    }
}

#[test]
fn plan_sorts_kept_credential_names() {
    let fixture = Fixture::new();
    let plan = confine::plan(
        &ConfineRequest {
            keep_env: vec!["NPM_TOKEN".into(), "GH_TOKEN".into()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    )
    .expect("plan");
    assert_eq!(plan.keep_env, ["GH_TOKEN", "NPM_TOKEN"]);
}

#[test]
fn keep_env_validation_is_closed_and_bounded() {
    let fixture = Fixture::new();
    let error_for = |keep_env| match confine::plan(
        &ConfineRequest {
            keep_env,
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("keep_env should be rejected"),
        Err(error) => error.to_string(),
    };
    assert!(error_for(vec!["ANTHROPIC_API_KEY".into()]).contains(
        "keep_env \"ANTHROPIC_API_KEY\" is not unset by default, so there is nothing to keep"
    ));
    assert!(error_for(vec!["DOCKER_HOST".into()]).contains(
        "keep_env \"DOCKER_HOST\" is not unset by default, so there is nothing to keep; it returns with the docker grant"
    ));
    assert_eq!(
        error_for(vec!["GITHUB_TOKEN".into(), "GITHUB_TOKEN".into()]),
        "keep_env \"GITHUB_TOKEN\" is repeated"
    );
    assert_eq!(
        error_for(vec!["GITHUB_TOKEN".into(); 65]),
        "keep_env has more than 64 entries"
    );
}

#[test]
fn notice_lists_credential_environment_variables_and_kept_names() {
    let fixture = Fixture::new();
    let default_notice = confine::notice(
        &confine::plan(
            &ConfineRequest::default(),
            Harness::Generic,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("default plan"),
    );
    assert!(default_notice.contains(
        "Credential environment variables are unset: GH_TOKEN, GITHUB_TOKEN, GH_ENTERPRISE_TOKEN, GITLAB_TOKEN, GITLAB_PRIVATE_TOKEN, CI_JOB_TOKEN, BITBUCKET_TOKEN, NPM_TOKEN, NODE_AUTH_TOKEN, PYPI_TOKEN, TWINE_PASSWORD, CARGO_REGISTRY_TOKEN, CARGO_REGISTRIES_CRATES_IO_TOKEN, AZURE_CLIENT_SECRET, ARM_CLIENT_SECRET, VAULT_TOKEN, HF_TOKEN, HUGGING_FACE_HUB_TOKEN, SONAR_TOKEN, SENTRY_AUTH_TOKEN, DIGITALOCEAN_ACCESS_TOKEN, HCLOUD_TOKEN, CLOUDFLARE_API_TOKEN, NETLIFY_AUTH_TOKEN, VERCEL_TOKEN, FLY_API_TOKEN, HEROKU_API_KEY, PGPASSWORD, MYSQL_PWD."
    ));
    let kept_notice = confine::notice(
        &confine::plan(
            &ConfineRequest {
                keep_env: vec!["GITHUB_TOKEN".into()],
                ..ConfineRequest::default()
            },
            Harness::Generic,
            &fixture.cwd,
            &fixture.host(),
        )
        .expect("kept plan"),
    );
    assert!(kept_notice.contains(
        "Credential environment variables are unset: GH_TOKEN, GH_ENTERPRISE_TOKEN, GITLAB_TOKEN, GITLAB_PRIVATE_TOKEN, CI_JOB_TOKEN, BITBUCKET_TOKEN, NPM_TOKEN, NODE_AUTH_TOKEN, PYPI_TOKEN, TWINE_PASSWORD, CARGO_REGISTRY_TOKEN, CARGO_REGISTRIES_CRATES_IO_TOKEN, AZURE_CLIENT_SECRET, ARM_CLIENT_SECRET, VAULT_TOKEN, HF_TOKEN, HUGGING_FACE_HUB_TOKEN, SONAR_TOKEN, SENTRY_AUTH_TOKEN, DIGITALOCEAN_ACCESS_TOKEN, HCLOUD_TOKEN, CLOUDFLARE_API_TOKEN, NETLIFY_AUTH_TOKEN, VERCEL_TOKEN, FLY_API_TOKEN, HEROKU_API_KEY, PGPASSWORD, MYSQL_PWD; kept: GITHUB_TOKEN."
    ));
}
