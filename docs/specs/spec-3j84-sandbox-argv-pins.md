# Spec 3j84: the sandbox argv tests pin the parent-death flag, the tmpfs root and the resolv bind

## 0. Status

LOCKED. Context `a2amx-sandbox-argv-pins-3j84-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `80ae4a9`. Test-only.

Scope (may be edited): `tests/gateway_up/argv.rs`.
Does not touch: `src/`, `tests/gateway_up/main.rs` and the other children, other specs, `docs/verification-debt.md`.

## 1. Why

The spec 3j83 mutation pass (it ran the `gateway_up` target only) found three survivors in `sandbox_argv` (`src/gateway_launch.rs` L28-95) that survive in the base file as well, so they are gaps in committed tests on the confinement path of the gateway:
- M01: dropping `--die-with-parent` (L30-32) when `die_with_parent` is true: in the `gateway_up` target the only test of the flag (`sandbox_argv_background_omits_die_with_parent`) checks the false case; `tests/gateway_background.rs` `assert_bwrap_flags` (L822-828, called by `gateway_up_bwrap_flags_match_each_launch_mode` L845) checks that the flag is present for the foreground launches under real bubblewrap, but not its position, and it skips without bubblewrap, so a move of the flag (M01b) survives the whole suite and a drop (M01) survives where bubblewrap is missing; the pure test adds the position and needs no bubblewrap;
- M05: changing the root tmpfs target `/` to `/tmp` (L38): the background test's slice ends at `--tmpfs` and never reads the next token;
- M18: dropping the resolv bind (L44-47): the with-external-resolv test checks only paths, `--chdir` and `--remount-ro`.
The verification standard keeps a gap on a security path open only with the owner's approval; this spec closes them instead, with three tests. No production change.

Alternatives rejected: widening the existing background test's slice to six tokens (it names the false case of the flag; the root target is a separate behavior); one test for the three facts (a failing assert would hide the others, and the names say what each pins); a verification-debt ledger entry (a gap on a security path needs the owner's approval to stay).

## 2. Target shape

Three tests added to `tests/gateway_up/argv.rs`, after `sandbox_argv_background_omits_die_with_parent`, each built on `sample_plan()` and `sandbox_argv(&plan, &[])`, no new fixture:
- `sandbox_argv_dies_with_the_parent_when_asked`: `sample_plan()` has `die_with_parent` true; `assert_eq!(&argv[0..3], ["/usr/bin/bwrap", "--die-with-parent", "--unshare-user"])`, the order the background test pins for the false case;
- `sandbox_argv_mounts_tmpfs_over_the_root_then_over_tmp`: `let targets: Vec<&str> = argv.windows(2).filter(|w| w[0] == "--tmpfs").map(|w| w[1].as_str()).collect(); assert_eq!(targets, ["/", "/tmp"]);` the order matters (a second tmpfs over `/` after the binds would wipe them), so it kills M05, M05b, M05c and M05d;
- `sandbox_argv_binds_the_resolv_target_read_only_when_given`: `LaunchPlan { resolv_target: Some(PathBuf::from("/mnt/wsl/resolv.conf")), ..sample_plan() }`; `assert!(argv.windows(3).any(|w| w == ["--ro-bind", "/mnt/wsl/resolv.conf", "/mnt/wsl/resolv.conf"]))`.
Test count: 29 listed to 32 (28 own to 31): nothing removed, exactly these three names added. No existing test or assert changes.

## 3. Expected stays

CodeScene: `argv.rs` is 205 lines at 10.00; the three small tests are expected to add no finding (Code Duplication between tiny tests is possible and stays).

## 4. Acceptance

fmt, clippy, `git diff --check`, `cargo test --test gateway_up` and `A2AMX_REQUIRE_BWRAP=1 cargo test --test gateway_up` (32 listed), `--list` diff against base `80ae4a9` (exactly the three additions), the full suite with a saved log, `cs check` on `argv.rs`, the architect's staged scan against `target/scratch/base-3j83`. Each new test must fail on its mutant and pass on the unmutated tree (a red phase against the mutated source is the check; no red phase on the old tests is possible, they are contract tests that already pass). The tester's mutation pass: M01 (drop `--die-with-parent`), M01b (move it after `--unshare-user`), M05 (`/` to `/tmp`), M05b (drop the root `--tmpfs /` pair), M05c (the second tmpfs target `/tmp` to `/`), M05d (swap the two targets), M18 (drop the resolv bind), M18b (bind it with `--bind`), M18c (bind a different destination), each on `src/gateway_launch.rs` in a scratch snapshot per AGENTS.md; none touches a re-exec path. The tester records build and test seconds per mutant, as in 3j83, and reruns survivors only on the base.

Order of side effects: none; the tests call a pure function.

## 5. Claims

| Claim | Where | How |
| --- | --- | --- |
| M01, M05 and M18 survive in the base | tester REPORT of 3j83, each rerun on `3627385:tests/gateway_up.rs` | probed (tester) |
| `--die-with-parent` is pushed right after the bwrap path, then the three `--unshare-*`, then `--tmpfs /` | `src/gateway_launch.rs` L28-38 | read |
| the root pair is L38 and the second `--tmpfs` pair is `/tmp` (L55-56) | `src/gateway_launch.rs` | read |
| the resolv bind is `--ro-bind <p> <p>` (L44-47) | `src/gateway_launch.rs` | read |
| `argv.rs` is 205 lines, `sample_plan()` has `die_with_parent` true and `resolv_target` None | `tests/gateway_up/argv.rs` | read |
| `tests/gateway_background.rs` L822-828 asserts the flag is present (any position) for the foreground launches under real bubblewrap; no other gateway test names the flag, the root tmpfs target or the resolv bind (the confine wrapper has its own `--die-with-parent` in `src/confine/` and `tests/confine/harnesses/wrap.rs`, a different function) | `rg 'die-with-parent|tmpfs|resolv' tests src`, whole `tests/` including `gateway_background.rs` | probed (a first draft said "only test of the flag"; false, found by the consultant) |

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 (one tester setup BLOCKED, adjudicated without a spec change).

Result: three tests added to `tests/gateway_up/argv.rs` (+33 lines, nothing removed); 29 listed to 32; `cs check` 10.00; full suite 2162 passed, 0 failed, 3 ignored.

Time: developer about 24 min; tester round about 15 min (the nine section 4 mutants took 184 s in all: first build cold 95 s, warm builds 5 to 53 s, tests 0.6 to 12 s each; one independent mutant and its base rerun made up the rest).

Mutants: tester M01, M01b, M05, M05b, M05c, M05d, M18, M18b, M18c all killed, each by the intended new test; developer M01, M05, M18 killed; architect two killed (inverted `die_with_parent` condition, killed by this spec's test and the background test; root tmpfs target to `/tmp`). One tester survivor outside this spec: the `/tmp` tmpfs `--size 1073741824` changed to `1` survives in the base too; class gap, recorded in `docs/verification-debt.md` with the owner's decision named.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the spec said no other test pins the flag; `tests/gateway_background.rs` `assert_bwrap_flags` checks its presence under real bubblewrap | reworded; the claim row now names the probe over all of `tests/` (architect miss: the first probe skipped that file) |
| Draft review | consultant | a `/tmp` target changed to `/` and a swap of the two targets survive a single `--tmpfs /` assert | assert widened to the ordered targets; M05c and M05d added |
| Tester pass | tester | session limit 306 made the AGENTS.md `ulimit` form impossible (BLOCKED) | architect: the inherited limit is stricter than the prescribed one, used with `timeout` and the process guard; the AGENTS.md sentence assumes a raisable limit |
| Tester pass | tester | tmpfs `--size` is pinned by no test | verification-debt row, as above |

Change tags: three tests: `engineering`; no `cs-driven` change.
