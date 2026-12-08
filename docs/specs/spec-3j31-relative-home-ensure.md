# Spec 3j31: `Layout::ensure` creates a relative root whose first component is missing

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j31-2026-12-08`. Developer plan file: `target/scratch/3j31/plan.md`. Developer: junior (one function, one test). Owner decision (2026-12-08, direct): spec a fix for this bug. A fix, not a refactor: user-visible, so the architect adds a `CHANGELOG.md` line under Unreleased when committing.

**Scope (may be edited):** `src/layout.rs` (`create_with_ancestors` only) and `tests/daemon_cli/state_layout.rs` (one new test).
**Does not touch:** any other `src/` file, `Layout::resolve` or `Layout::new`, any error text other than the bug's, `docs/`, `CHANGELOG.md` (the architect edits the ledger and changelog at acceptance).

## 1. Why

`a2amx --home newroot gateway token </dev/null` (a relative root that does not exist yet, one component) exits 1 with `a2amx: a2amx path has no parent`. `create_with_ancestors` walks up with `Path::parent`; for the relative path `newroot` the parent is `""`, `"".exists()` is false and `""` has no parent, so the walk fails before creating anything. A relative root whose parent exists already (`a/b` with `a` present) works, because the walk stops at `a`. The consultant of spec 3j29 found this by probing the installed binary; it is also the surviving mutant M6 of that spec (ledger row for the `has no parent` bail).

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `create_with_ancestors(directory: &Path)` pushes `directory` and each ancestor while `!current.exists()`, using `current.parent().ok_or_else(|| anyhow!("a2amx path has no parent"))?`, then creates the collected paths in reverse with mode 0700. | `src/layout.rs` | read |
| `resolve_home` and `Layout::resolve` keep a relative `--home` as given; `Layout::new` does not normalize. | `src/commands/home.rs:5`, `src/layout.rs:11-27` | read |
| `std::path::absolute` (stable since Rust 1.79; the toolchain is 1.98.1, `rust-version` 1.89) joins a relative path to the current directory without touching the filesystem and without resolving symlinks or `..`. | std docs | recall; the developer probes it |
| Baseline: with the installed binary in a temp directory, `a2amx --home newroot gateway token </dev/null` prints `a2amx: a2amx path has no parent` and exits 1, while `--home a/newroot` with `a` present does not. | probed by the architect before lock | probed (the second form exits 1 with `a2amx: gateway token is empty`, after `ensure` created `a/newroot` at 0700) |

The architect re-checks the read rows at lock time.

## 3. Target shape

In `create_with_ancestors`, the walk starts from `std::path::absolute(directory)?` instead of `directory` (an owned `PathBuf` bound once; the rest of the function is unchanged, `current` borrows it). Why here and not in `Layout::resolve`: the defect is that the walk cannot cross a relative path's top; making every root absolute would change what the daemon, the confinement plan and the address files record. `std::path::absolute` returns an `io::Result`, propagated by `?` (it fails only if the current directory is unavailable). The `has no parent` bail stays as a guard; after the change it is unreachable for any path the function accepts (an absolute path reaches `/`, which exists).

Order of side effects (unchanged): validate the metadata, collect the missing chain, create top-down, owner-only; a request rejected before creation creates nothing (a `..` after a missing component still fails with `EEXIST` and leaves the earlier part created: pre-existing, also for absolute roots, out of scope). The directories are created under the current directory for a relative root, as the user wrote it.

## 4. Pin

One test in `tests/daemon_cli/state_layout.rs`, named `a_relative_home_with_a_missing_first_component_is_created`: run the binary (`super::BIN`) with `current_dir` a temp directory and arguments `--home newroot` plus `gateway token`, stdin null (the command then fails with `gateway token is empty` after `ensure` and `load_gateway`), `HOME` set to a temp directory, `A2AMX_HOME` removed (as `start_foreground` does). Assert: the exit code is 1, stderr contains `gateway token is empty` and not `has no parent` (so `ensure` finished and the failure is the intended one); `<temp>/newroot` and `<temp>/newroot/config` exist with mode 0700 (the chain was created owner-only; the test umask is the default 022). The pin goes through the binary because an in-process relative-root test needs `set_current_dir`, which is process-global and races parallel tests. It must fail on the unfixed tree (show it failing first) and pass after.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j31-tester/`, bounded runs per AGENTS.md; `src/layout.rs` does not re-exec the binary (isolated). Mutants: (a) revert to walking `directory` (the pin must fail); (b) `std::path::absolute` replaced by `canonicalize` (fails `NotFound` on the missing root: killed); `absolute` applied only inside the `parent()` step is equivalent (mixing relative and absolute entries creates the same directories) and is not run; (c) drop the `set_permissions` (the mode assertion must fail); (d) replace the `has no parent` bail with `break` (expected survivor: unreachable after the fix, so equivalent; the architect deletes the 3j29 ledger row for the bail in the accept commit, on that ground). Name each survivor and classify it.

