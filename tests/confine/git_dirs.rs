use super::*;

#[test]
fn git_worktree_and_submodule_common_dirs_are_bound() {
    let fixture = Fixture::new();

    let worktree = fixture.cwd.join("worktree");
    let metadata = fixture.cwd.join("meta/worktree");
    let common = fixture.cwd.join("common.git");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::create_dir_all(&metadata).expect("worktree metadata");
    std::fs::create_dir_all(&common).expect("common git");
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").expect("common HEAD");
    std::fs::create_dir(common.join("objects")).expect("common objects");
    std::fs::write(worktree.join(".git"), "gitdir: ../meta/worktree\n").expect("gitdir marker");
    std::fs::write(metadata.join("commondir"), "../../common.git\n").expect("commondir");
    let worktree_plan = plan_in(
        &fixture,
        Harness::Generic,
        &worktree,
        ConfineRequest::default(),
    );
    assert_writable(&worktree_plan, &common);

    let submodule = fixture.cwd.join("submodule");
    let submodule_git = fixture.cwd.join("submodule-meta");
    std::fs::create_dir_all(&submodule).expect("submodule");
    std::fs::create_dir_all(&submodule_git).expect("submodule git");
    std::fs::write(submodule_git.join("HEAD"), "ref: refs/heads/main\n").expect("submodule HEAD");
    std::fs::create_dir(submodule_git.join("objects")).expect("submodule objects");
    std::fs::write(submodule.join(".git"), "gitdir: ../submodule-meta\n")
        .expect("submodule marker");
    let submodule_plan = plan_in(
        &fixture,
        Harness::Generic,
        &submodule,
        ConfineRequest::default(),
    );
    assert_writable(&submodule_plan, &submodule_git);
}
#[test]
fn git_directory_pointer_into_a_default_hide_is_refused() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    let direct = git_pointer_repo(&fixture, "direct", &hidden_git);
    let error = plan_refusal(
        &fixture,
        Harness::Generic,
        &direct,
        ConfineRequest::default(),
    );
    assert!(error.contains("git directory"));
    assert!(error.contains("resolves to the hidden path"));
}

#[test]
fn commondir_pointer_into_a_default_hide_is_refused() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    let metadata = fixture.cwd.join("metadata");
    std::fs::create_dir_all(&metadata).expect("metadata directory");
    let commondir_repo = git_pointer_repo(&fixture, "commondir-repo", &metadata);
    std::fs::write(
        metadata.join("commondir"),
        format!("{}\n", hidden_git.display()),
    )
    .expect("commondir pointer");
    let error = plan_refusal(
        &fixture,
        Harness::Generic,
        &commondir_repo,
        ConfineRequest::default(),
    );
    assert!(error.contains("git directory"));
    assert!(error.contains("resolves to the hidden path"));
}

fn assert_pointed_git_directory_is_writable(
    fixture: &Fixture,
    git_dir: &Path,
    request: ConfineRequest,
) {
    let direct = git_pointer_repo(fixture, "direct", git_dir);
    assert_writable(
        &plan_in(fixture, Harness::Generic, &direct, request),
        git_dir,
    );
}

#[test]
fn explicit_write_of_a_default_hidden_git_directory_makes_it_writable() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    assert_pointed_git_directory_is_writable(
        &fixture,
        &hidden_git,
        ConfineRequest {
            write: vec![hidden_git.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
    );
}

#[test]
fn disabling_default_hides_makes_a_hidden_git_directory_writable() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    assert_pointed_git_directory_is_writable(
        &fixture,
        &hidden_git,
        ConfineRequest {
            no_default_hides: true,
            ..ConfineRequest::default()
        },
    );
}

