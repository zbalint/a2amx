# Spec 3j48: a reproducible full-tree CodeScene count script

## 0. Status

LOCKED. Context id `a2amx-codescene-count-3j48-2026-12-10`. Location: main checkout, branch `develop`, from the commit that
holds this spec. Requested by the owner through Majel (m_12435, m_12437).

Scope (create): `scripts/codescene-count.sh`, `tests/codescene_count/main.rs`, `tests/codescene_count/scan.rs`,
`tests/codescene_count/compare.rs`. Scope (edit): this spec's own review record. Does not touch: `scripts/prepush-fast.sh`,
`scripts/prepush-sonar.sh`, `.github/` (its `CODESCENE_BUILD` is only cross-referenced from a script comment), `AGENTS.md`, `Cargo.toml`, `src/`, `.codescene/` (no rules file is created), any
existing test. Public seam: the script's command line and the files it writes, run by the tests against a fake `cs`.

## 1. Why

The whole-tree CodeScene count has no recipe. The Dec 9 figure (774) and the Dec 10 figure (801) came from two different
ad hoc methods, so only the `src` share was comparable. The owner wants a checked-in script that counts findings the same
way every time, so a baseline can be taken before each CodeScene refactor spec is locked and a candidate tree compared to
it after testing, before the commit. This is a workflow tool: it changes no production behaviour, hook or CI gate, and
adds no zero-increase rule.

Design points settled before drafting (owner message m_12435, m_12437):

- The input is an explicit revision or the staged index, never the working tree. The index is turned into a tree with
  `git write-tree`, so the exact staged candidate is scanned without a temporary commit.
- The scan runs on an isolated export of that tree, so untracked files, local edits and ignored files cannot change the
  count.
- The `cs` build is pinned in the script. A different build fails the run, so a count never silently moves with a CLI
  update (1.0.60 is available today and is deliberately not used).
- Raw findings are reported with the tree's own `.codescene/code-health-rules.json` left out. When the tree holds one, a
  second run with it gives the findings after owner-approved rules, and the difference is listed apart as suppressed.
  No such file exists today, so today the second run does not happen.
- A partial or doubtful result is an error, not a smaller number: nothing is written to the output directory unless the
  whole run passed every check below.

The first scan under this script is a new baseline. Earlier figures used other file sets (for instance `git ls-files '*.rs'`
only, or a dirty working tree), so they are not comparable; `docs/cs-false-positive-candidates.md:5` keeps its old figure and
method as written.

Alternatives rejected: a Rust subcommand (the tool wraps an external CLI and has no place in the shipped binary); parsing
`cs delta` JSON (it reports changes against a base, not the full tree); comparing by line number (an unrelated edit moves
every line, so the comparison keys on path and rule).

## 2. Claims

Probed on 2026-12-10 at `0859f93` with `cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)`, in an export made
with `git archive HEAD | tar -x` plus `git init`.

