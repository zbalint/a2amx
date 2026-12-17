# Spec 3j94: confine harness-config tests, shared plan, argv and bubblewrap write-probe fixtures

## 0. Status

LOCKED. Context `a2amx-confine-harness-config-tests-3j94-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `2f94422`.

Scope (may edit): `tests/confine/harness_config.rs` only. Does not touch: any `src/` file, `tests/confine/main.rs` (its `Fixture`, `populate_claude_overlay`, `populate_omp_overlay`, `require_bwrap` stay as they are), the sibling confine test files, `tests/common`, `docs/` (the architect adds the review record and ledger rows).

## 1. Why

CodeScene reports on `tests/confine/harness_config.rs` (732 lines, 13 tests; `target/scratch/base-3j93/findings.tsv`, 490 findings): Low Cohesion at L1, Large Method at L160 (71 lines), L233 (130), L367 (82) and L535 (96), Complex Method at L233 (cc 12). The causes, each probed with `rg -c` on the base file:
- `confine::plan(` appears 20 times: 15 with the same four arguments (`&request, harness, &fixture.cwd, &fixture.host()`) followed by `.expect("..")`, 2 `match .. Ok(_) => panic!(..)` blocks (generic grant, the conflict loop) and 3 with `?` inside the two probe tests against the probe's local `cwd` and `host`; `confine::plan_with_path(` appears 6 times with a `confine::PlanTarget` (5 `.expect(..)`, 1 `match` block, the hide conflict);
- `.windows(` appears 9 times, each searching the wrapped argv for a `--bind`, `--ro-bind` or `--tmpfs` entry for a path, and the path is first turned into text with `to_string_lossy` at the call site;
- `std::fs::canonicalize(<fixture>.home.join(..)).expect("..")` appears 13 times;
- the two real-bubblewrap tests (L160, L535) each build the same temporary home, state, runtime and workspace directories under `CARGO_TARGET_TMPDIR`, the same `Host`, the same `resolve_bwrap` skip-or-fail match, and the same run-a-script-and-read-the-status steps;
- `harness_config_grant_opens_the_own_directory` (130 lines, cc 12) checks the Claude grant order, the Claude data paths, the plain Claude notice and the OMP grant in one body; `harness_config_is_default_for_claude_and_omp` (82 lines) checks four plans for three harnesses.

Alternatives rejected: moving the helpers into `main.rs` (scope; the sibling files repeat the same patterns, a follow-up may move them); a table over the Claude and OMP halves (each half asserts different things and a failure should name its harness); a `Fixture` method for the bubblewrap probe (the shared `Fixture` uses the system temp directory, these tests must stay under `CARGO_TARGET_TMPDIR`).

## 2. Target shape (the consultant attacks this)

File-local imports and fixtures (all private to `harness_config.rs`); `use a2amx::confine::Plan;` is added (`main.rs` imports only `confine::{self, ConfineRequest, Host}`):

- `fn plan_as(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> Plan`: `confine::plan(request, harness, &fixture.cwd, &fixture.host())`, panicking with the request and the error on failure. Replaces the 15 `confine::plan(..).expect(..)` calls on a `Fixture`. The 3 probe-test calls stay inline as `confine::plan(&request, Harness::Claude, &probe.cwd, &probe.host)?`.
- `fn plan_failure(fixture: &Fixture, harness: Harness, request: &ConfineRequest) -> String`: the same call returning the error text, panicking if the plan succeeds, via `.err().expect(..)` (`Plan` has no `Debug`). Replaces the 2 `match` blocks over `confine::plan` (generic grant, conflict loop). The third block uses `plan_with_path` and keeps one inline `.err().expect(..)`.
- `fn plan_on_path(fixture: &Fixture, harness: Harness, request: &ConfineRequest, path: Option<OsString>) -> Plan`: `confine::plan_with_path(request, confine::PlanTarget { harness, cwd: &fixture.cwd, host: &fixture.host() }, path)`, panicking with the request and the error on failure (same style as `plan_as`). Replaces the 5 `.expect(..)` calls; the hide-conflict test keeps its one `plan_with_path` call inline with `.err().expect(..)`, because it needs the error.
- `fn canonical_home(fixture: &Fixture, name: &str) -> PathBuf`: `std::fs::canonicalize(fixture.home.join(name)).expect("canonical home entry")`. Replaces the 10 canonicalize calls whose argument is `<fixture>.home.join(..)` (`rg -c 'canonicalize\([a-z_]+\.home\.join'`); the other 3 (the PATH directory, the Codex root, the Claude root of the hide-conflict test) canonicalize a path created in the test and stay inline.
- `fn wrapped(plan: &Plan) -> Vec<String>`: `plan.wrap(vec!["true".into()])`, expecting success. Replaces the 5 `wrap(vec!["true".into()])` calls.
- `fn bind_position(argv: &[String], flag: &str, path: &Path) -> Option<usize>`: the index of the triple `flag, path, path` (text from `to_string_lossy`). `fn tmpfs_position(argv: &[String], path: &Path) -> Option<usize>`: the index of the pair `--tmpfs, path`. Replace the 9 `windows` searches; the order assertions compare the returned indices.
- `struct WriteProbe { dir: TempDir, claude_root: PathBuf, credentials: PathBuf, settings: PathBuf, cwd: PathBuf, host: Host }` with `fn new(data_dirs: &[&str]) -> anyhow::Result<Self>`: a temporary directory under `CARGO_TARGET_TMPDIR`, `home`, `state`, `runtime`, `workspace`, `home/.claude`, the named data directories under it, the credentials file `old`, the settings file `settings`, `Layout::ensure`, the empty file, `confine::ensure_data_dirs(Harness::Claude, &home)`, and the `Host`. `fn bwrap(what: &str) -> anyhow::Result<Option<PathBuf>>`: `resolve_bwrap(None)`, `Ok(None)` after printing `skipping {what}: {error:#}` (the alternate format, as the base) when `!require_bwrap()`, the error otherwise. `fn run(&self, plan: Plan, bwrap: &Path, script: &str, what: &str) -> anyhow::Result<Option<i32>>`: `with_bwrap`, `wrap(["sh","-c",script])`, run the argv with the context `run real bubblewrap {what}`, return the exit code. The first test passes `["plugins"]`, creates the directory `<dir>/external-hooks` and the `hooks` symlink to it (via `probe.dir.path()`) after `new` (the base created it before `ensure_data_dirs`; `ensure_data_dirs` reads only the data directory list and `hooks` is not in `claude_data`, `rg '"hooks"' src/confine/harness_data.rs` is empty, so the order is unobservable), the second passes `CLAUDE_DATA_DIRS`, a file-level `const` with the 13 names of the base loop.
- `fn grant_plan_with_nested_inputs(fixture: &Fixture) -> (Plan, PathBuf, PathBuf)`: the base setup of the grant test (Claude overlay with credentials, the `ide` directory, `local/bin` under the Claude root as the PATH directory, `harness-config` grant, `unhide ~/.claude/settings.json`), returns the plan, the canonical Claude root and the canonical PATH directory. Two callers.

Test layout (names exactly; 13 base tests minus two split plus eight new = 19):
- Unchanged names, bodies on the fixtures: `harness_config_default_replaces_data_overlays`, `overlay_is_not_planned_over_a_hidden_written_or_unhidden_parent`, `harness_config_default_saves_missing_data_files`, `without_overlays_keeps_the_default_harness_root_bind`, `harness_data_files_are_saved_through_default_root` (on `WriteProbe`), `operator_harness_root_hide_or_unhide_skips_implicit_grant`, `harness_config_grant_refuses_generic_hide_and_unhide`, `harness_config_grant_persists_regular_writes` (on `WriteProbe`), `harness_config_effective_grants_cover_all_harnesses_and_missing_root`, `codex_harness_config_checks_codex_root_not_claude`, `harness_config_hide_conflict_precedes_unhide_conflict`.
- `harness_config_grant_opens_the_own_directory` becomes `harness_config_grant_binds_the_claude_root_before_nested_mounts` (writable root, empty overlay parents, the root bind index smaller than the PATH directory `--ro-bind`, the `ide` `--tmpfs` and the settings `--ro-bind` indices, the PATH directory protected), `harness_config_grant_leaves_claude_data_paths_to_the_root_bind` (the three data paths absent from the argv, the notice naming `(grant harness-config)`), `plain_claude_plan_notes_the_default_harness_config_root` (the plain plan block on a fixture with only `populate_claude_overlay(&fixture, true)`: the base reused the grant fixture with the `ide` and `local/bin` directories, which the plain assertions do not read; its writable-root and empty-overlay assertions repeat `harness_config_default_replaces_data_overlays`, only the notice assertion is new) and `omp_harness_config_grant_opens_the_own_directory` (the OMP block, keeping the data-path absence check and the `agent` directory absence check). The first two use `grant_plan_with_nested_inputs`.
- `harness_config_is_default_for_claude_and_omp` becomes `harness_config_is_default_for_claude` (the implicit plan through `plan_on_path` with `None`, grants empty, the default notice, and the opt-out plan through `plan_as`), `harness_config_stays_writable_for_claude_without_default_hides` (`no_default_hides`: root writable, `ide` not hidden), `harness_config_is_default_for_omp` and `generic_default_plan_succeeds`.

Behaviour preserved: every assertion and literal. Order of effects per test: fixture, filesystem setup, plan, assertions. Declared changes: the `hooks` symlink order in the first probe test (above); `expect` and context texts of the folded calls change (`Claude root`, `OMP wrapper`, the probe's `run real bubblewrap ...` context now carries the test's `what`), assertion messages are kept; `ConfineRequest { ..ConfineRequest::default() }` in the base is written `ConfineRequest::default()`. A skipped probe test prints one `skipping ...` line, as in the base.

## 3. Out of scope

`src/`, `tests/confine/main.rs`, the sibling confine test files, `tests/common`; Low Cohesion if it remains (dispositioned on merit with numbers).

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test confine -- --list`: the base names minus the two split plus the eight new (19 in the file); `cargo test --test confine harness_config -- --nocapture` passes with no `skipping` line on this host (bubblewrap present; a skip is not a pass).
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j93 CAND`: the four Large Methods and the Complex Method cleared; Low Cohesion dispositioned; any added finding dispositioned on merit with evidence (`bind_position(argv, flag, path)` has two `&str` parameters and the `has_bind` String Heavy precedent applies if it trips; Large Assertion Blocks: keep each order assertion next to the index it checks).
- Full `cargo test` once. Tester mutation check (isolated, scratch snapshot, AGENTS.md bounds; inherited `ulimit -u`, `timeout`, `pgrep -c -x a2amx` guard, no inherited `CARGO_TARGET_DIR`): `src/confine` (the harness-config grant: root bind order, implicit grant skipped on operator hide or unhide, effective grants per harness, the Codex root check, the hide-before-unhide conflict order, overlay planning, `without_overlays`) and the fixtures (`bind_position` flag, `WriteProbe` data directories, the `hooks` symlink). Security path: any surviving `src/confine` mutant is a gap that needs the owner's approval.

## 5. Claims

| claim | where | verified |
| --- | --- | --- |
| 20 `confine::plan(` (15 on a `Fixture` with `.expect`, 2 match blocks, 3 probe calls with `?`), 6 `plan_with_path(`, 3 `Ok(_) => panic`, 9 `.windows(`, 13 `canonicalize(`, 5 `wrap(vec!["true"`, 2 `tempdir_in`, 2 `resolve_bwrap`, 3 `with_bwrap` | `tests/confine/harness_config.rs` | probed `rg -c` |
| `Plan` has no `Debug`; `overlay_parents`, `unsaved_files`, `without_overlays` public | `src/confine.rs`, `src/confine/wrap.rs` L273-281 | read |
| `ensure_data_dirs` reads the data directory list only; `hooks` is not named in `harness_data.rs` | `src/confine/harness_data.rs` L346-358 | read, `rg '"hooks"'` |
| `Fixture::new` uses `tempfile::tempdir()` (system temp), the probe tests use `tempdir_in(CARGO_TARGET_TMPDIR)` | `tests/confine/main.rs` L40, base L161 and L536 | read |
| the private `plan_for` and `canon` in `tests/confine/harnesses.rs` belong to another module; new names avoid them | `tests/confine/harnesses.rs` L8-17 | read |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. One architect design amendment after the lock (fix request m_13857, see the table): `WriteProbe` carries the resolved bubblewrap path and a `what` text, `new(data_dirs, what) -> Result<Option<Self>>` resolves bubblewrap last and `run(&self, plan, script)` takes three arguments; this replaces the spec's associated `bwrap` function and its five-argument `run`.

Result: `tests/confine/harness_config.rs` (732 lines, 13 tests to 19): CodeScene 490 to 485, none added. Cleared: four Large Methods and the Complex Method. Low Cohesion remains (see the disposition). The developer's advisory score went 6.93 to 8.81.

Low Cohesion disposition, on merit: the file is 19 behaviour tests of one feature (the harness-config grant and its default for each harness) plus six small fixtures that serve all of them; a split by harness would repeat the fixtures or move them to `main.rs` (out of scope) and would only satisfy the gate. Precedent: row 6 of `docs/cs-false-positive-candidates.md`. Recorded for the owner, not cleared.

Time: developer about 25 min plus a 4 min fix round; tester about 30 min plus a 5 min base-rerun round.

Mutants: developer 3 scratch mutants, all survived (see below); tester 11 valid mutants: 6 killed (Codex removed from the auto grant, operator root filter disabled, harness root not added, data paths not removed, overlay coverage ignored, `bind_position` flag ignored), 5 survived (m05, m07, m08, m10, m11); the WriteProbe skip-path mutant was invalid (stale build), not credited. Survivors, classified:
- m05 (`src/confine/builder.rs` `check_grant_conflicts`, the two checks swapped): survives on the base test file too (17/17). The two checks give the identical text for the same hide, so only a request that fails both with different texts could tell them apart; no test builds one. Class: gap on a security path (error priority only), pre-existing, ledger row, owner approves whether it may stay open.
- m07 (`self.overlay_parents.clear()` removed in `Plan::without_overlays`) and m08 (`file.exists()` inverted in `unsaved_harness_files`): survive the `harness_config` filter on the new and the base file, but the architect's own runs of the whole `confine` binary killed both (m07: `overlay_symlinked_agent::notice_text_is_pinned_after_the_overlays_are_dropped`; m08: four `overlay_symlinked_agent` tests). Not gaps. The tester's grep note that no test pins them was wrong (the pins are in sibling files); the tester's targeted filter was too narrow.
- m10 (`WriteProbe` data directories not created): unobservable, `ensure_data_dirs` creates them; also survives on the base. m11 (`hooks` symlink removed): unobservable, no assertion reads it; also survives on the base. Both ledger rows.
- Architect mutants: `overlay_parents.clear()` removed and `file.exists()` inverted, both killed by the whole `confine` binary and restored by sha256.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | MED: `plan_as` replaced 18 calls, but three of the 20 `confine::plan(` calls use the probe's local `cwd` and `host` with `?`; the real number on a `Fixture` is 15 | corrected; the three stay inline (architect miss, same family as 3j93) |
| Draft review | consultant | MED: `canonical_home` replaced 13 calls, the real number is 10 (three canonicalize a path created in the test) | corrected (architect miss) |
| Draft review | consultant | folded calls change the expect and context texts; skip text must keep `{error:#}`; the `hooks` fixture needs its `external-hooks` directory and a way to reach the temp root; plain-plan test fixture unstated; helper style (`plan_on_path` returning `Result`) differed from `plan_as` | all folded into the spec (architect misses) |
| Implementation | architect | `WriteProbe::run` took five arguments (`self`, plan, bwrap, script, what), CodeScene Excess Number of Function Arguments; the bubblewrap path always travels with the probe | amendment: bwrap and `what` held by the probe, `run` takes plan and script; engineering, not only cs-driven (state that travels together lives in one type) |
| Tester pass | tester | targeted filter `harness_config` classed m07 and m08 as gaps; the whole `confine` binary kills both | architect reran them, killed; no gap |

Change tags: consts, fixtures and splits: engineering (each removes text repeated 5 to 20 times or gives a long test one behaviour). `WriteProbe` argument change: engineering (see above). No cs-driven change.
