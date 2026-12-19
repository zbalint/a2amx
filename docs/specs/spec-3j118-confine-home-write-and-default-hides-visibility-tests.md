# Spec 3j118: home-write ordering test split in two, default-hide visibility test with named helpers

## 0. Status

LOCKED. Context `a2amx-confine-home-write-3j118-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `14e9df9` (pushed; spec 3j117).

Scope (may edit): `tests/confine/grant_writes_and_create.rs` and `tests/confine_show.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, every other test file.

Public test seams, unchanged: `confine::plan`, `Plan::wrap`, `Plan::with_bwrap`, the `a2amx` binary through `Dirs::run`. Behavior-preserving test refactor: every scenario keeps its inputs and asserted values. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j117/findings.tsv` (385 findings): Large Method at `tests/confine/grant_writes_and_create.rs:52` (70 lines, threshold 70) and at `tests/confine_show.rs:349` (79 lines).

- `write_home_is_allowed_and_keeps_hides_on_top` (`grant_writes_and_create.rs:52`) is two independent scenarios on one fixture: (a) a write of the fixture root (an ancestor of home, state, runtime): every hidden path (state dir, runtime, `~/.ssh`, `~/.netrc`) is in `hidden_paths()` and its hide mount comes after the ancestor `--bind` in the wrapped argv; (b) a write of `~` keeps `~/.ssh` and `~/.netrc` hidden and `home` writable. They share only the `~/.netrc` file.
- `confine_default_hides_controls_home_visibility` (`confine_show.rs:349`) runs the same two steps twice: start a confined detached session whose shell script writes `visible` or `hidden` to `out-<name>` depending on `$HOME/.ssh/marker`, then poll that file. Only the name, the flag (`--confine-default-hides=false` for the second) and the expected word differ. Four near-copies are in one 79-line body: two `dirs.run(["new", ..])` calls (the script text differs by the file name), two `common::eventually` polls, and the kill loop.

Alternatives rejected: a table of (name, flag, expected) cases for the visibility test (it is one comparison, hidden against visible, in one test; two helpers say what each step is); splitting that test in two (the second starts a daemon, sessions and a fixture again, doubling a slow bubblewrap test for no new pin); moving `Dirs` construction into `tests/common` (the target-tmp directories are required for bubblewrap and are specific to this one test).

## 2. Target shape

1. `grant_writes_and_create.rs`: `write_home_is_allowed_and_keeps_hides_on_top` is replaced by two tests in its place, each with its own `Fixture` and its own `~/.netrc` write, done before the plan is built (the planner hides only what exists, and the test canonicalizes it):
   - `hides_follow_an_ancestor_writable_bind_in_the_wrapped_argv` (scenario a: `root` canonical, the plan, the `hidden`, `wrapped`, `writable_index` and the four-path loop with `hide_index > writable_index`);
   - `writing_home_keeps_ssh_and_netrc_hidden_and_home_writable` (scenario b). Plain default-harness plan sites in the two tests use the existing `plan_ok(&fixture, request, what)`.
   The count in this file goes 13 to 14. Spec 3bo (`docs/specs/spec-3bo-confine-home-write.md:80`) names the old test; it is a past spec and stays.
2. `confine_show.rs`: two private helpers above the test, each used twice:
   - `fn start_marker_session(dirs: &Dirs, name: &str, extra: &[&str])`: runs `["new", "--detach", "--name", name, "--confine", extra.., "--", "sh", "-c", <script>]` where the script is the one-line `if test -e "$HOME/.ssh/marker"; then echo visible > out-<name>; else echo hidden > out-<name>; fi; sleep 30` with `<name>` substituted by `format!`, and asserts `status.success()` with stderr in the message. The script text and the flags are exactly the old ones.
   - `async fn wait_for_output(dirs: &Dirs, name: &str, expected: &str)`: polls `dirs.project.path().join(format!("out-{name}"))` with `common::eventually` until its trimmed text equals `expected`.
   `wait_for_output` is `async` and awaited; it passes the borrowed `expected` into the `async move` block (`common::eventually` has no `'static` or `Send` bound). Keep `expected` an explicit third argument: in both calls it equals the session name, but it is the pinned literal, and deriving it from `name` would read as a tautology. The test body becomes: build `dirs`, write the `~/.ssh/marker`, spawn the daemon, `start_marker_session(&dirs, "hidden", &[])`, `start_marker_session(&dirs, "visible", &["--confine-default-hides=false"])`, `wait_for_output(&dirs, "hidden", "hidden")`, `wait_for_output(&dirs, "visible", "visible")`, the kill loop unchanged. The `bwrap_available()` early return and the two `eprintln!` lines stay.
