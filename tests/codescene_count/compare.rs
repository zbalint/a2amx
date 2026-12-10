use super::*;
use std::fs;

fn summary(src: usize, tests: usize, other: usize, rules: &str) -> String {
    let total = src + tests + other;
    format!(
        "tree 1111111111111111111111111111111111111111\ncommit -\ncs {CS}\nrules {rules}\nfiles tracked 4 scanned 3 not-code 1\nfindings {total}\ncategory src {src} tests {tests} other {other}\nfindings-sha256 x\n\nRule\tsrc\ttests\tother\ttotal\nRule\t{src}\t{tests}\t{other}\t{total}\ntotal\t{src}\t{tests}\t{other}\t{total}\n"
    )
}

fn report_fixture(
    name: &str,
    summary: &str,
    findings: &str,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let temp = tempfile::tempdir().expect("report tempdir");
    let dir = temp.path().join(name);
    fs::create_dir_all(&dir).expect("report directory");
    fs::write(dir.join("summary.txt"), summary).expect("summary");
    fs::write(dir.join("findings.tsv"), findings).expect("findings");
    (temp, dir)
}

fn run_compare(base: &std::path::Path, candidate: &std::path::Path) -> std::process::Output {
    let fixture = Fixture::new();
    fixture.run(&[
        "compare",
        base.to_str().unwrap(),
        candidate.to_str().unwrap(),
    ])
}

const CS: &str = "cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)";

#[test]
fn compare_reports_category_and_rule_deltas_and_the_added_findings() {
    let (base_temp, base) = report_fixture(
        "base",
        &summary(1, 1, 0, "none"),
        "src/a.rs\t2\tRule\t\ntests/b.rs\t4\tRule\t\n",
    );
    let (candidate_temp, candidate) = report_fixture(
        "candidate",
        &summary(2, 1, 0, "none"),
        "src/a.rs\t2\tRule\t\nsrc/a.rs\t9\tRule\t\ntests/b.rs\t4\tRule\t\n",
    );
    let output = run_compare(&base, &candidate);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "base 1111111111111111111111111111111111111111 - rules none\ncandidate 1111111111111111111111111111111111111111 - rules none\n\ncategory\tbase\tcandidate\tdelta\nsrc\t1\t2\t+1\ntests\t1\t1\t0\nother\t0\t0\t0\ntotal\t2\t3\t+1\n\nchanged\tpath\trule\tbase\tcandidate\tdelta\nchanged\tsrc/a.rs\tRule\t1\t2\t+1\n\nadded\tpath\tline\trule\tdetail\nadded\tsrc/a.rs\t2\tRule\t\nadded\tsrc/a.rs\t9\tRule\t\n"
    );
    drop((base_temp, candidate_temp));
}

#[test]
fn compare_ignores_line_moves() {
    let summary_text = summary(1, 0, 0, "none");
    let (a_temp, a) = report_fixture("a", &summary_text, "src/a.rs\t2\tRule\t\n");
    let (b_temp, b) = report_fixture("b", &summary_text, "src/a.rs\t99\tRule\t\n");
    let output = run_compare(&a, &b);
    assert!(output.status.success());
    assert!(!stdout(&output).contains("src/a.rs"));
    drop((a_temp, b_temp));
}

#[test]
fn compare_of_equal_reports_has_no_changed_or_added_rows() {
    let summary_text = summary(0, 0, 0, "none");
    let (a_temp, a) = report_fixture("a", &summary_text, "");
    let (b_temp, b) = report_fixture("b", &summary_text, "");
    let output = run_compare(&a, &b);
    assert!(output.status.success());
    assert_eq!(
        stdout(&output),
        "base 1111111111111111111111111111111111111111 - rules none\ncandidate 1111111111111111111111111111111111111111 - rules none\n\ncategory\tbase\tcandidate\tdelta\nsrc\t0\t0\t0\ntests\t0\t0\t0\nother\t0\t0\t0\ntotal\t0\t0\t0\n\nchanged\tpath\trule\tbase\tcandidate\tdelta\n\nadded\tpath\tline\trule\tdetail\n"
    );
    drop((a_temp, b_temp));
}