#[test]
fn git_common_dir_needs_head_and_an_objects_directory() {
    let fixture = Fixture::new();
    let metadata = fixture.cwd.join("metadata");
    let worktree = fixture.cwd.join("worktree");
    std::fs::create_dir_all(&metadata).expect("metadata");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::write(worktree.join(".git"), "gitdir: ../metadata\n").expect("git marker");
    let home = fixture.home.canonicalize().expect("home canonical");
    assert!(common_dir(&worktree, &home).is_none());

    std::fs::create_dir(metadata.join("objects")).expect("objects");
    assert!(common_dir(&worktree, &home).is_none());

    std::fs::remove_dir(metadata.join("objects")).expect("remove objects");
    std::fs::write(metadata.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
    assert!(common_dir(&worktree, &home).is_none());

    std::fs::write(metadata.join("objects"), "not a directory").expect("objects file");
    assert!(common_dir(&worktree, &home).is_none());
    std::fs::remove_file(metadata.join("objects")).expect("remove objects file");

    std::fs::create_dir(metadata.join("objects")).expect("objects");
    assert!(common_dir(&worktree, &home).is_some());
}

#[test]
fn git_pointers_into_home_config_and_ssh_are_not_common_dirs_and_the_ssh_one_stays_hidden() {
    let fixture = Fixture::new();
    let home = fixture.home.canonicalize().expect("home canonical");
    let config = fixture.home.join(".config");
    std::fs::create_dir_all(&config).expect("config directory");
    let config_worktree = git_pointer_repo(&fixture, "config-worktree", &config);
    assert!(common_dir(&config_worktree, &home).is_none());

    let ssh = fixture.home.join(".ssh");
    let plain = git_pointer_repo(&fixture, "plain", &ssh);
    assert!(common_dir(&plain, &home).is_none());
    let plan = plan_in(
        &fixture,
        Harness::Generic,
        &plain,
        ConfineRequest::default(),
    );
    let ssh = ssh.canonicalize().expect("SSH canonical");
    assert!(plan.hidden_paths().contains(&ssh));
    assert!(!plan.writable.contains(&ssh));
}

#[test]
fn git_common_dir_canonicalizes_commondir_targets() {
    let fixture = Fixture::new();
    let metadata = fixture.cwd.join("commondir-meta/nested");
    let worktree = fixture.cwd.join("commondir-worktree");
    let common = fixture.cwd.join("common.git");
    std::fs::create_dir_all(&metadata).expect("commondir metadata");
    std::fs::create_dir_all(&worktree).expect("commondir worktree");
    std::fs::create_dir_all(&common).expect("common git");
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").expect("common HEAD");
    std::fs::create_dir(common.join("objects")).expect("common objects");
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", metadata.display()),
    )
    .expect("commondir git pointer");
    std::fs::write(metadata.join("commondir"), "../../common.git\n").expect("relative commondir");
    let home = fixture.home.canonicalize().expect("home canonical");
    let worktree = worktree.canonicalize().expect("worktree canonical");
    let expected = common.canonicalize().expect("common canonical");
    let (actual, _) = confine::git_common_dir(&worktree, &home).expect("relative common dir");
    assert_eq!(actual, expected);

    std::fs::write(
        metadata.join("commondir"),
        format!(
            "{}/commondir-meta/nested/../../common.git\n",
            fixture.cwd.display()
        ),
    )
    .expect("absolute commondir");
    let (actual, _) = confine::git_common_dir(&worktree, &home).expect("absolute common dir");
    assert_eq!(actual, expected);

    let home_metadata = fixture.cwd.join("home-meta/nested");
    let home_worktree = fixture.cwd.join("home-worktree");
    std::fs::create_dir_all(&home_metadata).expect("home metadata");
    std::fs::create_dir_all(&home_worktree).expect("home worktree");
    std::fs::write(
        home_worktree.join(".git"),
        format!("gitdir: {}\n", home_metadata.display()),
    )
    .expect("home git pointer");
    std::fs::write(
        home_metadata.join("commondir"),
        format!("{}\n", fixture.home.join("../home").display()),
    )
    .expect("home commondir");
    std::fs::write(fixture.home.join("HEAD"), "ref: refs/heads/main\n").expect("home HEAD");
    std::fs::create_dir(fixture.home.join("objects")).expect("home objects");
    assert!(
        confine::git_common_dir(
            &home_worktree
                .canonicalize()
                .expect("home worktree canonical"),
            &home
        )
        .is_none()
    );
}

#[test]
fn git_common_dir_rejects_nonregular_head_without_hanging() {
    let fixture = Fixture::new();
    let metadata = fixture.cwd.join("metadata");
    let worktree = fixture.cwd.join("worktree");
    std::fs::create_dir_all(&metadata).expect("metadata");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::create_dir(metadata.join("HEAD")).expect("HEAD directory");
    std::fs::create_dir(metadata.join("objects")).expect("objects");
    std::fs::write(worktree.join(".git"), "gitdir: ../metadata\n").expect("git marker");
    let result = git_common_dir_with_timeout(
        worktree.canonicalize().expect("worktree canonical"),
        fixture.home.canonicalize().expect("home canonical"),
    );
    assert!(result.is_none());

    std::fs::remove_dir(metadata.join("HEAD")).expect("remove HEAD directory");
    let status = Command::new("mkfifo")
        .arg(metadata.join("HEAD"))
        .status()
        .expect("mkfifo");
    assert!(status.success(), "mkfifo status: {status}");
    let result = git_common_dir_with_timeout(
        worktree.canonicalize().expect("worktree canonical"),
        fixture.home.canonicalize().expect("home canonical"),
    );
    assert!(result.is_none());
}

fn hidden_git_directory(fixture: &Fixture) -> PathBuf {
    let hidden_git = fixture.home.join(".ssh");
    std::fs::write(hidden_git.join("HEAD"), "ref: refs/heads/main\n").expect("git HEAD");
    std::fs::create_dir(hidden_git.join("objects")).expect("git objects");
    hidden_git
}

fn git_pointer_repo(fixture: &Fixture, name: &str, git_dir: &Path) -> PathBuf {
    let repo = fixture.cwd.join(name);
    std::fs::create_dir_all(&repo).expect("pointer repository");
    std::fs::write(
        repo.join(".git"),
        format!("gitdir: {}\n", git_dir.display()),
    )
    .expect("git pointer");
    repo
}

