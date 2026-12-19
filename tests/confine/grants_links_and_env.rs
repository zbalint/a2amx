use super::*;
use a2amx::confine::Plan;

pub(super) const CREDENTIAL_ENV: [&str; 29] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITLAB_TOKEN",
    "GITLAB_PRIVATE_TOKEN",
    "CI_JOB_TOKEN",
    "BITBUCKET_TOKEN",
    "NPM_TOKEN",
    "NODE_AUTH_TOKEN",
    "PYPI_TOKEN",
    "TWINE_PASSWORD",
    "CARGO_REGISTRY_TOKEN",
    "CARGO_REGISTRIES_CRATES_IO_TOKEN",
    "AZURE_CLIENT_SECRET",
    "ARM_CLIENT_SECRET",
    "VAULT_TOKEN",
    "HF_TOKEN",
    "HUGGING_FACE_HUB_TOKEN",
    "SONAR_TOKEN",
    "SENTRY_AUTH_TOKEN",
    "DIGITALOCEAN_ACCESS_TOKEN",
    "HCLOUD_TOKEN",
    "CLOUDFLARE_API_TOKEN",
    "NETLIFY_AUTH_TOKEN",
    "VERCEL_TOKEN",
    "FLY_API_TOKEN",
    "HEROKU_API_KEY",
    "PGPASSWORD",
    "MYSQL_PWD",
];

const GRANT_CASES: [(&str, &[&str]); 19] = [
    ("cargo", &["~/.cargo", "~/.rustup"]),
    ("go", &["~/go", "~/.cache/go-build"]),
    (
        "python",
        &[
            "~/.cache/pip",
            "~/.cache/uv",
            "~/.local/share/uv",
            "~/.cache/pypoetry",
            "~/.cache/virtualenv",
            "~/.local/share/pipx",
        ],
    ),
    (
        "node",
        &[
            "~/.npm",
            "~/.yarn/berry",
            "~/.local/share/pnpm",
            "~/.bun/install/cache",
        ],
    ),
    ("java", &["~/.m2/repository", "~/.gradle"]),
    (
        "c-cpp",
        &["~/.cache/ccache", "~/.ccache", "~/.conan2", "~/.cmake"],
    ),
    ("semgrep", &["~/.semgrep"]),
    ("sonar", &["~/.sonar"]),
    ("aws", &["~/.aws"]),
    ("gcloud", &["~/.config/gcloud"]),
    ("azure", &["~/.azure"]),
    ("kube", &["~/.kube"]),
    ("terraform", &["~/.terraform.d"]),
    ("npm-token", &["~/.npmrc"]),
    ("pypi-token", &["~/.pypirc"]),
    (
        "cargo-token",
        &["~/.cargo/credentials", "~/.cargo/credentials.toml"],
    ),
    ("netrc", &["~/.netrc"]),
    ("cache", &["~/.cache"]),
    ("huggingface-token", &["~/.cache/huggingface/token"]),
];

const GH_ALIAS_ERROR: &str =
    "confinement grant \"gh\" path ~/.config/gh passes through the symlink";
const SSH_HOST_CONFIG: &str = "/etc/ssh/ssh_config";

fn grant_request(name: &str) -> ConfineRequest {
    ConfineRequest {
        grants: vec![name.into()],
        ..ConfineRequest::default()
    }
}

fn expect_plan(fixture: &Fixture, request: &ConfineRequest) -> Plan {
    confine::plan(request, Harness::Generic, &fixture.cwd, &fixture.host())
        .unwrap_or_else(|error| panic!("plan for {request:?} failed: {error}"))
}

