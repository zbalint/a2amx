use a2amx::grant;

struct ExpectedRow {
    name: &'static str,
    sockets: &'static [&'static str],
    env: &'static [&'static str],
    unhides: &'static [&'static str],
    stand_ins: &'static [&'static str],
    team_default_ok: bool,
    own_config: bool,
}

const RUNTIME_ROWS: &[ExpectedRow] = &[
    ExpectedRow {
        name: "docker",
        sockets: &[
            "/run/docker.sock",
            "~/.docker/desktop/docker.sock",
            "~/.docker/run/docker.sock",
        ],
        env: &["DOCKER_HOST", "DOCKER_CONTEXT"],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "podman",
        sockets: &["/run/podman/podman.sock"],
        env: &["CONTAINER_HOST", "CONTAINER_CONNECTION"],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
    ExpectedRow {
        name: "containerd",
        sockets: &[
            "/run/containerd/containerd.sock",
            "/run/containerd/containerd.sock.ttrpc",
            "/run/buildkit/buildkitd.sock",
            "/run/k3s/containerd/containerd.sock",
        ],
        env: &["CONTAINERD_ADDRESS", "BUILDKIT_HOST"],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
    ExpectedRow {
        name: "crio",
        sockets: &["/run/crio/crio.sock"],
        env: &[],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
    ExpectedRow {
        name: "libvirt",
        sockets: &["/run/libvirt/libvirt-sock"],
        env: &["LIBVIRT_DEFAULT_URI"],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
    ExpectedRow {
        name: "lxd",
        sockets: &[
            "/var/snap/lxd/common/lxd/unix.socket",
            "/var/lib/lxd/unix.socket",
            "/var/lib/incus/unix.socket",
        ],
        env: &[],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
    ExpectedRow {
        name: "snap",
        sockets: &["/run/snapd.socket", "/run/snapd-snap.socket"],
        env: &[],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: false,
    },
];

const LOCAL_LOGIN_ROWS: &[ExpectedRow] = &[
    ExpectedRow {
        name: "harness-config",
        sockets: &[],
        env: &[],
        unhides: &[],
        stand_ins: &[],
        team_default_ok: false,
        own_config: true,
    },
    ExpectedRow {
        name: "gh",
        sockets: &[],
        env: &["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN"],
        unhides: &["~/.config/gh"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "git-credentials",
        sockets: &[],
        env: &[],
        unhides: &["~/.git-credentials", "~/.config/git/credentials"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "ssh",
        sockets: &[],
        env: &[],
        unhides: &["~/.ssh"],
        stand_ins: &["/etc/ssh/ssh_config"],
        team_default_ok: true,
        own_config: false,
    },
];

const TOOLCHAIN_ROWS: &[ExpectedRow] = &[
    ExpectedRow {
        name: "cargo",
        sockets: &[],
        env: &[],
        unhides: &["~/.cargo", "~/.rustup"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "go",
        sockets: &[],
        env: &[],
        unhides: &["~/go", "~/.cache/go-build"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "python",
        sockets: &[],
        env: &[],
        unhides: &[
            "~/.cache/pip",
            "~/.cache/uv",
            "~/.local/share/uv",
            "~/.cache/pypoetry",
            "~/.cache/virtualenv",
            "~/.local/share/pipx",
        ],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "node",
        sockets: &[],
        env: &[],
        unhides: &[
            "~/.npm",
            "~/.yarn/berry",
            "~/.local/share/pnpm",
            "~/.bun/install/cache",
        ],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "java",
        sockets: &[],
        env: &[],
        unhides: &["~/.m2/repository", "~/.gradle"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "c-cpp",
        sockets: &[],
        env: &[],
        unhides: &["~/.cache/ccache", "~/.ccache", "~/.conan2", "~/.cmake"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "semgrep",
        sockets: &[],
        env: &[],
        unhides: &["~/.semgrep"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "sonar",
        sockets: &[],
        env: &["SONAR_TOKEN"],
        unhides: &["~/.sonar"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
];

const CLOUD_AND_TOKEN_ROWS: &[ExpectedRow] = &[
    ExpectedRow {
        name: "aws",
        sockets: &[],
        env: &[],
        unhides: &["~/.aws"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "gcloud",
        sockets: &[],
        env: &[],
        unhides: &["~/.config/gcloud"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "azure",
        sockets: &[],
        env: &["AZURE_CLIENT_SECRET", "ARM_CLIENT_SECRET"],
        unhides: &["~/.azure"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "kube",
        sockets: &[],
        env: &[],
        unhides: &["~/.kube"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "terraform",
        sockets: &[],
        env: &[],
        unhides: &["~/.terraform.d"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "npm-token",
        sockets: &[],
        env: &["NPM_TOKEN", "NODE_AUTH_TOKEN"],
        unhides: &["~/.npmrc"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "pypi-token",
        sockets: &[],
        env: &["PYPI_TOKEN", "TWINE_PASSWORD"],
        unhides: &["~/.pypirc"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "cargo-token",
        sockets: &[],
        env: &["CARGO_REGISTRY_TOKEN", "CARGO_REGISTRIES_CRATES_IO_TOKEN"],
        unhides: &["~/.cargo/credentials", "~/.cargo/credentials.toml"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "netrc",
        sockets: &[],
        env: &[],
        unhides: &["~/.netrc"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "cache",
        sockets: &[],
        env: &[],
        unhides: &["~/.cache"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
    ExpectedRow {
        name: "huggingface-token",
        sockets: &[],
        env: &["HF_TOKEN", "HUGGING_FACE_HUB_TOKEN"],
        unhides: &["~/.cache/huggingface/token"],
        stand_ins: &[],
        team_default_ok: true,
        own_config: false,
    },
];

fn assert_rows(expected: &[ExpectedRow], rows: &[grant::Grant]) {
    assert_eq!(expected.len(), rows.len());
    for (expected, row) in expected.iter().zip(rows) {
        assert_eq!(row.name, expected.name);
        assert!(!row.exposes.is_empty());
        assert_eq!(row.team_default_ok, expected.team_default_ok);
        assert_eq!(row.sockets, expected.sockets);
        assert_eq!(row.env, expected.env);
        assert_eq!(row.unhides, expected.unhides);
        assert_eq!(row.stand_ins, expected.stand_ins);
        assert_eq!(row.own_config, expected.own_config);
    }
}

#[test]
fn container_runtime_rows_have_expected_sockets_and_environment() {
    assert_rows(RUNTIME_ROWS, &grant::all()[0..7]);
}

#[test]
fn local_login_rows_have_expected_files_and_environment() {
    assert_rows(LOCAL_LOGIN_ROWS, &grant::all()[7..11]);
}

#[test]
fn toolchain_rows_have_expected_directories() {
    assert_rows(TOOLCHAIN_ROWS, &grant::all()[11..19]);
}

#[test]
fn cloud_and_token_rows_have_expected_files_and_environment() {
    assert_rows(CLOUD_AND_TOKEN_ROWS, &grant::all()[19..]);
}

#[test]
fn grant_table_lists_every_expected_row_once() {
    let all = grant::all();
    assert_eq!(
        RUNTIME_ROWS.len()
            + LOCAL_LOGIN_ROWS.len()
            + TOOLCHAIN_ROWS.len()
            + CLOUD_AND_TOKEN_ROWS.len(),
        all.len()
    );
    let expected_names: Vec<&str> = RUNTIME_ROWS
        .iter()
        .chain(LOCAL_LOGIN_ROWS)
        .chain(TOOLCHAIN_ROWS)
        .chain(CLOUD_AND_TOKEN_ROWS)
        .map(|row| row.name)
        .collect();
    let actual_names: Vec<&str> = all.iter().map(|row| row.name).collect();
    assert_eq!(expected_names, actual_names);
}

#[test]
fn detectable_grants_name_their_marker_files_and_create_paths() {
    let detectable = [
        ("cargo", &["Cargo.toml"][..], &["~/.cargo"][..]),
        ("go", &["go.mod"][..], &["~/go", "~/.cache/go-build"][..]),
        (
            "python",
            &["pyproject.toml", "requirements.txt"][..],
            &["~/.cache/pip", "~/.cache/uv"][..],
        ),
        ("node", &["package.json"][..], &["~/.npm"][..]),
        (
            "java",
            &[
                "pom.xml",
                "build.gradle",
                "build.gradle.kts",
                "settings.gradle",
                "settings.gradle.kts",
            ][..],
            &["~/.m2/repository", "~/.gradle"][..],
        ),
        (
            "c-cpp",
            &["CMakeLists.txt", "conanfile.txt", "conanfile.py"][..],
            &["~/.cache/ccache"][..],
        ),
        (
            "semgrep",
            &[".semgrep.yml", ".semgrep.yaml", ".semgrep"][..],
            &["~/.semgrep"][..],
        ),
        (
            "sonar",
            &["sonar-project.properties"][..],
            &["~/.sonar"][..],
        ),
    ];
    for (name, detect, create) in detectable {
        let row = grant::lookup(name).expect("detectable grant");
        assert!(row.team_default_ok, "{name}");
        assert_eq!(row.detect, detect, "{name}");
        assert_eq!(row.create, create, "{name}");
        assert!(row.create.iter().all(|path| row.unhides.contains(path)));
    }
}

#[test]
fn detecting_grants_are_team_default_ok_and_every_grant_creates_only_unhidden_paths() {
    for row in grant::all() {
        if !row.detect.is_empty() {
            assert!(row.team_default_ok, "{}", row.name);
        }
        assert!(
            row.create.iter().all(|path| row.unhides.contains(path)),
            "{}",
            row.name
        );
    }
}

#[test]
fn credential_grants_create_no_paths() {
    for name in [
        "gh",
        "git-credentials",
        "ssh",
        "aws",
        "gcloud",
        "azure",
        "kube",
        "terraform",
        "npm-token",
        "pypi-token",
        "cargo-token",
        "netrc",
        "huggingface-token",
    ] {
        assert!(
            grant::lookup(name)
                .expect("credential grant")
                .create
                .is_empty()
        );
    }
}

#[test]
fn local_login_and_toolchain_rows_have_exact_exposure_text() {
    let expected = [
        (
            "gh",
            "your GitHub CLI login (~/.config/gh, read-write) and its tokens in the environment: the agent can push, open and merge pull requests, read private repositories as you, and change or delete the login",
        ),
        (
            "git-credentials",
            "the plain-text git credential files (read-write in place): every host and password stored there, which the agent can also overwrite",
        ),
        (
            "ssh",
            "your ssh keys and config (~/.ssh, read-write): the agent can log in to every host those keys open as you, push with them, and change or delete them",
        ),
        (
            "cargo",
            "the Rust toolchain, read-write: ~/.cargo (registry and git caches, installed crates; its bin directory stays read-only when it is on PATH) and ~/.rustup (installed toolchains), whose programs and settings (config.toml, env) your own builds outside the session run; your registry login stays hidden while it exists unless you also give cargo-token",
        ),
        (
            "go",
            "the Go toolchain, read-write: ~/go (module cache, downloaded toolchains and installed binaries, which your own builds outside the session may run) and ~/.cache/go-build; ~/.netrc stays hidden unless you also give netrc",
        ),
        (
            "python",
            "the Python tool caches, read-write: pip, uv, poetry, virtualenv and pipx data under ~/.cache and ~/.local/share, including tool environments whose programs your own shell may run; ~/.pypirc stays hidden unless you also give pypi-token",
        ),
        (
            "node",
            "the JavaScript package caches, read-write: ~/.npm, ~/.yarn/berry, ~/.local/share/pnpm and ~/.bun/install/cache; ~/.npmrc stays hidden unless you also give npm-token",
        ),
        (
            "java",
            "the Java build caches, read-write: ~/.m2/repository and the whole ~/.gradle, where a gradle.properties you wrote may hold repository passwords the agent can then read and an init.d script is run by every gradle build you start outside the session",
        ),
        (
            "c-cpp",
            "the C and C++ build caches, read-write: ccache, conan and cmake data in ~/.cache/ccache, ~/.ccache, ~/.conan2 and ~/.cmake, which your own builds outside the session use",
        ),
        (
            "semgrep",
            "semgrep's data directory ~/.semgrep, read-write: its settings file holds the login token if you ran semgrep login",
        ),
        (
            "sonar",
            "sonar-scanner's data directory ~/.sonar, read-write, and the SONAR_TOKEN environment variable: the agent can run analyses and publish results to your SonarQube or SonarCloud project as you",
        ),
    ];
    for (name, exposes) in expected {
        assert_eq!(grant::lookup(name).expect("grant row").exposes, exposes);
    }
}

#[test]
fn cloud_and_token_rows_have_exact_exposure_text() {
    let expected = [
        (
            "aws",
            "your AWS CLI configuration and credentials (~/.aws, read-write, including cached SSO tokens): the agent acts in your AWS accounts as you and can change or delete the files",
        ),
        (
            "gcloud",
            "your Google Cloud CLI login (~/.config/gcloud, read-write): the agent acts in your Google Cloud projects as you and can change or delete the login",
        ),
        (
            "azure",
            "your Azure CLI login (~/.azure, read-write) and the AZURE_CLIENT_SECRET and ARM_CLIENT_SECRET environment variables: the agent acts in your Azure subscriptions as you and can change or delete the login",
        ),
        (
            "kube",
            "your kubectl configuration (~/.kube, read-write): the cluster credentials in it let the agent act in your clusters as you, and it can change or delete them",
        ),
        (
            "terraform",
            "terraform's user directory (~/.terraform.d, read-write): the saved Terraform Cloud or registry tokens in it let the agent act as you, and it can change or delete them",
        ),
        (
            "npm-token",
            "your ~/.npmrc (read-write in place) and the NPM_TOKEN and NODE_AUTH_TOKEN environment variables: the agent can publish packages as you and change the file",
        ),
        (
            "pypi-token",
            "your ~/.pypirc (read-write in place) and the PYPI_TOKEN and TWINE_PASSWORD environment variables: the agent can upload packages as you and change the file",
        ),
        (
            "cargo-token",
            "your cargo registry login (~/.cargo/credentials and ~/.cargo/credentials.toml, read-write in place) and the CARGO_REGISTRY_TOKEN and CARGO_REGISTRIES_CRATES_IO_TOKEN environment variables: the agent can publish crates as you and change the file",
        ),
        (
            "netrc",
            "your ~/.netrc (read-write in place): every host login and password stored there, which the agent can also overwrite",
        ),
        (
            "cache",
            "your whole ~/.cache, read-write: every tool's cache and scratch data, including tool environments and hooks whose programs your own shell and builds outside the session run; the default hides under it (for example the Hugging Face token) stay hidden only while they exist when the session starts, and only until something moves them; a credential file created or renamed later is open to the agent, and a state directory under ~/.cache makes the grant fail",
        ),
        (
            "huggingface-token",
            "your Hugging Face login (~/.cache/huggingface/token, read-write in place) and the HF_TOKEN and HUGGING_FACE_HUB_TOKEN environment variables: the agent can act on your Hugging Face account and change the file",
        ),
    ];
    for (name, exposes) in expected {
        assert_eq!(grant::lookup(name).expect("grant row").exposes, exposes);
    }
}

#[test]
fn new_grant_environment_names_are_in_the_closed_credential_list() {
    let credential_env = [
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
    for row in grant::all().iter().skip(11) {
        assert!(
            row.env.iter().all(|name| credential_env.contains(name)),
            "{} has an environment name outside CREDENTIAL_ENV",
            row.name
        );
    }
}