## 6. Order of work and acceptance

1. Baseline: the pin written first and shown failing; then the change.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `CS_DISABLE_VERSION_CHECK=1 cs check src/layout.rs tests/daemon_cli/state_layout.rs` (no new finding).
3. `git status --short` shows only the two scoped files; scratch deleted.

## 7. Out of scope

Other uses of a relative root (confinement or bubblewrap binds, `gateway up`'s canonicalize, the daemon's recorded paths) are unverified and not changed; a non-writable current directory fails with `Permission denied` and no path, as for absolute roots.

Making any root absolute at resolution, `~` expansion, symlink or `..` normalization, the `set_permissions` partial-state and `AlreadyExists` races, other commands' handling of a relative root beyond the one pin.

## 8. Pre-lock review record

Consultant (Claude, pre-lock): placement confirmed; F2 strengthen the pin (exit code, `gateway token is empty`, root mode, why through the CLI), F3 mutant (d) is equivalent, not unobservable (AGENTS.md closes only equivalent survivors), F4 scope contradiction on the ledger row (the architect edits it), F5 mutant (b) as worded is equivalent (replaced by `canonicalize`), F1/F6 `..` after a missing component still fails and the title overclaimed (narrowed, reworded). All absorbed. The architect probed the baseline with the installed binary at draft time.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (junior, omp) openai-codex/gpt-5.6-luna as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Pin only asserted an absent string and one mode; it did not prove `ensure` finished (exit code, intended error, root mode, why through the CLI) | pin strengthened | engineering |
| Draft review | consultant | Mutant (d) classified unobservable and the ledger row closed, against AGENTS.md (only equivalent closes); the ledger edit contradicted the no-`docs/` scope; mutant (b) was equivalent as worded; title overclaimed; "a rejected request creates nothing" false for `..` after a missing component | all reworded; ledger row deleted by the architect | engineering |
| Implementation | developer | removed a blank line between the imports of `state_layout.rs` (collateral edit) | restored by the architect | engineering |
| Tester pass | tester | Pre-fix behaviour is narrower than the spec said: `./newroot` and parent-exists forms already worked; the `newroot/../x` `EEXIST` claim confirmed on a fixed build only | wording noted; no code change | engineering |
| Tester pass | tester | No durable pin for `./newroot`, a trailing slash, nested `a/b/c` or `..`; `tests/layout.rs` passes under mutant (a) (the CLI pin is the only guard); the `absolute` error branch has no seam | accepted, behaviour probed by hand | engineering |

Tester pass: mutants (a) walk `directory`, (b) `canonicalize`, (c) no `set_permissions` killed; (d) `has no parent` to `break` survives and is equivalent (the walk now ends at `/`); the 3j29 ledger row for that bail is deleted on that ground. Architect: suite 1986 passed, 3 ignored (the suite count is re-read below); cs `layout.rs` and `state_layout.rs` 10.00.