fn plan_failure(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> String {
    confine::plan(request, harness, &fixture.cwd, &fixture.host())
        .err()
        .unwrap_or_else(|| panic!("expected plan failure for {request:?}"))
        .to_string()
}

fn gh_alias(fixture: &Fixture, target: &Path) -> PathBuf {
    let config = fixture.home.join(".config");
    std::fs::create_dir_all(&config).expect("config directory");
    let alias = config.join("gh");
    symlink(target, &alias).expect("gh alias");
    alias
}

fn assert_rejected_as_symlink(error: &str, alias: &Path) {
    assert!(
        error.contains("passes through the symlink"),
        "unexpected error: {error}"
    );
    assert!(
        error.contains(&alias.display().to_string()),
        "unexpected error: {error}"
    );
}

fn wrapped_argv(plan: Plan) -> Vec<String> {
    plan.with_bwrap(PathBuf::from("bwrap"))
        .wrap(vec!["true".into()])
        .expect("bwrap wrapper")
}

fn unsets(argv: &[String], name: &str) -> bool {
    argv.windows(2).any(|window| window == ["--unsetenv", name])
}

fn has_bind(argv: &[String], flag: &str, from: &str, to: &str) -> bool {
    argv.windows(3).any(|window| window == [flag, from, to])
}

fn host_ssh_config() -> Option<PathBuf> {
    std::fs::canonicalize(SSH_HOST_CONFIG).ok()
}

fn create_grant_paths(fixture: &Fixture, entries: &[&str]) -> Vec<PathBuf> {
    entries
        .iter()
        .map(|&entry| {
            let path = fixture
                .home
                .join(entry.strip_prefix("~/").expect("home-relative grant path"));
            let is_file = matches!(
                entry,
                "~/.npmrc"
                    | "~/.pypirc"
                    | "~/.netrc"
                    | "~/.cargo/credentials"
                    | "~/.cargo/credentials.toml"
                    | "~/.cache/huggingface/token"
            );
            if is_file {
                std::fs::create_dir_all(path.parent().expect("grant file parent"))
                    .expect("grant file parent");
                std::fs::write(&path, "credential").expect("grant file");
            } else {
                std::fs::create_dir_all(&path).expect("grant directory");
            }
            std::fs::canonicalize(path).expect("grant path canonical")
        })
        .collect()
}

#[test]
fn grant_alias_to_hidden_or_unhidden_path_is_rejected() {
    let fixture = Fixture::new();
    let hidden_alias = gh_alias(&fixture, &fixture.home.join(".ssh"));
    let error = plan_failure(&fixture, Harness::Generic, &grant_request("gh"));
    assert!(error.contains(GH_ALIAS_ERROR), "unexpected error: {error}");
    assert_rejected_as_symlink(&error, &hidden_alias);

    let plain = Fixture::new();
    let target = plain.home.join("unhidden-target");
    std::fs::create_dir_all(&target).expect("plain target");
    let plain_alias = gh_alias(&plain, &target);
    let error = plan_failure(&plain, Harness::Generic, &grant_request("gh"));
    assert!(error.contains(GH_ALIAS_ERROR), "unexpected error: {error}");
    assert_rejected_as_symlink(&error, &plain_alias);
}

#[test]
fn grant_symlink_paths_are_rejected_for_toolchain_and_token_grants() {
    for (grant_name, entry, target_is_file) in [
        ("python", "~/.cache/pip", false),
        ("cargo", "~/.cargo", false),
        ("npm-token", "~/.npmrc", true),
    ] {
        let fixture = Fixture::new();
        let source = fixture
            .home
            .join(entry.strip_prefix("~/").expect("home entry"));
        let target = fixture._root.path().join("plain-target");
        if target_is_file {
            std::fs::write(&target, "target").expect("plain target file");
        } else {
            std::fs::create_dir_all(&target).expect("plain target directory");
        }
        std::fs::create_dir_all(source.parent().expect("symlink parent"))
            .expect("symlink parent directory");
        symlink(&target, &source).expect("grant symlink");
        let text = plan_failure(&fixture, Harness::Generic, &grant_request(grant_name));
        assert!(
            text.contains(&format!(
                "confinement grant \"{grant_name}\" path {entry} passes through the symlink"
            )),
            "unexpected error: {text}"
        );
        assert_rejected_as_symlink(&text, &source);
    }
}

#[test]
fn grant_symlinked_home_ancestor_is_accepted_after_home_canonicalization() {
    let fixture = Fixture::new();
    let config = fixture.home.join(".config/gh");
    std::fs::create_dir_all(&config).expect("gh directory");
    let home_link = fixture._root.path().join("home-link");
    symlink(&fixture.home, &home_link).expect("home link");
    let mut host = fixture.host();
    host.home = home_link;
    let plan = confine::plan(&grant_request("gh"), Harness::Generic, &fixture.cwd, &host)
        .expect("canonical home plan");
    assert!(
        plan.writable
            .contains(&std::fs::canonicalize(config).expect("gh canonical"))
    );
}

#[test]
fn grant_alias_to_home_is_rejected_as_a_symlink() {
    let fixture = Fixture::new();
    let alias = gh_alias(&fixture, &fixture.home);
    let error = plan_failure(
        &fixture,
        Harness::Generic,
        &ConfineRequest {
            no_default_hides: true,
            ..grant_request("gh")
        },
    );
    assert_rejected_as_symlink(&error, &alias);
}

#[test]
fn grant_alias_into_state_is_rejected_as_a_symlink() {
    let fixture = Fixture::new();
    let target = fixture.state.join("inside");
    std::fs::create_dir_all(&target).expect("state target");
    let alias = gh_alias(&fixture, &target);
    let error = plan_failure(
        &fixture,
        Harness::Generic,
        &ConfineRequest {
            no_default_hides: true,
            ..grant_request("gh")
        },
    );
    assert_rejected_as_symlink(&error, &alias);
}

#[test]
fn grant_alias_into_install_or_harness_is_rejected_as_a_symlink() {
    let install = Fixture::new();
    let install_target = install.home.join(".a2amx/bin");
    std::fs::create_dir_all(&install_target).expect("install target");
    let install_alias = gh_alias(&install, &install_target);
    let error = plan_failure(
        &install,
        Harness::Generic,
        &ConfineRequest {
            no_default_hides: true,
            ..grant_request("gh")
        },
    );
    assert_rejected_as_symlink(&error, &install_alias);

    let harness = Fixture::new();
    let harness_root = harness.home.join(".claude");
    std::fs::create_dir_all(&harness_root).expect("Claude root");
    let harness_alias = gh_alias(&harness, &harness_root);
    let error = plan_failure(
        &harness,
        Harness::Claude,
        &ConfineRequest {
            no_default_hides: true,
            ..grant_request("gh")
        },
    );
    assert_rejected_as_symlink(&error, &harness_alias);
}

#[test]
fn grant_alias_to_path_directory_is_rejected_as_a_symlink() {
    let fixture = Fixture::new();
    let path_dir = fixture.home.join(".local/bin");
    std::fs::create_dir_all(&path_dir).expect("PATH directory");
    let alias = gh_alias(&fixture, &path_dir);
    let path_var = OsString::from(format!("{}:/usr/bin", path_dir.display()));
    let error = confine::plan_with_path(
        &grant_request("gh"),
        confine::PlanTarget {
            harness: Harness::Generic,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        Some(path_var),
    )
    .err()
    .expect("grant alias into PATH must be rejected")
    .to_string();
    assert_rejected_as_symlink(&error, &alias);
}

#[test]
fn grant_matrix_opens_only_the_granted_existing_paths() {
    for (grant_name, entries) in GRANT_CASES {
        let fixture = Fixture::new();
        let mut expected = create_grant_paths(&fixture, entries);
        let baseline = expect_plan(&fixture, &ConfineRequest::default());
        let granted = expect_plan(&fixture, &grant_request(grant_name));
        let mut added = granted
            .writable
            .iter()
            .filter(|path| !baseline.writable.contains(path))
            .cloned()
            .collect::<Vec<_>>();
        added.sort();
        expected.sort();
        assert_eq!(
            added, expected,
            "unexpected writable paths for {grant_name}"
        );
    }
}

#[test]
fn grant_matrix_keeps_unrelated_hides() {
    for (grant_name, entries) in GRANT_CASES {
        let fixture = Fixture::new();
        let _ = create_grant_paths(&fixture, entries);
        let granted = expect_plan(&fixture, &grant_request(grant_name));
        let ssh = std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh canonical");
        assert!(
            granted.hidden_paths().contains(&ssh),
            "unrelated ssh hide lifted by {grant_name}"
        );
        let aws = std::fs::canonicalize(fixture.home.join(".aws")).expect("aws canonical");
        if grant_name == "aws" {
            assert!(!granted.hidden_paths().contains(&aws));
        } else {
            assert!(
                granted.hidden_paths().contains(&aws),
                "unrelated aws hide lifted by {grant_name}"
            );
        }
    }
}

#[test]
fn grant_matrix_releases_only_the_granted_environment() {
    for (grant_name, entries) in GRANT_CASES {
        let fixture = Fixture::new();
        let _ = create_grant_paths(&fixture, entries);
        let wrapped = wrapped_argv(expect_plan(&fixture, &grant_request(grant_name)));
        let row = grant::lookup(grant_name).expect("grant row");
        for name in CREDENTIAL_ENV {
            assert_eq!(
                unsets(&wrapped, name),
                !row.env.contains(&name),
                "unexpected environment release for {grant_name}: {name}"
            );
        }
    }
}

#[test]
fn team_file_cargo_token_grant_releases_environment() {
    let sessions = team::parse(
        r#"
    [confine]
    enabled = true
    grants = ["cargo-token"]
    [[session]]
    name = "worker"
    command = ["cat"]
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .expect("team cargo-token grant");
    let request = sessions[0]
        .confine
        .clone()
        .expect("team confinement request");
    assert_eq!(request.grants, vec!["cargo-token"]);
    let fixture = Fixture::new();
    let wrapped = wrapped_argv(expect_plan(&fixture, &request));
    assert!(unsets(&wrapped, "NPM_TOKEN"));
    assert!(!unsets(&wrapped, "CARGO_REGISTRY_TOKEN"));
    assert!(!unsets(&wrapped, "CARGO_REGISTRIES_CRATES_IO_TOKEN"));
}

#[test]
fn exact_unhide_of_grant_path_stays_writable() {
    let fixture = Fixture::new();
    let gh = fixture.home.join(".config/gh");
    std::fs::create_dir_all(&gh).expect("gh directory");
    let gh = std::fs::canonicalize(gh).expect("gh canonical");
    let plan = expect_plan(
        &fixture,
        &ConfineRequest {
            unhide: vec!["~/.config/gh".into()],
            ..grant_request("gh")
        },
    );
    assert!(plan.writable.contains(&gh));
    assert!(!plan.readonly.contains(&gh));
}

#[test]
fn nested_unhide_inside_grant_stays_readonly_and_protected() {
    let fixture = Fixture::new();
    let ssh = fixture.home.join(".ssh");
    let config = std::fs::canonicalize(ssh.join("config")).expect("ssh config canonical");
    let plan = expect_plan(
        &fixture,
        &ConfineRequest {
            unhide: vec!["~/.ssh/config".into()],
            ..grant_request("ssh")
        },
    );
    assert!(plan.readonly.contains(&config));
    assert!(plan.protected.contains(&config));
    let config = config.to_string_lossy().into_owned();
    let wrapped = wrapped_argv(plan);
    assert!(has_bind(&wrapped, "--ro-bind", &config, &config));
}

#[test]
fn gh_grant_releases_its_environment_and_notice_names() {
    let fixture = Fixture::new();
    let plan = expect_plan(&fixture, &grant_request("gh"));
    let notice = confine::notice(&plan);
    let wrapped = wrapped_argv(plan);
    let released = ["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN"];
    for name in released {
        assert!(
            !unsets(&wrapped, name),
            "granted environment variable {name} was unset"
        );
    }
    for name in CREDENTIAL_ENV {
        if released.contains(&name) {
            continue;
        }
        assert!(
            unsets(&wrapped, name),
            "unrelated credential environment variable {name} was not unset"
        );
    }
    let line = notice
        .lines()
        .find(|line| line.starts_with("Credential environment variables are unset:"))
        .expect("credential notice line");
    let names = line
        .strip_prefix("Credential environment variables are unset: ")
        .expect("credential notice prefix")
        .strip_suffix('.')
        .expect("credential notice suffix");
    assert_eq!(names.split(", ").count(), 26);
    for name in released {
        assert!(!names.contains(name));
    }
}

#[test]
fn plain_plan_hides_ssh_and_keeps_the_host_config_stand_in() {
    let fixture = Fixture::new();
    let ssh_dir = std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh directory");
    let plain = expect_plan(&fixture, &ConfineRequest::default());
    assert!(plain.hidden_paths().contains(&ssh_dir));
    assert!(
        !plain
            .skipped_paths()
            .contains(&PathBuf::from(SSH_HOST_CONFIG)),
        "plain plans must not skip the SSH stand-in"
    );
    if let Some(config) = host_ssh_config() {
        assert!(!plain.hidden_paths().contains(&config));
    }
}

#[test]
fn ssh_grant_unhides_home_ssh_and_stands_in_host_config() {
    let fixture = Fixture::new();
    let ssh_dir = std::fs::canonicalize(fixture.home.join(".ssh")).expect("ssh directory");
    let config = host_ssh_config();
    for no_default_hides in [false, true] {
        let plan = expect_plan(
            &fixture,
            &ConfineRequest {
                no_default_hides,
                ..grant_request("ssh")
            },
        );
        assert!(plan.writable.contains(&ssh_dir));
        assert!(!plan.readonly.contains(&ssh_dir));
        assert!(!plan.protected.contains(&ssh_dir));
        assert!(!plan.hidden_paths().contains(&ssh_dir));
        let config_hidden = config
            .as_ref()
            .is_some_and(|config| plan.hidden_paths().contains(config));
        let config_skipped = plan
            .skipped_paths()
            .contains(&PathBuf::from(SSH_HOST_CONFIG));
        let wrapped = wrapped_argv(plan);
        let ssh_dir = ssh_dir.to_string_lossy();
        assert!(has_bind(&wrapped, "--bind", &ssh_dir, &ssh_dir));
        assert!(!has_bind(&wrapped, "--ro-bind", &ssh_dir, &ssh_dir));
        match &config {
            Some(config) => {
                assert!(config_hidden);
                let empty = fixture.empty.to_string_lossy();
                let config = config.to_string_lossy();
                assert!(has_bind(&wrapped, "--ro-bind", &empty, &config));
            }
            None => assert!(
                config_skipped,
                "missing SSH config must be reported as skipped"
            ),
        }
    }
}

#[test]
fn ssh_grant_operator_unhide_and_write_override_the_host_config_hide() {
    let fixture = Fixture::new();
    let Some(config) = host_ssh_config() else {
        eprintln!("skipping SSH operator override assertions: host config is absent");
        return;
    };

    let unhidden = expect_plan(
        &fixture,
        &ConfineRequest {
            unhide: vec![SSH_HOST_CONFIG.into()],
            ..grant_request("ssh")
        },
    );
    assert!(!unhidden.hidden_paths().contains(&config));

    let writable = expect_plan(
        &fixture,
        &ConfineRequest {
            write: vec![SSH_HOST_CONFIG.into()],
            ..grant_request("ssh")
        },
    );
    assert!(!writable.hidden_paths().contains(&config));
    let wrapped = wrapped_argv(writable);
    let config = config.to_string_lossy();
    assert!(has_bind(&wrapped, "--bind", &config, &config));
}

#[test]
fn ssh_grant_conflicts_with_hiding_the_whole_directory_but_allows_per_key_hides() {
    let fixture = Fixture::new();
    let whole_directory = plan_failure(
        &fixture,
        Harness::Generic,
        &ConfineRequest {
            hide: vec!["~/.ssh".into()],
            ..grant_request("ssh")
        },
    );
    assert!(whole_directory.contains("conflicts with the hide"));

    let key = fixture.home.join(".ssh/id_work");
    std::fs::write(&key, "private key").expect("SSH key fixture");
    let key = std::fs::canonicalize(key).expect("SSH key path");
    let per_key = expect_plan(
        &fixture,
        &ConfineRequest {
            hide: vec![key.display().to_string()],
            ..grant_request("ssh")
        },
    );
    assert!(per_key.hidden_paths().contains(&key));
}
