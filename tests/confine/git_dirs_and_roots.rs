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

#[test]
fn explicit_write_of_a_default_hidden_git_directory_makes_it_writable() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    let direct = git_pointer_repo(&fixture, "direct", &hidden_git);
    let request = ConfineRequest {
        write: vec![hidden_git.to_string_lossy().into_owned()],
        ..ConfineRequest::default()
    };
    assert_writable(
        &plan_in(&fixture, Harness::Generic, &direct, request),
        &hidden_git,
    );
}

#[test]
fn disabling_default_hides_makes_a_hidden_git_directory_writable() {
    let fixture = Fixture::new();
    let hidden_git = hidden_git_directory(&fixture);
    let direct = git_pointer_repo(&fixture, "direct", &hidden_git);
    let request = ConfineRequest {
        no_default_hides: true,
        ..ConfineRequest::default()
    };
    assert_writable(
        &plan_in(&fixture, Harness::Generic, &direct, request),
        &hidden_git,
    );
}

#[test]
fn harness_data_symlink_into_a_hidden_directory_is_refused() {
    let hidden_dir = Fixture::new();
    link_claude_todos_to(&hidden_dir, &hidden_dir.home.join(".ssh"));
    let error = plan_refusal(
        &hidden_dir,
        Harness::Claude,
        &hidden_dir.cwd,
        ConfineRequest::default(),
    );
    assert!(error.contains("harness data path"));
    assert!(error.contains("outside"));
}

#[test]
fn harness_data_file_symlink_to_a_hidden_file_is_refused() {
    let hidden_file = Fixture::new();
    let hidden_file_root = hidden_file.home.join(".claude");
    std::fs::create_dir_all(&hidden_file_root).expect("Claude root");
    std::fs::write(hidden_file.home.join(".netrc"), "credentials").expect("netrc");
    symlink(
        hidden_file.home.join(".netrc"),
        hidden_file_root.join("history.jsonl"),
    )
    .expect("hidden history symlink");
    let error = plan_refusal(
        &hidden_file,
        Harness::Claude,
        &hidden_file.cwd,
        ConfineRequest::default(),
    );
    assert!(error.contains("harness data path"));
    assert!(error.contains("outside"));
}

#[test]
fn harness_data_symlink_outside_its_root_is_refused() {
    let outside = Fixture::new();
    let config = outside.home.join(".config");
    std::fs::create_dir_all(&config).expect("config");
    link_claude_todos_to(&outside, &config);
    let error = plan_refusal(
        &outside,
        Harness::Claude,
        &outside.cwd,
        ConfineRequest::default(),
    );
    assert!(error.contains("harness data path"));
    assert!(error.contains("outside"));
}

#[test]
fn explicit_write_of_the_target_allows_a_harness_data_link_outside_its_root() {
    let explicit_config = Fixture::new();
    let config = explicit_config.home.join(".config");
    std::fs::create_dir_all(&config).expect("config");
    link_claude_todos_to(&explicit_config, &config);
    let request = ConfineRequest {
        write: vec![config.to_string_lossy().into_owned()],
        ..ConfineRequest::default()
    };
    assert_writable(
        &plan_in(
            &explicit_config,
            Harness::Claude,
            &explicit_config.cwd,
            request,
        ),
        &config,
    );
}

#[test]
fn a_symlinked_claude_root_makes_its_target_writable() {
    let symlinked_root = Fixture::new();
    let dotfiles_root = symlinked_root.home.join("dotfiles/claude");
    std::fs::create_dir_all(dotfiles_root.join("todos")).expect("dotfiles Claude root");
    symlink(&dotfiles_root, symlinked_root.home.join(".claude")).expect("dotfiles Claude symlink");
    let symlinked_plan = plan_in(
        &symlinked_root,
        Harness::Claude,
        &symlinked_root.cwd,
        ConfineRequest::default(),
    );
    assert_writable(&symlinked_plan, &dotfiles_root);
}

#[test]
fn explicit_write_of_a_hidden_target_allows_a_harness_data_link_into_it() {
    let explicit = Fixture::new();
    let ssh = explicit.home.join(".ssh");
    link_claude_todos_to(&explicit, &ssh);
    let request = ConfineRequest {
        write: vec![ssh.to_string_lossy().into_owned()],
        ..ConfineRequest::default()
    };
    assert_writable(
        &plan_in(&explicit, Harness::Claude, &explicit.cwd, request),
        &ssh,
    );
}

#[test]
fn a_harness_data_link_inside_its_root_stays_hidden_and_not_writable() {
    let in_root = Fixture::new();
    let ide = in_root.home.join(".claude/ide");
    std::fs::create_dir_all(&ide).expect("Claude IDE directory");
    link_claude_todos_to(&in_root, &ide);
    let in_root_plan = plan_in(
        &in_root,
        Harness::Claude,
        &in_root.cwd,
        ConfineRequest::default(),
    );
    let ide = ide.canonicalize().expect("IDE canonical");
    assert!(in_root_plan.hidden_paths().contains(&ide));
    assert!(!in_root_plan.writable.contains(&ide));
}

#[test]
fn a_claude_home_data_file_is_accepted() {
    let home_file = Fixture::new();
    std::fs::write(home_file.home.join(".claude.json"), "{}").expect("Claude home file");
    plan_in(
        &home_file,
        Harness::Claude,
        &home_file.cwd,
        ConfineRequest::default(),
    );
}