3. No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at `grant_writes_and_create.rs:52` (70) and `confine_show.rs:349` (79) | `findings.tsv` | probed |
| 2 | the first test's two scenarios share only `netrc` | `grant_writes_and_create.rs:52-125` | read |
| 3 | `confine_show.rs` has 13 tests; `grant_writes_and_create.rs` 13 | `rg -c` | probed |
| 4 | the two old names occur in `docs/specs` only in past specs (3bo, 3j113, 3j20, 3j77) | `rg -n` over `tests docs` | probed |
| 5 | `Dirs` fields `state`, `project`, `user_home`, `runtime` and `Dirs::run(&[&str]) -> Output` | `tests/common/dirs.rs`, used at `confine_show.rs:355-367` | read |
| 6 | `plan_ok(fixture, request, what)` exists | `tests/confine/main.rs:192` | read |

## 4. Out of scope

`tests/confine/harnesses/wrap.rs:77` (115 lines: an exact expected argv literal; its length is the contract, a candidate false positive to record, not a split); `plan_basics.rs` Large Assertion Blocks; `grants_links_and_env.rs`; Low Cohesion rows; `src/`.

## 5. Acceptance

- `cargo test --test confine` passes twice (286 to 287) and `cargo test --test confine_show` passes twice, with no other suite running (13 tests unchanged; the bubblewrap test runs here, nested bwrap works, and a run that skips for lack of bwrap is reported as such). Known flake: `confine_default_hides_controls_home_visibility` can miss its 10 s daemon-startup deadline under concurrent suite load (specs 3j20 and 3j77 recorded it); a red run is rerun once alone and recorded, not chased; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn write_home_is_allowed_and_keeps_hides_on_top" tests` finds nothing.
- Every expected string, flag and script text of the old tests is present in the new ones (architect compares from `git diff -U0`).
- Whole-tree scan against `target/scratch/cand-3j117`: both Large Method rows cleared, nothing added (the architect runs it).
- Tester mutation pass in a scratch snapshot: the hide mount ordered before the ancestor writable bind; `~/.netrc` or `~/.ssh` no longer hidden under a write of `~`; `--confine-default-hides=false` ignored (the visible session sees nothing) and default hides disabled by default (the hidden session sees the marker), plus mutants the spec does not name. A mutant that needs real bwrap is run only where `bwrap_available()`; the tester says which ran.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity (Gemini Helium Medium); tester OMP openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0. Fix rounds after the first implementation: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | section 2.1 said "the `~/.netrc` write it needs"; a write after the plan, or none, panics at canonicalize | wording now says each test writes `~/.netrc` before the plan is built; `engineering` |
| draft review | consultant | the third argument of `wait_for_output` equals the session name in both calls and could be dropped, making the assertion a tautology | spec states it stays explicit; tester probe (wrong expected word fails) confirmed it is observed |
| draft review | consultant | known 10 s startup-deadline flake of the bwrap test not named in acceptance | acceptance names it and the rerun-once-alone rule; the tester hit it twice and followed the rule |
| draft review | consultant | `harnesses/wrap.rs:77` call: agreed to record, not split | already row 20 of `docs/cs-false-positive-candidates.md`; no new row |
| tester pass | tester | the new ancestor test does not assert the run dir; the mutant "omit mandatory run dir" is killed only by `hides_and_finish_order::mandatory_hides_remain_when_default_hides_are_disabled` | not a survivor; assertion set of the old test kept unchanged |
| tester pass | tester | `ulimit -u` at current+300 not applicable: the confined shell's hard limit is 306 | the `pgrep -c -x a2amx` monitor ran on every mutant; no threshold reached; recorded here |

Times: consultant about 6 min, developer about 20 min over 1 round, tester about 45 min. Scan 385 to 383: Large Method -2 (`grant_writes_and_create.rs`, `confine_show.rs`), nothing added. Tests 286 to 287 in `tests/confine`; `confine_show` unchanged at 13. Mutants: 9 production mutants all killed (6 spec-named, 3 more), 2 vacuity probes. Both changes `engineering`: the first test really was two scenarios, and the helpers replace a copy-paste that differed only in name, flag and expected word. Fresh architect checks: `cargo test --test confine` 287 passed, `cargo test --test confine_show` 14 passed (13 plus one from `mod common`), clippy and fmt clean, no suppressions.