| Claim | Where | How verified |
| --- | --- | --- |
| `cs version` prints `cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)` then `Built on Linux amd64 at 2026-11-09`; with `CS_DISABLE_VERSION_CHECK=1` there is no update notice | `cs version` | probed |
| `cs check --null --file-list F` reads NUL-separated paths and gives the same output as the newline form | `cs check --help`, sha256 of both outputs equal | probed |
| One run over all 344 supported tracked files takes about 4 s, exits 0 and leaves stderr empty | export of `0859f93` | probed |
| Output is `info: PATH:1: Code health score: D.DD` once per file plus `warn: PATH:LINE: MESSAGE` per finding, and nothing else (344 `info`, 800 `warn`, 0 other lines) | same run | probed |
| Every `warn` message matches `[A-Za-z, ]+( \(.*\))?`, so the rule is the text before the first ` (`; 15 distinct rules occur ("Deep, Nested Complexity" holds a comma) | same run | probed |
| Two runs on the same export give byte-identical output | sha256 of two runs equal | probed |
| `cs` prints results on stdout and errors on stderr; an unsupported extension or a missing file is an `error:` line on stderr and a non-zero exit (2 with a mixed list, 1 for a lone unsupported file) | probe with `.md`, `Cargo.toml`, `LICENSE`, a missing path | probed |
| `cs` accepts paths outside a git repository but prints a Java stack trace for `git execution failed`; inside a fresh `git init` directory (no commit) stderr stays empty | probe | probed |
| `.codescene/code-health-rules.json` in the current directory's git repository is applied by `cs check`, whether tracked or not; a rule set with weight 0.0 removed that rule's `warn` lines and moved the score from 9.68 to 10.00 | probe with `Excess Number of Function Arguments` | probed |
| The supported extensions are `.kt .pl .emx .cljc .psd1 .ex .py .pyi .tsx .go .cpp .vue .rs .jsx .groovy .exs .js .dart .c .pm .h .tgr .php .cc .rb .vb .brs .m .swift .cls .hh .java .efx .ts .sj .erl .ps1 .cljs .ipp .cxx .psm1 .clj .trigger .mjs .mm .hxx .scala .bs .cs .hpp .tcl` | the `Unsupported file-type` error text | probed |
| The tree has 726 tracked files, all mode 100644 or 100755 (no symlink, no submodule); 344 have a supported extension (338 `.rs`, 5 `.mjs`, 1 `.ts`) | `git ls-files -s`, extension count | probed |
| The repo has no `.codescene/` directory and no `.codescene/code-health-rules.json` | `ls .codescene` | probed |
| `target/` is gitignored; AGENTS.md puts scratch under `target/` | `git check-ignore target`; `AGENTS.md` "Scratch files" | probed, read |
| The existing CodeScene step is `scripts/prepush-fast.sh` lines 71-100 (`cs delta` from the merge-base, advisory); this spec leaves it alone | `scripts/prepush-fast.sh` | read |
| No test in the repo runs a script under `scripts/`, and `shellcheck` is installed at `/usr/bin/shellcheck` but is not run by CI | `rg 'shellcheck' .github scripts AGENTS.md` found nothing; `command -v shellcheck` | probed |
| Integration tests in a directory use `tests/<name>/main.rs` with `mod` files and `tempfile` | `tests/auto_confine/main.rs`; `Cargo.toml:31` | read |
| `cs check --file-list` reads `a:b.rs` as `REV:PATH` (rc 2, a git error) and expands glob characters (`g[1].rs` was scanned as `g1.rs`); a path with a space and an uppercase `.RS` extension work; an absolute work-directory name does not change scores (relative path only) | consultant probes, 2026-12-10 | probed (by the consultant) |
| `git write-tree` honours `GIT_INDEX_FILE`; `git archive`, `ls-tree` and `rev-parse` read the object store only | git documentation | read |

## 3. The script: `scripts/codescene-count.sh`

