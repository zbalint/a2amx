use super::*;
use std::fs;
use std::os::unix::fs::symlink;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

fn populated() -> Fixture {
    let fixture = Fixture::new();
    fixture.add_file("src/a.rs", "fn a() {}\n");
    fixture.add_file("tests/b.rs", "fn b() {}\n");
    fixture.add_file("tools/c.mjs", "export {};\n");
    fixture.add_file("docs/x.md", "docs\n");
    fixture.commit("fixture");
    fixture
}

#[test]
fn scan_writes_sorted_findings_and_category_totals() {
    let fixture = populated();
    let warnings = "tests/b.rs|10|Beta Rule\nsrc/a.rs|9|Alpha Rule (detail)\ntools/c.mjs|2|Deep, Nested Complexity\nsrc/a.rs|10|Alpha Rule\ntests/b.rs|9|Beta Rule";
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[("FAKE_CS_WARNINGS", warnings)],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read_report(&output, "findings.tsv"),
        "src/a.rs\t9\tAlpha Rule\tdetail\nsrc/a.rs\t10\tAlpha Rule\t\ntests/b.rs\t9\tBeta Rule\t\ntests/b.rs\t10\tBeta Rule\t\ntools/c.mjs\t2\tDeep, Nested Complexity\t\n"
    );
    assert_eq!(
        read_report(&output, "summary.txt"),
        format!(
            "tree {}\ncommit {}\ncs {}\nrules none\nfiles tracked 4 scanned 3 not-code 1\nfindings 5\ncategory src 2 tests 2 other 1\nfindings-sha256 5605145e0b4e799cfe081a352e1574d5aef6a38e9283d290dd849412b381d1f3\n\nrule\tsrc\ttests\tother\ttotal\nAlpha Rule\t2\t0\t0\t2\nBeta Rule\t0\t2\t0\t2\nDeep, Nested Complexity\t0\t0\t1\t1\ntotal\t2\t2\t1\t5\n",
            fixture.tree("HEAD"),
            git_output(&fixture.root, &["rev-parse", "HEAD"]),
            pinned()
        )
    );
}

