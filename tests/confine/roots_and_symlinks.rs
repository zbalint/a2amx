use super::*;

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

fn link_claude_todos_to(fixture: &Fixture, target: &Path) {
    let root = fixture.home.join(".claude");
    std::fs::create_dir_all(&root).expect("Claude root");
    symlink(target, root.join("todos")).expect("todos symlink");
}