#[test]
fn symlinked_home_with_claude_home_file_is_accepted() {
    let fixture = Fixture::new();
    let real_home = fixture._root.path().join("real-home");
    std::fs::rename(&fixture.home, &real_home).expect("real home");
    symlink(&real_home, &fixture.home).expect("home symlink");
    std::fs::write(real_home.join(".claude.json"), "{}").expect("Claude home file");

    plan_in(
        &fixture,
        Harness::Claude,
        &fixture.cwd,
        ConfineRequest::default(),
    );
}

#[test]
fn implicit_workspace_writes_inside_default_hides_are_refused() {
    let fixture = Fixture::new();
    let cwd = fixture.home.join(".password-store/sub");
    std::fs::create_dir_all(&cwd).expect("password store cwd");
    let error = match confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &cwd,
        &fixture.host(),
    ) {
        Ok(_) => panic!("workspace inside a default hide was writable"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("working directory"));
    assert!(error.to_string().contains("resolves to the hidden path"));

    let combined = Fixture::new();
    let combined_cwd = combined.home.join(".password-store/sub");
    let combined_git = combined_cwd.join(".git");
    std::fs::create_dir_all(&combined_git).expect("password store git directory");
    std::fs::write(combined_git.join("config"), "[core]\n").expect("git config");
    let error = match confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &combined_cwd,
        &combined.host(),
    ) {
        Ok(_) => panic!("workspace and git directory inside a default hide were writable"),
        Err(error) => error,
    };
    let text = error.to_string();
    assert!(text.contains("working directory"));
    assert!(text.contains("git directory"));

    plan_in(
        &combined,
        Harness::Generic,
        &combined_cwd,
        ConfineRequest {
            write: vec![
                combined_cwd.to_string_lossy().into_owned(),
                combined_git.to_string_lossy().into_owned(),
            ],
            ..ConfineRequest::default()
        },
    );
}

#[test]
fn explicit_writes_inside_a2amx_root_are_rejected() {
    let fixture = Fixture::new();
    for path in [
        fixture.host().layout.log_dir(),
        fixture.host().layout.config_dir(),
    ] {
        let error = match confine::plan(
            &ConfineRequest {
                write: vec![path.to_string_lossy().into_owned()],
                ..ConfineRequest::default()
            },
            Harness::Generic,
            &fixture.cwd,
            &fixture.host(),
        ) {
            Ok(_) => panic!("a2amx root write accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("overlaps the a2amx directory"));
    }
}

#[test]
fn plan_layout_uses_canonical_root() {
    let fixture = Fixture::new();
    let outer = tempfile::tempdir().expect("outer");
    let actual = outer.path().join("actual");
    std::fs::create_dir_all(&actual).expect("actual");
    let alias = outer.path().join("alias");
    symlink(&actual, &alias).expect("alias");
    let layout = a2amx::layout::Layout::new(alias);
    layout.ensure().expect("layout");
    let host = Host {
        home: fixture.home.clone(),
        layout,
        runtime_dir: fixture.runtime.clone(),
    };
    let plan = confine::plan(
        &ConfineRequest::default(),
        Harness::Generic,
        &fixture.cwd,
        &host,
    )
    .expect("plan");
    assert_eq!(plan.layout().root(), actual);
}

#[test]
fn writable_ancestor_of_a2amx_root_protects_root() {
    let fixture = Fixture::new();
    let outer = tempfile::tempdir().expect("outer");
    let writable = outer.path().join("work");
    let root = writable.join("a2amx");
    std::fs::create_dir_all(&root).expect("root");
    let layout = a2amx::layout::Layout::new(root);
    layout.ensure().expect("layout");
    let host = Host {
        home: fixture.home.clone(),
        layout,
        runtime_dir: fixture.runtime.clone(),
    };
    let plan = confine::plan(
        &ConfineRequest {
            write: vec![writable.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
        Harness::Generic,
        &fixture.cwd,
        &host,
    )
    .expect("writable ancestor accepted with protected root");
    assert!(plan.writable.contains(&writable));
    assert!(
        plan.readonly
            .contains(&host.layout.root().canonicalize().expect("canonical root"))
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

fn plan_in(
    fixture: &Fixture,
    harness: Harness,
    cwd: &Path,
    request: ConfineRequest,
) -> confine::Plan {
    confine::plan(&request, harness, cwd, &fixture.host())
        .unwrap_or_else(|error| panic!("unexpected plan failure for {request:?}: {error}"))
}

fn assert_writable(plan: &confine::Plan, path: &Path) {
    let canonical = path.canonicalize().expect("canonical path");
    assert!(
        plan.writable.contains(&canonical),
        "expected {} to be writable",
        path.display()
    );
}

fn plan_refusal(
    fixture: &Fixture,
    harness: Harness,
    cwd: &Path,
    request: ConfineRequest,
) -> String {
    match confine::plan(&request, harness, cwd, &fixture.host()) {
        Ok(_) => panic!("unexpected plan success for {request:?}"),
        Err(error) => error.to_string(),
    }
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

fn link_claude_todos_to(fixture: &Fixture, target: &Path) {
    let root = fixture.home.join(".claude");
    std::fs::create_dir_all(&root).expect("Claude root");
    symlink(target, root.join("todos")).expect("todos symlink");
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
        .recv_timeout(Duration::from_secs(5))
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