#[test]
fn compare_reports_a_negative_delta() {
    let summary_text = |total: usize| summary(total, 0, 0, "none");
    let (base_temp, base) = report_fixture(
        "base",
        &summary_text(2),
        "src/a.rs\t1\tRule\t\nsrc/a.rs\t2\tRule\t\n",
    );
    let (candidate_temp, candidate) =
        report_fixture("candidate", &summary_text(1), "src/a.rs\t1\tRule\t\n");
    let output = run_compare(&base, &candidate);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("changed\tsrc/a.rs\tRule\t2\t1\t-1\n"));
    drop((base_temp, candidate_temp));
}

#[test]
fn compare_orders_added_findings_by_numeric_line() {
    let base_summary = summary(0, 0, 0, "none");
    let candidate_summary = summary(2, 0, 0, "none");
    let (base_temp, base) = report_fixture("base", &base_summary, "");
    let (candidate_temp, candidate) = report_fixture(
        "candidate",
        &candidate_summary,
        "src/a.rs\t10\tRule\t\nsrc/a.rs\t9\tRule\t\n",
    );
    let output = run_compare(&base, &candidate);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let nine = text.find("added\tsrc/a.rs\t9\tRule").unwrap();
    let ten = text.find("added\tsrc/a.rs\t10\tRule").unwrap();
    assert!(nine < ten);
    drop((base_temp, candidate_temp));
}

#[test]
fn compare_accepts_reports_whose_rules_differ_and_prints_both() {
    let base_summary = summary(0, 0, 0, "aaa");
    let candidate_summary = base_summary.replace("rules aaa", "rules bbb");
    let (a_temp, a) = report_fixture("a", &base_summary, "");
    let (b_temp, b) = report_fixture("b", &candidate_summary, "");
    let output = run_compare(&a, &b);
    assert!(output.status.success());
    assert!(stdout(&output).contains("rules aaa"));
    assert!(stdout(&output).contains("rules bbb"));
    drop((a_temp, b_temp));
}

#[test]
fn compare_refuses_reports_from_different_cs_builds() {
    let base =
        format!("tree 1111111111111111111111111111111111111111\ncommit -\ncs {CS}\nrules none\n");
    let candidate = base.replace(CS, "cs version other");
    let (a_temp, a) = report_fixture("a", &base, "");
    let (b_temp, b) = report_fixture("b", &candidate, "");
    let output = run_compare(&a, &b);
    assert_failure(&output, 1, "not comparable");
    drop((a_temp, b_temp));
}

#[test]
fn compare_refuses_a_missing_report_file() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let candidate = temp.path().join("candidate");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&candidate).unwrap();
    fs::write(base.join("summary.txt"), "cs x\n").unwrap();

    fs::write(candidate.join("summary.txt"), "cs x\n").unwrap();
    let output = run_compare(&base, &candidate);
    assert_failure(&output, 1, "findings.tsv");
}
#[test]
fn compare_reports_a_rule_that_disappears() {
    let (base_temp, base) =
        report_fixture("base", &summary(1, 0, 0, "none"), "src/a.rs\t1\tRule\t\n");
    let (candidate_temp, candidate) = report_fixture("candidate", &summary(0, 0, 0, "none"), "");
    let output = run_compare(&base, &candidate);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("changed\tsrc/a.rs\tRule\t1\t0\t-1\n"));
    drop((base_temp, candidate_temp));
}

#[test]
fn compare_rejects_a_summary_with_a_missing_category_count() {
    let truncated = "tree 1111111111111111111111111111111111111111\ncommit -\ncs cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)\nrules none\nfiles tracked 1 scanned 1 not-code 0\nfindings 0\n";
    let (base_temp, base) = report_fixture("base", truncated, "");
    let (candidate_temp, candidate) = report_fixture("candidate", truncated, "");
    let output = run_compare(&base, &candidate);
    assert_failure(&output, 1, "category src");
    drop((base_temp, candidate_temp));
}

#[test]
fn compare_rejects_a_non_numeric_category_count() {
    for invalid in ["-1", "abc"] {
        let malformed = summary(0, 0, 0, "none").replace(
            "category src 0 tests 0 other 0",
            &format!("category src {invalid} tests 0 other 0"),
        );
        let (base_temp, base) = report_fixture("base", &malformed, "");
        let (candidate_temp, candidate) = report_fixture("candidate", &malformed, "");
        let output = run_compare(&base, &candidate);
        assert_failure(&output, 1, "category src");
        for field in ["src\t", "tests\t", "other\t", "total\t"] {
            assert!(!stdout(&output).contains(&format!("\n{field}")));
        }
        drop((base_temp, candidate_temp));
    }
}