Bash, `set -euo pipefail`, `shellcheck` clean (no directive comments). It runs from the root of the repository that holds
the script (`cd "$(dirname "$0")/.."`; a relative `--out` is resolved from there), and starts with
`unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE` so an inherited environment cannot redirect any `git` or `cs` call (the
`--index` input is therefore the repository's own `.git/index`; the script is not meant to run inside a hook). It needs
`git`, `cs`, `tar`, `awk`, `sort`, `comm`, `sha256sum`, `mktemp`, `timeout` on `PATH` (a missing tool exits 1 with
`missing tool: NAME`, as `prepush-fast.sh` does). Comments say why, in the density of `prepush-fast.sh`. A comment next to
`PINNED_CS` says the same build is pinned in `.github/workflows/ci.yml` (`CODESCENE_BUILD`) and that both move together.

### 3.1 Command line

```
scripts/codescene-count.sh scan [--out DIR] (REV | --index)
scripts/codescene-count.sh compare BASE_DIR CANDIDATE_DIR
```

Exit status: 0 success, 1 any failure (one `codescene-count: ...` line on stderr naming the cause), 2 a usage error (usage
text on stderr; a REV that starts with `-` is a usage error). `scan` writes only the absolute path of the report directory
on stdout. `compare` writes its report on stdout.

### 3.2 `scan`

Steps, in this order; a failure at any step exits 1 and leaves the output directory absent and the work directory removed.
`trap` removes the work directory on `EXIT`; on `INT` or `TERM` it first kills the `cs` child (the `timeout` process group),
so a killed script leaves no scan running in a deleted directory.

1. **Pin.** `CS_DISABLE_VERSION_CHECK=1 cs version`, first line, must equal the constant
   `PINNED_CS='cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)'`. Anything else fails with both strings.
2. **Tree.** `REV` resolves with `git rev-parse --verify --quiet "$REV^{tree}"`; `--index` runs `git write-tree`, which
   fails on an unmerged index, writes the missing tree objects into `.git/objects` (loose, unreferenced, removed by a later
   `git gc`), needs a writable object store, and never changes the index. The commit is
   `git rev-parse --verify --quiet "$REV^{commit}"`, or `-` for `--index` or a bare tree. A failed lookup is an error under
   `set -e`, not an empty value.
3. **Output directory.** `--out DIR`, default `target/codescene-count/<tree>`. It fails if DIR exists at all. The report is
   built in the work directory and moved to DIR only after step 8, so DIR is never partial (the work directory is under
   `target/` of the same repository; an `--out` on another filesystem is copied, not renamed, and may be left partial by a
   kill: a `// shortcut:`-style comment says so).
4. **Export.** Work directory `target/scratch/codescene-count.XXXXXX` (`mkdir -p target/scratch`, `mktemp -d`). `git
   archive --format=tar "$tree" | tar -x -C WORK/checkout`, then `git init -q` there (without it `cs` prints a stack
   trace), then delete `WORK/checkout/.codescene/code-health-rules.json` if present, so the first run is raw. If the tree
   has the file, `git cat-file blob "$tree:.codescene/code-health-rules.json"` is kept as `WORK/rules.json` and
   `RULES` is its `sha256sum`; otherwise `RULES` is `none`.
5. **Selection.** `git ls-tree -r -z --full-tree "$tree"` gives each entry's mode and path. A path whose extension
   (lower-cased) is in the supported list embedded in the script (the 51 entries of section 2, kept in one array with a
   comment that the list belongs to the pinned build) is:
   - a failure (`cannot scan symlink or submodule PATH`) when the mode is not 100644 or 100755;
   - a failure (`cannot scan PATH: it contains a character cs reads specially`) when it contains one of `:` `*` `?` `[`
     `]` `{` `}` `\`, a tab or a newline (cs reads `a:b.rs` as `REV:PATH` and expands globs even from a file list);
   - otherwise scanned.

   Every other entry counts as `not-code`. Zero scanned files is a failure. The scanned paths are written NUL-separated, in
   `LC_ALL=C` order, to `WORK/files.list`.
6. **Scan.** In `WORK/checkout`: `CS_DISABLE_VERSION_CHECK=1 timeout 900 cs check --null --file-list
   WORK/files.list`, one process, stdout to `WORK/raw.txt`, stderr to `WORK/cs.err`. The run fails if `cs` exits non-zero,
   if `cs.err` is not empty, or on a timeout.
7. **Validate.** Every line of `raw.txt` must be `info: PATH:1: Code health score: N.NN` (`N` one or more digits, as in
   `10.00` and `9.68`) or `warn: PATH:LINE: MESSAGE` with `MESSAGE` matching `[A-Za-z, ]+( \(.*\))?`. Each scanned path
   must have exactly one `info` line; no `info` or `warn` may name another path. The failure names the first offending
   line or path.
8. **Report** (all `LC_ALL=C`). In `WORK/report/`:
   - `cs-output.txt`: `raw.txt` unchanged.
   - `findings.tsv`: one row per `warn` line, `PATH<TAB>LINE<TAB>RULE<TAB>DETAIL`, where `RULE` is `MESSAGE` up to the first
     ` (` and `DETAIL` the rest without the outer parentheses (empty when none); sorted by path, numeric line, rule, detail.
     One row is one finding; a finding is whatever `cs` prints on one `warn` line.
   - `scores.tsv`: `PATH<TAB>SCORE` per scanned file, sorted by path.
   - `summary.txt`, exactly (the `after-rules`, `suppressed` and `added-by-rules` lines appear only when `RULES` is not
     `none`, between `findings` and `category`):

     ```
     tree <40 hex>
     commit <40 hex or ->
     cs <the pinned first line>
     rules <sha256 or none>
     files tracked <T> scanned <S> not-code <N>
     findings <F>
     after-rules <n>
     suppressed <n>
     added-by-rules <n>
     category src <a> tests <b> other <c>
     findings-sha256 <sha256 of findings.tsv>
     <empty line>
     rule<TAB>src<TAB>tests<TAB>other<TAB>total
     <one row per rule, rules sorted>
     total<TAB><a><TAB><b><TAB><c><TAB><F>
     ```

     A path is in `src` when it starts with `src/`, in `tests` when it starts with `tests/`, otherwise in `other`. `T`
     is the count of all tree entries, `S` the scanned files, `N = T - S`. The `category` line and the table count the raw
     findings.
9. **Second run, only when `RULES` is not `none`.** Run `CS_DISABLE_VERSION_CHECK=1 cs rules-config validate --config-path
   WORK/rules.json` (failure fails the run), copy `WORK/rules.json` to `WORK/checkout/.codescene/code-health-rules.json`
   (creating the directory), repeat steps 6 and 7 into `raw-rules.txt`, and add `findings-after-rules.tsv` (same format
   and sort). `suppressed.tsv` holds the rows of `findings.tsv` that are not in `findings-after-rules.tsv` and
   `added-by-rules.tsv` the rows of `findings-after-rules.tsv` that are not in `findings.tsv` (a rules file can lower a
   threshold and so add findings; probed: `function_lines_of_code_warning` at 20 took 74 to 206 over 15 files), both by
   `comm` over copies of the two files sorted as plain lines (`LC_ALL=C sort`), because `comm` needs whole-line order and
   `findings.tsv` is sorted by numeric line. The three counts go on the summary lines above. Neither list fails the run.
10. **Publish.** `mkdir -p` the parent of DIR, `mv` the report to DIR, print DIR as an absolute path.

Report files carry no date, host, path of the work directory or output directory, so two runs on one tree are byte-identical.

### 3.3 `compare`

`compare BASE_DIR CANDIDATE_DIR` reads the two `summary.txt` and `findings.tsv`. It fails (exit 1, naming the field) when
the `cs` lines differ ("not comparable") or a directory lacks either file. The `rules` lines may differ (comparing the
tree before and after a rules file is a normal use) and are printed. Otherwise it prints to stdout, with one empty line
between sections:

```
base <tree> <commit> rules <rules>
candidate <tree> <commit> rules <rules>

category<TAB>base<TAB>candidate<TAB>delta
src<TAB><n><TAB><n><TAB><+n|-n|0>
tests<TAB>...
other<TAB>...
total<TAB>...

changed<TAB>path<TAB>rule<TAB>base<TAB>candidate<TAB>delta
changed<TAB><path><TAB><rule><TAB><n><TAB><n><TAB><+n|-n>      (only keys whose counts differ, sorted)

added<TAB>path<TAB>line<TAB>rule<TAB>detail
added<TAB><path><TAB><line><TAB><rule><TAB><detail>             (every candidate row of each key whose count rose)
```

The key is path and rule, counted with multiplicity; line numbers are not compared, so an edit that only moves a finding
shows nothing. A key that rose from 2 to 3 lists all three candidate rows. With no differences the `changed` and `added`
sections hold only their header line. The comparison is of raw findings only, whatever the `rules` lines say.

## 4. Tests: `tests/codescene_count/`

`main.rs` holds the helpers. A fixture repo in a tempdir: `git init`, the script copied into `fixture/scripts/` (the script
scans the repository that holds it, so the tests never run the checkout's copy), files committed with `-c user.name` and
`-c user.email` and fixed `GIT_AUTHOR_DATE` / `GIT_COMMITTER_DATE`, so tree and commit shas are stable. A fake `cs` written as
a bash script into a tempdir placed first on `PATH`, and a `run` helper that runs the fixture's script with that `PATH`. The
fake: `cs version` prints the pinned line (a literal in the test) unless `FAKE_CS_VERSION` overrides it; `cs check --null
--file-list F` prints `info: P:1: Code health score: 9.50` for every path in `F` and then the lines of `$FAKE_CS_WARNINGS`
(`path|line|message`) whose path is in `F`; `FAKE_CS_MODE` selects `stderr` (writes a line to stderr), `exit` (exit 3),
`missing-info` (omits one info line), `stray` (adds a `note: x` line), `foreign` (a warn for an unlisted path), `hang`
(sleeps 60 s); `FAKE_CS_ARGS_LOG` receives the arguments, the working directory and a copy of the list file's contents (the
list is deleted with the work directory); if `.codescene/code-health-rules.json` exists in the working directory the fake
drops warnings whose message starts with `$FAKE_CS_SUPPRESS` and, for `FAKE_CS_ADD`, adds that one extra warning;
`cs rules-config validate` exits 0 unless `FAKE_CS_RULES=bad`. `scan.rs` and `compare.rs` hold the tests below, each named
for what it pins.

`scan.rs`:

1. `scan_writes_sorted_findings_and_category_totals`: a fixture with `src/a.rs`, `tests/b.rs`, `tools/c.mjs`, `docs/x.md` and
   five warnings in shuffled order, including lines 9 and 10 of one path (so a text sort of lines is caught), gives an exact
   `summary.txt` and `findings.tsv` (literals), with `files tracked 4 scanned 3 not-code 1`.
2. `two_scans_of_one_tree_are_byte_identical`: two `--out` directories hold the same file names and bytes.
3. `scan_passes_only_supported_regular_files_to_cs`: the args log shows `--null --file-list`, the list holds exactly the
   three code paths in C-locale order, and the working directory is not the fixture's repository root.
4. `scan_ignores_working_tree_edits_and_untracked_files`: an uncommitted edit and an untracked `.rs` do not change the result.
5. `scan_index_uses_the_staged_tree_and_records_no_commit`: a staged new file shows in the output with `commit -` and the staged
   tree sha; an unstaged edit does not.
6. `scan_resolves_a_commit_and_a_bare_tree`: `HEAD` and `HEAD^{tree}` give the same findings; the first has the commit sha.
7. `scan_refuses_an_unpinned_cs_build`, `scan_fails_when_cs_writes_to_stderr`, `scan_fails_when_cs_exits_non_zero`,
   `scan_fails_when_a_scanned_file_has_no_score_line`, `scan_fails_on_a_line_of_unknown_kind`,
   `scan_fails_on_a_finding_for_an_unlisted_path`, `scan_fails_on_a_tracked_symlink_with_a_code_extension`,
   `scan_fails_on_a_code_path_cs_would_read_specially` (a tracked `src/a:b.rs`), `scan_fails_on_a_tree_without_code_files`:
   each asserts exit 1, the cause on stderr, and that neither the output directory nor `target/scratch/codescene-count.*`
   remains in the fixture.
8. `scan_refuses_an_existing_output_directory`, `scan_unknown_revision_is_an_error`, `scan_option_like_revision_is_a_usage_error`
   (exit 2).
9. `scan_ignores_an_inherited_git_environment`: with `GIT_DIR` and `GIT_INDEX_FILE` pointing at another repository the result is
   that of the named tree.
10. `scan_with_a_rules_file_reports_raw_findings_and_what_the_rules_change`: the fixture commits
    `.codescene/code-health-rules.json`; the fake drops the `FAKE_CS_SUPPRESS` rule and adds one `FAKE_CS_ADD` finding when the
    file is present (chosen so the suppressed rows sort differently as text than by numeric line); `findings.tsv` holds the raw
    rows, `suppressed.tsv` and `added-by-rules.tsv` the differences, `summary.txt` the three counts and a sha256 on the `rules`
    line, and the fake sees the rules file only in the second run; `FAKE_CS_RULES=bad` fails the run.
11. `scan_killed_by_term_removes_its_work_directory_and_its_cs_child`: with `FAKE_CS_MODE=hang`, `SIGTERM` to the script leaves
    no `target/scratch/codescene-count.*` and no running fake `cs`.

`compare.rs`: `compare_reports_category_and_rule_deltas_and_the_added_findings` (exact stdout for two scans),
`compare_ignores_line_moves` (same key, other lines, no change), `compare_of_equal_reports_has_no_changed_or_added_rows`,
`compare_accepts_reports_whose_rules_differ_and_prints_both`, `compare_refuses_reports_from_different_cs_builds` and
`compare_refuses_a_missing_report_file`.

Literals are written in the tests, not recomputed. The tests need no network, no licence and no real `cs`; they need `bash`,
`git`, `timeout` and `sha256sum`, which the CI runner has, so the new target also runs in CI's `cargo test`.

## 5. Out of scope

- Any change to `scripts/prepush-fast.sh`, `scripts/prepush-sonar.sh`, CI, hooks or AGENTS.md. Making the checkpoints a rule
  (before each CodeScene refactor spec locks, and after testing before the commit) is a workflow decision for the owner;
  until then the architect runs them voluntarily and records the numbers in the spec's review record.
- Creating `.codescene/code-health-rules.json` or deciding any false positive.
- A new `cs` version, JSON output, per-function identity across edits, trend storage.
- `shellcheck` or a script test in CI.

## 6. Acceptance

All items are post-implementation checks (the script does not exist yet); the judges are named.

1. `cargo test --test codescene_count` passes, 0 failed (judge: the architect, fresh). Every test is new and passes on
   the first run once the script exists; there is no red phase against the old tree (the script does not exist before).
   The developer shows each test failing against a stub script that exits 0 and writes nothing.
2. `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`, full `cargo test` (judge: the architect, fresh,
   under the memory guard).
3. `shellcheck scripts/codescene-count.sh` exits 0 with no output (judge: the architect).
4. Real `cs`, same SHA twice (judge: the tester and then the architect, not the developer): from the commit that holds the
   implementation, `S=$(git rev-parse HEAD)`; `scripts/codescene-count.sh scan --out target/scratch/3j48-a $S` and again with
   `--out target/scratch/3j48-b`; `diff -r target/scratch/3j48-a target/scratch/3j48-b` prints nothing; `summary.txt` holds
   `cs cs version 1.0.58 (...)`, `rules none`, `scanned` equal to the count of tracked `.rs`/`.mjs`/`.ts` files, and the
   `total` row equals the number of `warn:` lines in `cs-output.txt` (`grep -c '^warn:'`). The run takes under a minute.
5. `scan --index` with one staged edit to a Rust file, then `compare` of that report against the `HEAD` report, prints only that
   file's keys (judge: the tester).
6. The tester's mutation pass on the script (isolated, scratch snapshot, bounded as in AGENTS.md): mutants include skipping the
   pin check, ignoring `cs` stderr, dropping the per-file info-line check, scanning the working tree instead of the exported tree,
   not removing the tree's rules file from the raw run, sorting by line as text, counting `not-code` wrongly, dropping the
   `GIT_DIR` unset, publishing before validation, feeding `findings.tsv` unsorted to `comm`, dropping the special-character
   path check, not killing the `cs` child on `TERM`, failing `compare` on differing `rules` lines, and comparing line numbers in
   `compare`; each is killed by a named test.
7. Placement check (judge: the architect's design read): the script is one file with one function per step, no step is
   duplicated between `scan` and `compare`, and it is understandable without this spec.

No flaky test is known. The tests create their own git repositories with fixed `user.name`/`user.email` set by `-c` flags,
so they do not depend on the host git configuration.

## 7. Placement

`scripts/` holds the repo's maintenance scripts (`prepush-*.sh`, `install.sh`); this is another. The tests live under
`tests/codescene_count/` because the script has a command line contract worth pinning; the fake `cs` keeps them hermetic.

## Amendment 1 (BLOCKED, developer: compare output for equal reports)

Section 3.3 says that with no differences the `changed` and `added` sections hold only their header line; section 4 named the
test `compare_of_equal_reports_is_empty`, which reads as empty output. The contradiction is real (two statements of one
behaviour, gate step 7 missed it). Ruling: section 3.3 governs. For equal reports `compare` prints the two header lines, the
`category` block with every delta `0`, then the `changed` header line and the `added` header line, separated by one empty line
each, and nothing else. The test is renamed `compare_of_equal_reports_has_no_changed_or_added_rows` and pins that exact stdout
(literal). Everything else in the spec stands.

## Amendment 2 (BLOCKED, developer: real `cs` prints `Code health score: N/A`)

Section 3.2 step 7 allowed only `N.NN` as the score. The real pinned `cs` prints `Code health score: N/A` for a file with
nothing it can score (a fixture holding only comments or attributes): 10 of the 344 files at `0859f93`, for example
`.semgrep/tests/terminal-types-outside-emulator.rs`, and every other file prints `N.NN`. My probe counted `info` lines and never
looked at the score text, so claim row 4 ("nothing else") was true of the line kinds and false of the score format (gate step 9:
a claim recorded as probed that I had not probed at the level the rule needs). Ruling: step 7 accepts `info: PATH:1: Code health
score: S` where `S` is `N.NN` (one or more digits, a dot, two digits) or the literal `N/A`; `scores.tsv` keeps `S` as printed.
Add to `main.rs` a fake-cs switch `FAKE_CS_NA=<path>` that prints `N/A` for that path, and to `scan.rs` the test
`scan_accepts_a_not_applicable_score_and_keeps_it_in_scores`: one fixture file scored `N/A`, the run succeeds, `scores.tsv`
holds `N/A` for it and a numeric score for the others, `scanned` counts it. Everything else stands.

## Amendment 3 (architect, found at review: the file count in section 2 and acceptance 4)

Section 2 says 344 tracked files have a supported extension (338 `.rs`, 5 `.mjs`, 1 `.ts`) and acceptance 4 says `scanned`
equals the count of tracked `.rs`/`.mjs`/`.ts` files. The developer's real run reports `scanned 345`: one tracked fixture,
`tests/fixtures/frozen_realtime.c`, has a supported extension (`.c`) that my narrower probe did not list. The script's
selection (the 51-extension list) is the definition; the claim and the criterion were too narrow. Corrected statements:

- At `0859f93` plus the spec files, 345 tracked files have a supported extension: 338 `.rs`, 5 `.mjs`, 1 `.ts`, 1 `.c`
  (`git ls-files | grep -ciE '\.(kt|pl|...|tcl)$'` with the extension list of section 2); the 344 `info` lines of the earlier
  probe were that probe's own file list. The 800 `warn` lines are unchanged by the extra file.
- Acceptance 4's `scanned` equals the number of tracked files whose extension (lower-cased) is in the section 2 list, computed
  by `git ls-files` and `grep -iE` as above, not the `.rs`/`.mjs`/`.ts` count.

## Amendment 4 (architect, recorded at the tester's second pass: statements the implementation settled differently)

Three statements of sections 3.1 and 3.2 differ from the accepted implementation. The implementation is the contract;
the text is corrected:

- Order of `scan`: argument parsing and the option-like-revision usage error (exit 2), then tree resolution, then the
  `cs` pin check, so `scan -bad` exits 2 even where `cs` is missing or unpinned (step 1 pin and step 2 tree swap places;
  for `--index` the tree object is written before the pin check, which only adds objects to the object database).
- Signals: on `INT` or `TERM` the script sends `TERM` to the one child it started (`timeout`, which is the `cs` run's
  parent and forwards the signal to `cs`), waits for it, then removes the work directory. It does not signal a process
  group. The test pins that the recorded `timeout` and `cs` pids are gone and the scratch directory is removed.
- Publication uses `mv -T` (output absent before the move; a directory that appears in between is not entered).

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester
(omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 2 BLOCKED (amendments 1 and 2), 2 architect amendments (3 and
4). Spec commits 47e6d3c (lock), a4c592b, fb30dab, 0aa9ae6, b63bb05. Scope grew by `docs/verification-debt.md` (three
rows below), the ledger the AGENTS.md verification standard requires, and by `tests/codescene_count/fake_cs.sh` (the fake `cs`
as its own shell file, see the last table row).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Five high findings on the first draft (cs `:` and glob handling in `--file-list`, path scoring, rules-file threshold adding findings, stderr and exit handling, report layout) and nine further findings | spec rewritten before lock | engineering |
| Lock | architect | Spec stated the same behaviour twice after the rewrite (3.3 headers-only vs a test named `..._is_empty`); gate step 7 not re-run on test names | BLOCKED 1, amendment 1 (a4c592b) | process |
| Implementation | developer (BLOCKED) | Real `cs` prints `Code health score: N/A` for 10 of 344 files; my probe counted `info` lines and never read the score text | amendment 2 (fb30dab): `N.NN` or `N/A`; lesson: probe a format regex against every real output line | process (architect miss) |
| Architect review | architect | Spec counted 344 supported files; a tracked `tests/fixtures/frozen_realtime.c` makes it 345 | amendment 3 (0aa9ae6) | process (architect miss) |
| Architect review | architect | `scan --index` without `--out` wrote to `target/codescene-count/unknown` (default derived from `rev-parse "--index^{tree}"`); `compare` had five copies of the delta formatting and one awk launch per finding | developer fixes F1 and F2, new tests for both default paths | engineering |
| Tester pass 1 | tester | Mutants M15 (score format), M19 (uppercase extension), M23 (summary counted after-rules findings) survived; the working-directory assertion could never match (`\\n` literal); working-tree and `--index` tests pinned only tree selection because the fake never read file content; N/A, rules and failure tests asserted less than the spec says; option-like revision checked after the `cs` pin | developer T1 to T10: new tests, fake `cs` logs file content and fails on a listed path missing from its cwd, usage check before the pin, extra tests for negative deltas, numeric line order and submodule mode | engineering |
| Tester pass 1 addendum | tester | An export of HEAD instead of the resolved tree was invisible to all tests | closed by the content log and missing-path failure of the fake (probed by a HEAD-export mutant) | engineering |
| Design read | consultant | R1: `compare` printed an empty candidate count and a shifted delta for a finding that disappears (empty awk field collapsed by `IFS=$'\t' read`); no test | fixed with test `compare_reports_a_rule_that_disappears` | engineering (bug) |
| Design read | consultant | R2: compare data passed four times through a tagged C/A stream, a filler column and two read loops | one awk with a mode argument and sort pipes, output byte-identical | engineering |
| Design read | consultant | R3: the `--index` test made its unstaged edit after the scan and never checked the tree sha | edit before the run, tree line equals `git write-tree` | engineering |
| Design read | consultant | F1 category counts unvalidated, F2 dotless names matched as extensions, F3 tab in a finding detail truncates a row, F6 child pid depends on bash, F7 `mv` race, F4 cleanups | all fixed with tests except F4a, F4b, F9 (not done: no gain), F5 (order recorded in amendment 4), F8 (one comment) | engineering |
| Tester pass 2 | tester | N4 (present but invalid category count) survived; amendment text and implementation differed on scan order, signal target and `mv -T` | test `compare_rejects_a_non_numeric_category_count` (red probe by removing the guard); amendment 4 (b63bb05) | engineering, process |
| Tester pass 2 | tester | Deviation: the tester copied a mutated script over the checkout's untracked script for one probe and restored it (sha256 and git status unchanged) | recorded; no tracked file touched | process |
| Developer | developer | One memguard-free smoke wrapper used the wrong awk field and failed its own integer assertion after the diff and count checks passed | corrected and rerun | process |
| Developer | developer | Fake `cs` held as a 75-line shell string in `main.rs` (`write_fake_cs`) | the architect's checkpoint (`scan --index` compared with the base report) listed it as a new Large Method; moved to `tests/codescene_count/fake_cs.sh` via `include_str!`, shellcheck clean | engineering (also clears the finding) |

Mutants: round 1 killed 20 of 23 (M15, M19, M23 closed by tests); round 2 killed all of M1 to M23 and N1 to N3, N5, N6, N9, N10;
N4 killed by the new test; N7 equivalent, N8 no seam, N11 unobservable (three ledger rows in `docs/verification-debt.md`).
No gap remains open. The script writes only under `target/`, touches no delivery, consent or security path.

Fresh checks by the architect on the final tree: `shellcheck` clean, `cargo fmt --check`, `git diff --check`,
`cargo clippy --all-targets -- -D warnings`, full `cargo test` 2055 passed in 75 suites (`codescene_count` 41), real `cs` 1.0.58
scans of one tree twice byte-identical (345 scanned, 800 findings). Design tag: no change here exists to satisfy
CodeScene; the script is a tool, not a refactor.

CodeScene checkpoint (the script's own `scan --index` against the HEAD report at `0aa9ae6`, same `cs` 1.0.58, both rules none):
the candidate tree added 7 findings, all in the new tests (Large Method in `main.rs`, cleared by the fake `cs` extraction; six
Large Assertion Blocks in `scan.rs`). The six assertion-block findings are accepted: the tests assert the exact output
lines of a script, the same shape as the 133 existing findings of this kind, and splitting the asserts to clear the finding
would not read better. They are listed for the owner with the other test findings, not suppressed.