#[test]
fn scan_accepts_a_not_applicable_score_and_keeps_it_in_scores() {
    let fixture = populated();
    let output = fixture.run_with_env(
        &["scan", "--out", "target/na", "HEAD"],
        &[("FAKE_CS_NA", "src/a.rs")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        read_report(&output, "scores.tsv"),
        "src/a.rs\tN/A\ntests/b.rs\t9.50\ntools/c.mjs\t9.50\n"
    );
    assert!(read_report(&output, "summary.txt").contains("files tracked 4 scanned 3 not-code 1\n"));
}

#[test]
fn two_scans_of_one_tree_are_byte_identical() {
    let fixture = populated();
    let first = fixture.run_with_env(
        &["scan", "--out", "target/one", "HEAD"],
        &[("FAKE_CS_WARNINGS", "src/a.rs|3|Rule")],
    );
    let second = fixture.run_with_env(
        &["scan", "--out", "target/two", "HEAD"],
        &[("FAKE_CS_WARNINGS", "src/a.rs|3|Rule")],
    );
    assert!(first.status.success());
    assert!(second.status.success());
    let output = Command::new("diff")
        .args([
            "-r",
            report_dir(&first).to_str().unwrap(),
            report_dir(&second).to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn scan_passes_only_supported_regular_files_to_cs() {
    let fixture = populated();
    let log = fixture.temp.path().join("args.log");
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[("FAKE_CS_ARGS_LOG", log.to_str().unwrap())],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = fs::read_to_string(log).unwrap();
    assert!(text.contains("--null --file-list"));
    assert!(text.contains("src/a.rs\0tests/b.rs\0tools/c.mjs\0"));
    assert!(!text.contains(&format!("cwd={}\n", fixture.root.display())));
    assert!(!text.contains("docs/x.md"));
}

#[test]
fn scan_ignores_working_tree_edits_and_untracked_files() {
    let fixture = populated();
    let before_log = fixture.temp.path().join("before.log");
    let before = fixture.run_with_env(
        &["scan", "--out", "target/before", "HEAD"],
        &[("FAKE_CS_ARGS_LOG", before_log.to_str().unwrap())],
    );
    fixture.add_file("src/a.rs", "changed\n");
    fixture.add_file("src/new.rs", "untracked\n");
    let after_log = fixture.temp.path().join("after.log");
    let after = fixture.run_with_env(
        &["scan", "--out", "target/after", "HEAD"],
        &[("FAKE_CS_ARGS_LOG", after_log.to_str().unwrap())],
    );
    assert!(before.status.success() && after.status.success());
    assert!(
        fs::read_to_string(before_log)
            .unwrap()
            .contains("content=fn a() {}")
    );
    assert!(
        fs::read_to_string(after_log)
            .unwrap()
            .contains("content=fn a() {}")
    );
    assert_eq!(
        read_report(&before, "cs-output.txt"),
        read_report(&after, "cs-output.txt")
    );
}

#[test]
fn scan_index_uses_the_staged_tree_and_records_no_commit() {
    let fixture = populated();
    fixture.add_file("src/a.rs", "staged\n");
    fixture.add_file("src/staged.rs", "staged-only\n");
    git(&fixture.root, &["add", "src/a.rs", "src/staged.rs"]);
    fixture.add_file("src/a.rs", "unstaged\n");
    let expected_tree = git_output(&fixture.root, &["write-tree"]);
    let log = fixture.temp.path().join("index.log");
    let output = fixture.run_with_env(
        &["scan", "--out", "target/index", "--index"],
        &[("FAKE_CS_ARGS_LOG", log.to_str().unwrap())],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(read_report(&output, "summary.txt").contains(&format!("tree {expected_tree}\n")));
    assert!(read_report(&output, "summary.txt").contains("commit -\n"));
    assert!(read_report(&output, "scores.tsv").contains("src/a.rs\t9.50\n"));
    let log_text = fs::read_to_string(log).unwrap();
    assert!(log_text.contains("content=staged"));
    assert!(log_text.contains("content[src/staged.rs]=staged-only"));
    assert!(!log_text.contains("unstaged"));
}

#[test]
fn scan_treats_dotless_names_as_not_code() {
    let fixture = populated();
    fixture.add_file("c", "not code\n");
    fixture.commit("dotless");
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(read_report(&output, "summary.txt").contains("files tracked 5 scanned 3 not-code 2\n"));
}

#[test]
fn scan_rejects_a_tab_inside_finding_detail() {
    let fixture = populated();
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[("FAKE_CS_WARNINGS", "src/a.rs|1|Rule (bad\t detail)")],
    );
    assert_failure_cleanup(&fixture, &output, 1, "tab");
}

#[test]
fn scan_rejects_a_dangling_output_symlink() {
    let fixture = populated();
    fs::create_dir_all(fixture.root.join("target")).unwrap();
    symlink("missing-report", fixture.root.join("target/report")).unwrap();
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert_failure(&output, 1, "exists");
    assert!(fixture.root.join("target/report").is_symlink());
    assert_no_scratch(&fixture);
}

#[test]
fn scan_resolves_a_commit_and_a_bare_tree() {
    let fixture = populated();
    let commit = fixture.run(&["scan", "--out", "target/commit", "HEAD"]);
    let tree = fixture.run(&["scan", "--out", "target/tree", &fixture.tree("HEAD")]);
    assert!(commit.status.success() && tree.status.success());
    assert_eq!(
        read_report(&commit, "findings.tsv"),
        read_report(&tree, "findings.tsv")
    );
    assert!(read_report(&commit, "summary.txt").contains(&format!(
        "commit {}",
        git_output(&fixture.root, &["rev-parse", "HEAD"])
    )));
    assert!(read_report(&tree, "summary.txt").contains("commit -\n"));
}

#[test]
fn scan_without_out_writes_under_target_codescene_count_tree() {
    let fixture = populated();
    let output = fixture.run(&["scan", "HEAD"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let expected = fixture
        .root
        .join("target/codescene-count")
        .join(fixture.tree("HEAD"));
    assert_eq!(report_dir(&output), expected);
}

#[test]
fn scan_without_out_index_writes_under_target_codescene_count_tree() {
    let fixture = populated();
    fixture.add_file("src/staged.rs", "staged\n");
    git(&fixture.root, &["add", "src/staged.rs"]);
    let expected_tree = git_output(&fixture.root, &["write-tree"]);
    let output = fixture.run(&["scan", "--index"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let expected = fixture
        .root
        .join("target/codescene-count")
        .join(expected_tree);
    assert_eq!(report_dir(&output), expected);
}

fn assert_failure_cleanup(
    fixture: &Fixture,
    output: &std::process::Output,
    code: i32,
    needle: &str,
) {
    assert_failure(output, code, needle);
    assert!(!fixture.root.join("target/report").exists());
    assert_no_scratch(fixture);
}

fn failure_case(mode: &str, needle: &str) {
    let fixture = populated();
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[("FAKE_CS_MODE", mode)],
    );
    assert_failure_cleanup(&fixture, &output, 1, needle);
}

#[test]
fn scan_refuses_an_unpinned_cs_build() {
    let fixture = populated();
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[("FAKE_CS_VERSION", "cs version other")],
    );
    assert_failure_cleanup(&fixture, &output, 1, "pinned");
}
#[test]
fn scan_fails_when_cs_writes_to_stderr() {
    failure_case("stderr", "stderr");
}
#[test]
fn scan_fails_when_cs_exits_non_zero() {
    failure_case("exit", "exited");
}
#[test]
fn scan_fails_when_a_scanned_file_has_no_score_line() {
    failure_case("missing-info", "info line");
}
#[test]
fn scan_fails_on_a_line_of_unknown_kind() {
    failure_case("stray", "unknown");
}
#[test]
fn scan_fails_on_a_finding_for_an_unlisted_path() {
    failure_case("foreign", "unlisted");
}

#[test]
fn scan_fails_on_a_malformed_score() {
    failure_case("malformed-score", "unknown CodeScene output line");
}

#[test]
fn scan_fails_on_a_tracked_symlink_with_a_code_extension() {
    let fixture = populated();
    symlink("a.rs", fixture.root.join("src/link.rs")).unwrap();
    fixture.commit("symlink");
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert_failure_cleanup(&fixture, &output, 1, "symlink");
}

#[test]
fn scan_fails_on_a_code_path_cs_would_read_specially() {
    let fixture = populated();
    fixture.add_file("src/a:b.rs", "bad\n");
    fixture.commit("special-path");
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert_failure_cleanup(&fixture, &output, 1, "specially");
}

#[test]
fn scan_fails_on_a_tree_without_code_files() {
    let fixture = Fixture::new();
    fixture.add_file("docs/x.md", "docs\n");
    fixture.commit("docs");
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert_failure_cleanup(&fixture, &output, 1, "no supported");
}

#[test]
fn scan_matches_extensions_case_insensitively() {
    let fixture = populated();
    fixture.add_file("src/UP.RS", "upper\n");
    let commit = fixture.commit("upper");
    let log = fixture.temp.path().join("upper.log");
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", &commit],
        &[("FAKE_CS_ARGS_LOG", log.to_str().unwrap())],
    );
    let log_text = fs::read_to_string(log).unwrap();
    assert!(log_text.contains("UP.RS"));
    assert!(log_text.contains("content=upper"));
    assert!(read_report(&output, "scores.tsv").contains("src/UP.RS\t9.50\n"));
}

#[test]
fn scan_fails_on_a_tracked_submodule_with_a_code_extension() {
    let fixture = populated();
    let object = git_output(&fixture.root, &["rev-parse", "HEAD"]);
    let cacheinfo = format!("160000,{object},src/sub.rs");
    git(
        &fixture.root,
        &["update-index", "--add", "--cacheinfo", cacheinfo.as_str()],
    );
    let output = fixture.run(&["scan", "--out", "target/report", "--index"]);
    assert_failure_cleanup(&fixture, &output, 1, "symlink or submodule");
}

#[test]
fn scan_refuses_an_existing_output_directory() {
    let fixture = populated();
    fs::create_dir_all(fixture.root.join("target/report")).unwrap();
    let output = fixture.run(&["scan", "--out", "target/report", "HEAD"]);
    assert_failure(&output, 1, "exists");
    assert!(fixture.root.join("target/report").is_dir());
    assert_no_scratch(&fixture);
}
#[test]
fn scan_unknown_revision_is_an_error() {
    let fixture = populated();
    let output = fixture.run(&["scan", "--out", "target/report", "missing"]);
    assert_failure_cleanup(&fixture, &output, 1, "revision");
}
#[test]
fn scan_option_like_revision_is_a_usage_error() {
    let fixture = populated();
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "-bad"],
        &[("FAKE_CS_VERSION", "cs version other")],
    );
    assert_failure_cleanup(&fixture, &output, 2, "usage");
}

#[test]
fn scan_ignores_an_inherited_git_environment() {
    let fixture = populated();
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init", "-q"]);
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", "HEAD"],
        &[
            ("GIT_DIR", other.path().join(".git").to_str().unwrap()),
            (
                "GIT_INDEX_FILE",
                other.path().join("index").to_str().unwrap(),
            ),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(read_report(&output, "summary.txt").contains(&fixture.tree("HEAD")));
}

#[test]
fn scan_with_a_rules_file_reports_raw_findings_and_what_the_rules_change() {
    let fixture = populated();
    fixture.add_file(".codescene/code-health-rules.json", "{}\n");
    let commit = fixture.commit("rules");
    let warnings = "src/a.rs|10|Keep\nsrc/a.rs|2|Suppress me (detail)";
    let add = "src/a.rs:3: Added";
    let log = fixture.temp.path().join("rules.log");
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", &commit],
        &[
            ("FAKE_CS_WARNINGS", warnings),
            ("FAKE_CS_SUPPRESS", "Suppress"),
            ("FAKE_CS_ADD", add),
            ("FAKE_CS_ARGS_LOG", log.to_str().unwrap()),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let report = report_dir(&output);
    assert_eq!(
        read_report(&output, "findings.tsv"),
        "src/a.rs\t2\tSuppress me\tdetail\nsrc/a.rs\t10\tKeep\t\n"
    );
    assert_eq!(
        read_report(&output, "suppressed.tsv"),
        "src/a.rs\t2\tSuppress me\tdetail\n"
    );
    assert_eq!(
        read_report(&output, "added-by-rules.tsv"),
        "src/a.rs\t3\tAdded\t\n"
    );
    assert_eq!(
        read_report(&output, "summary.txt"),
        format!(
            "tree {}\ncommit {}\ncs {}\nrules ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356\nfiles tracked 5 scanned 3 not-code 2\nfindings 2\nafter-rules 2\nsuppressed 1\nadded-by-rules 1\ncategory src 2 tests 0 other 0\nfindings-sha256 173758027d3ba9cc60586d15ecef8764ae80bf5bd9aeed0d701519432e168feb\n\nrule\tsrc\ttests\tother\ttotal\nKeep\t1\t0\t0\t1\nSuppress me\t1\t0\t0\t1\ntotal\t2\t0\t0\t2\n",
            fixture.tree(&commit),
            commit,
            pinned()
        )
    );
    assert!(report.join("findings-after-rules.tsv").exists());
    let log_text = fs::read_to_string(log).unwrap();
    assert_eq!(log_text.matches("rules=absent").count(), 1);
    assert_eq!(log_text.matches("rules=present").count(), 1);
    assert_no_scratch(&fixture);
}

#[test]
fn scan_fails_when_the_rules_file_is_invalid() {
    let fixture = populated();
    fixture.add_file(".codescene/code-health-rules.json", "{}\n");
    let commit = fixture.commit("rules");
    let output = fixture.run_with_env(
        &["scan", "--out", "target/report", &commit],
        &[("FAKE_CS_RULES", "bad")],
    );
    assert_failure_cleanup(&fixture, &output, 1, "rules");
}

#[test]
fn scan_killed_by_term_removes_its_work_directory_and_its_cs_child() {
    let fixture = populated();
    let pid_file = fixture.temp.path().join("cs.pid");
    let mut child = Command::new(&fixture.script)
        .args(["scan", "--out", "target/report", "HEAD"])
        .current_dir(&fixture.root)
        .env(
            "PATH",
            format!(
                "{}:{}",
                fixture.fake_bin.display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("FAKE_CS_MODE", "hang")
        .env("FAKE_CS_PID_FILE", &pid_file)
        .spawn()
        .unwrap();
    let mut pid_text = None;
    for _ in 0..600 {
        if let Ok(text) = fs::read_to_string(&pid_file)
            && text.bytes().filter(|byte| *byte == b'\n').count() == 2
        {
            pid_text = Some(text);
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let pid_text = pid_text.expect("fake cs pid file did not get two lines within 30 seconds");
    let pids = pid_text.lines().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(pids.len(), 2);
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let _ = child.wait();
    thread::sleep(Duration::from_millis(300));
    for pid in pids {
        let alive = Command::new("kill")
            .args(["-0", &pid])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "scan process remains: {pid}");
    }
    assert_no_scratch(&fixture);
}