fn common_dir(worktree: &Path, home: &Path) -> Option<(PathBuf, PathBuf)> {
    confine::git_common_dir(&worktree.canonicalize().expect("worktree canonical"), home)
}

fn git_common_dir_with_timeout(cwd: PathBuf, home: PathBuf) -> Option<(PathBuf, PathBuf)> {
    let (sender, receiver) = std_mpsc::channel();
    std::thread::spawn(move || {
        let result = confine::git_common_dir(&cwd, &home);
        let _ = sender.send(result);
    });
    receiver
        .recv_timeout(Duration::from_secs(30))
        .expect("git common directory lookup timed out")
}

fn setup_shape_valid_worktree(fixture: &Fixture) -> (PathBuf, PathBuf) {
    let worktree = fixture.cwd.join("worktree");
    let metadata = fixture.cwd.join("meta/worktree");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::create_dir_all(metadata.join("objects")).expect("gitdir objects");
    std::fs::create_dir_all(metadata.join("refs")).expect("gitdir refs");
    std::fs::write(metadata.join("HEAD"), "ref: refs/heads/main\n").expect("gitdir HEAD");
    std::fs::write(worktree.join(".git"), "gitdir: ../meta/worktree\n").expect("gitdir marker");
    (worktree, metadata)
}

#[test]
fn git_common_dir_rejects_fifo_commondir_without_hanging() {
    let fixture = Fixture::new();
    let (worktree, metadata) = setup_shape_valid_worktree(&fixture);
    let fifo = metadata.join("commondir");
    let status = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo");
    assert!(status.success(), "mkfifo status: {status}");
    let result = git_common_dir_with_timeout(
        std::fs::canonicalize(&worktree).expect("canonical worktree"),
        std::fs::canonicalize(&fixture.home).expect("canonical home"),
    );
    assert!(result.is_none());
}

#[test]
fn git_common_dir_rejects_oversized_git_marker() {
    let fixture = Fixture::new();
    let worktree = fixture.cwd.join("worktree");
    let metadata = fixture.cwd.join("metadata");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::create_dir_all(&metadata).expect("gitdir");
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: ../metadata\n{}", "x".repeat(4096)),
    )
    .expect("oversized git marker");
    let result = git_common_dir_with_timeout(
        std::fs::canonicalize(&worktree).expect("canonical worktree"),
        std::fs::canonicalize(&fixture.home).expect("canonical home"),
    );
    assert!(result.is_none());
}

#[test]
fn git_common_dir_rejects_directory_commondir() {
    let fixture = Fixture::new();
    let (worktree, metadata) = setup_shape_valid_worktree(&fixture);
    std::fs::create_dir_all(metadata.join("commondir")).expect("commondir directory");
    let result = git_common_dir_with_timeout(
        std::fs::canonicalize(&worktree).expect("canonical worktree"),
        std::fs::canonicalize(&fixture.home).expect("canonical home"),
    );
    assert!(result.is_none());
}

#[test]
fn git_common_dir_rejects_oversized_commondir() {
    let fixture = Fixture::new();
    let worktree = fixture.cwd.join("worktree");
    let metadata = fixture.cwd.join("meta/worktree");
    let common = fixture.cwd.join("common.git");
    std::fs::create_dir_all(&worktree).expect("worktree");
    std::fs::create_dir_all(&metadata).expect("worktree metadata");
    std::fs::create_dir_all(&common).expect("common git");
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").expect("common HEAD");
    std::fs::create_dir(common.join("objects")).expect("common objects");
    std::fs::write(worktree.join(".git"), "gitdir: ../meta/worktree\n").expect("gitdir marker");
    std::fs::write(
        metadata.join("commondir"),
        format!("../../common.git\n{}", " ".repeat(4096)),
    )
    .expect("oversized commondir");
    let result = git_common_dir_with_timeout(
        worktree.canonicalize().expect("worktree canonical"),
        fixture.home.canonicalize().expect("home canonical"),
    );
    assert!(result.is_none());
}

#[test]
fn home_repository_is_not_bound_and_outside_team_file_stays_hidden() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.home.join(".git")).expect("home git");
    let child = fixture.home.join("project");
    std::fs::create_dir_all(&child).expect("home project");
    let plan = plan_in(
        &fixture,
        Harness::Generic,
        &child,
        ConfineRequest::default(),
    );
    assert!(
        plan.writable
            .iter()
            .all(|path| !path.starts_with(fixture.home.join(".git")))
    );
    let team_file = fixture.state.join("config/team.toml");
    std::fs::write(&team_file, "team = \"private\"\n").expect("state team file");
    let plan = plan_in(
        &fixture,
        Harness::Generic,
        &fixture.cwd,
        ConfineRequest {
            team_file: Some(team_file.to_string_lossy().into_owned()),
            ..ConfineRequest::default()
        },
    );
    assert!(!plan.readonly.contains(&team_file));
    assert!(!plan.protected.contains(&team_file));
    assert!(
        plan.hidden_paths()
            .contains(&fixture.host().layout.state_dir())
    );
}
