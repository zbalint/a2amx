use super::*;

fn assert_refused(path: &str, user_home: Option<&Path>, root: &Path, expected_reason: &str) {
    let Err(error) = team::check_global_allowed(Path::new(path), user_home, root) else {
        panic!("expected refusal for {path}");
    };
    let error = error.to_string();
    assert!(
        error.contains(&format!(": {expected_reason};")),
        "{path}: {error}"
    );
}

#[test]
fn global_guard_refuses_every_system_directory() {
    let root = Path::new("/state");
    let dirs = [
        "/state",
        "/bin",
        "/boot",
        "/dev",
        "/etc",
        "/lib",
        "/lib32",
        "/lib64",
        "/libx32",
        "/proc",
        "/run",
        "/sbin",
        "/sys",
        "/usr",
        "/snap",
        "/nix",
        "/lost+found",
        "/System",
        "/Library",
        "/Applications",
        "/private/etc",
        "/var/lib",
        "/var/log",
        "/var/cache",
        "/var/spool",
        "/var/mail",
        "/mnt/wsl",
        "/mnt/wslg",
    ];
    for dir in dirs {
        assert_refused(dir, None, root, "the a2amx directory or a system directory");
        let child = format!("{dir}/x");
        assert_refused(
            &child,
            None,
            root,
            "the a2amx directory or a system directory",
        );
    }
}

#[test]
fn global_guard_system_prefixes_are_case_sensitive_except_wsl_and_windows() {
    let home = Some(Path::new("/home/u"));
    let root = Path::new("/state");
    for allowed in ["/ETC", "/Usr/x"] {
        assert!(
            team::check_global_allowed(Path::new(allowed), home, root).is_ok(),
            "{allowed}"
        );
    }
    for refused in [
        "/MNT/WSLG/x",
        "/mnt/Wsl",
        "/MNT/C/PROGRAM FILES (X86)/x",
        "/mnt/c/programdata",
    ] {
        assert_refused(
            refused,
            home,
            root,
            "the a2amx directory or a system directory",
        );
    }
}

#[test]
fn global_guard_refuses_every_windows_system_folder() {
    let home = Some(Path::new("/home/u"));
    let root = Path::new("/state");
    for refused in [
        "/mnt/c/Windows",
        "/mnt/d/Program Files/x",
        "/mnt/c/Program Files (x86)",
        "/mnt/c/ProgramData",
    ] {
        assert_refused(
            refused,
            home,
            root,
            "the a2amx directory or a system directory",
        );
    }
    for allowed in [
        "/mnt/cc/Windows",
        "/mnt/1/Windows",
        "/mnt/\u{e9}/Windows",
        "/mnt/c/Winds",
    ] {
        assert!(
            team::check_global_allowed(Path::new(allowed), home, root).is_ok(),
            "{allowed}"
        );
    }
}

#[test]
fn global_guard_refuses_every_top_level_container() {
    let home = Some(Path::new("/home/u"));
    let root = Path::new("/state");
    for refused in [
        "/home",
        "/Users",
        "/root",
        "/tmp",
        "/var",
        "/opt",
        "/srv",
        "/mnt",
        "/media",
        "/Volumes",
        "/private",
        "/private/tmp",
        "/private/var",
    ] {
        assert_refused(refused, None, root, "a top-level container directory");
    }
    for allowed in [
        "/tmp/p",
        "/var/www/p",
        "/opt/p",
        "/srv/p",
        "/media/p",
        "/Volumes/p",
        "/private/tmp/p",
        "/private/var/folders",
    ] {
        assert!(
            team::check_global_allowed(Path::new(allowed), home, root).is_ok(),
            "{allowed}"
        );
    }
}

#[test]
fn global_guard_refuses_another_users_home_and_a_windows_home() {
    let home = Some(Path::new("/home/u"));
    let root = Path::new("/state");
    for refused in ["/home/other", "/Users/x"] {
        assert_refused(refused, home, root, "another user's home directory");
    }
    for refused in ["/mnt/c/Users", "/mnt/c/Users/u", "/MNT/D/USERS/u"] {
        assert_refused(refused, home, root, "a Windows home directory");
    }
    for refused in ["/mnt/c", "/mnt/Z"] {
        assert_refused(refused, home, root, "a top-level container directory");
    }
    for allowed in [
        "/mnt/c/Users/u/p",
        "/mnt/c/Users2/u",
        "/mnt/data",
        "/mnt/data/p",
        "/mnt/1",
    ] {
        assert!(
            team::check_global_allowed(Path::new(allowed), home, root).is_ok(),
            "{allowed}"
        );
    }
}

#[test]
fn global_guard_refuses_every_user_data_folder_under_home() {
    let home = Some(Path::new("/home/u"));
    let root = Path::new("/state");
    for folder in [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Videos",
        "Public",
        "Templates",
        "Library",
        "Applications",
    ] {
        let dir = format!("/home/u/{folder}");
        assert_refused(&dir, home, root, "a user-data folder");
        let child = format!("{dir}/p");
        assert!(
            team::check_global_allowed(Path::new(&child), home, root).is_ok(),
            "{child}"
        );
    }
}

#[test]
fn global_guard_answers_system_before_container() {
    assert_refused(
        "/tmp",
        None,
        Path::new("/tmp"),
        "the a2amx directory or a system directory",
    );
}

#[test]
fn global_guard_judges_a_relative_path_by_its_components() {
    let root = Path::new("/state");
    assert_refused("", None, root, "the filesystem root");
    assert_refused("a/mnt/c", None, root, "a top-level container directory");
    assert_refused("a/mnt/c/Users/u", None, root, "a Windows home directory");
    assert_refused(
        "x/mnt/wsl",
        None,
        root,
        "the a2amx directory or a system directory",
    );
    for allowed in ["etc", "mnt/c"] {
        assert!(
            team::check_global_allowed(Path::new(allowed), None, root).is_ok(),
            "{allowed}"
        );
    }
}

#[test]
fn team_name_slug_drops_leading_and_collapses_separators() {
    for (dir, expected) in [
        ("/work/__a", "a"),
        ("/work/a__b..c", "a-b-c"),
        ("/work/a_", "a"),
        ("/work/Caf\u{e9}x", "caf-x"),
        ("/work/A1_b2", "a1-b2"),
    ] {
        assert_eq!(
            team::team_name_for(Path::new(dir), "R").expect("valid team name"),
            expected
        );
    }
}

#[test]
fn team_name_is_bounded_at_forty_and_a_cut_dash_is_trimmed() {
    let forty = "a".repeat(40);
    assert_eq!(
        team::team_name_for(Path::new(&format!("/work/{forty}")), "R").expect("valid team name"),
        forty
    );
    let forty_one = "a".repeat(41);
    assert_eq!(
        team::team_name_for(Path::new(&format!("/work/{forty_one}")), "R")
            .expect("valid team name"),
        forty
    );
    assert_eq!(
        team::team_name_for(Path::new(&format!("/work/{forty}-x")), "R").expect("valid team name"),
        forty
    );
    let cut_at_dash = format!("/work/{}-{}-x", "a".repeat(19), "b".repeat(19));
    let expected = format!("{}-{}", "a".repeat(19), "b".repeat(19));
    assert_eq!(
        team::team_name_for(Path::new(&cut_at_dash), "R").expect("valid team name"),
        expected
    );
}
