# Spec 3j29: `Layout::ensure` names the one-directory step

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendments section 9; review record section 10). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j29-2026-12-08`. Developer plan file: `target/scratch/3j29/plan.md`. Developer: junior (one function, no moved module, public API untouched).

**Scope (may be edited):** `src/layout.rs` only.
**Does not touch:** any test, any caller, any signature of a `pub` item, any error message text, `docs/`, `AGENTS.md` (the `layout` row stays true), `CHANGELOG.md`.

## 1. Why

Owner goal (standing): the best design; no CodeScene finding is cleared for its own sake. `src/layout.rs` (172 lines, 9.24) is flagged at `ensure` (line 138): Bumpy Road Ahead (bumps = 2) and Deep, Nested Complexity (nesting depth 4). `ensure` mixes two responsibilities: which directories a root needs (a list of eight) and how one directory is made present and owner-only (check it, else walk up to the first existing ancestor and create the missing chain at mode 0700). A reader looks for the second by name: "ensure one directory". The nesting exists only because the per-directory logic sits inside the loop's `match`.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `ensure` builds `dirs` (root, config, secrets, state, gateway state, run, link, log) and loops `for directory in dirs { match fs::metadata(&directory) { ... } }`. | `src/layout.rs:138-172` | read |
| The three arms: an existing directory is left alone (its mode is not changed); an existing non-directory bails with `a2amx path is not a directory: {path}`; `NotFound` collects the missing ancestors up to the first existing one (bailing `a2amx path has no parent` if a path has none), then creates them from the top, each with `set_permissions(0o700)`; any other metadata error returns it unchanged. | same | read |
| Callers: `src/gateway_proc.rs:52`, `src/gateway_launch.rs:99`, `src/commands/daemon.rs:29` and `:100`, `src/commands/gateway.rs:17`, `src/daemon/lifecycle.rs:101`, `src/delivery/tests.rs:113`, `src/store/tests.rs:15`, and test setup in many test files. `ensure` keeps its signature. | grep | read |
| `tests/layout.rs::ensure_creates_private_dirs_without_bin_and_preserves_existing_root_mode` pins the created modes and the preserved root mode; `tests/daemon_cli/daemon_lifecycle.rs:169` accepts `a2amx path is not a directory`, `daemon exited during startup` or `Not a directory`, so a no-op bail still passes it (the next `metadata` call returns `ENOTDIR`): that arm is weakly pinned. | tests | read |
| `a2amx path has no parent` is reachable through the CLI: `a2amx --home newroot gateway token` (a relative `--home` whose first component is missing; `Path::new("newroot").parent()` is `""`, `"".exists()` is false, `""` has no parent) prints `a2amx: a2amx path has no parent` and exits 1. `resolve_home` (`src/commands/home.rs:5`) does not make the root absolute. A pre-existing bug, out of scope here (section 7). | probed by the consultant with the installed binary | probed |

The architect re-checks every row at lock time.

## 3. Target shape

One new private function in `src/layout.rs`, placed after the `impl Layout` block:

```rust
/// Makes one directory present: an existing directory is left as it is, a missing one is
/// created with its missing ancestors, each owner-only.
fn ensure_directory(directory: &Path) -> anyhow::Result<()>
```

Its body is the current `match fs::metadata(directory)` with the three arms moved unchanged, except that `let mut current = directory.as_path();` becomes `let mut current = directory;` (the parameter is already a `&Path`; this is the only text change, amendment A1) (one function; no second helper. If `cs check` still flags `ensure_directory` after the move, the developer reports it and the architect decides; the developer does not split further). `ensure` becomes: build the same `dirs` array in the same order, then `for directory in dirs { ensure_directory(&directory)?; }` and `Ok(())`. Same order of directories, same messages, same modes, same early return on the first error. No change to a `pub` item, no new `pub` item, no new dependency or import beyond what the moved code already uses. The final `layout.rs` score and findings: acceptance step 3.

Order of side effects (unchanged): directories are processed in array order; the first failure stops and leaves the earlier directories created. Inside one directory a failure can leave a partial chain, and if `create_dir` succeeds but `set_permissions` fails the directory stays at the umask mode and a later `ensure` sees it as existing and never fixes it; two processes racing on the same missing directory can see `AlreadyExists`. All pre-existing, unchanged, out of scope.

## 4. Pins

None added: existing tests pin the modes, the root mode preservation and the message. The tester decides which survivors (if any) deserve a ledger row.

## 5. Mutation plan (tester)

Differential: the `match` arms of `git show HEAD:src/layout.rs` appear unchanged (right-stripped) in the new function; the only other changes are the new function header, the loop line and the call. Mutants (scratch snapshot under `target/scratch/3j29-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, bounded runs per AGENTS.md; none touches a re-exec path): drop the `set_permissions` call (`tests/layout.rs` ensure test must fail); change `0o700` to `0o755`; make the existing-directory arm also chmod (the preserved-root-mode assertion must fail); change `rev()` to forward order (the nested-creation test must fail, if none does report a gap); replace the `bail!` of the `Ok(_)` arm with `()` (expected to survive: the next `metadata` call returns `ENOTDIR`, which the lifecycle test also accepts: gap); replace the `has no parent` bail with a no-op (expected to survive: no test uses a relative missing root: gap). Removing the arm itself does not compile and is not a mutant. There is no nested-creation test (the array is parent-first and every test root is one level), so the `rev()` mutant is expected to survive: gap. Run `cargo test --test layout --test config` and the daemon lifecycle test by name (`a2amx path is not a directory`); mark each mutant isolated or not. Name each survivor and classify it (equivalent, unobservable, no seam, gap).

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test layout --test config` and `cargo test --lib`; then the change.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/layout.rs`: no finding.
4. `git status --short` shows only `src/layout.rs`; scratch deleted.

## 7. Out of scope

A pin for the `has no parent` failure and the user-visible bug itself (a relative `--home` with a missing first component fails; the owner decides whether to fix it in a spec of its own), the `set_permissions` partial-state and `AlreadyExists` race, the accessor list, `Layout::new`, resolution, any change to which directories exist, any mode change, any error text.

## 8. Pre-lock review record

Consultant review (one round) found: the `has no parent` claim was false (reachable, pre-existing user-visible bug, out of scope); the caller list was incomplete; the `not a directory` pin is weak; the mutant "remove the arm" does not compile; the `rev()` mutant has no killing test; the partial-state and race behaviour was unstated; and the optional second helper was a cs-driven choice, so the spec now fixes one function. `ensure_directory` is an engineering cut (a named domain step). All absorbed above.

## 9. Amendments

A1 (developer BLOCKED, architect adjudicated): section 3 required the arms unchanged while the new signature takes `&Path`, so the old `directory.as_path()` (called on a `PathBuf`) does not compile for a `&Path` on this toolchain. The one-token change `let mut current = directory;` is the intended text. Section 5's differential expects exactly this one difference.

A2 (architect, after the developer's report): with `ensure_directory` extracted, `cs check` still flagged Bumpy Road Ahead (two loops in the `NotFound` arm, 9.84). "Create a directory and its missing ancestors, top down, owner-only" is a domain step a reader looks for by name, so the arm's body moves unchanged into a second private function `create_with_ancestors(directory: &Path) -> anyhow::Result<()>` that `ensure_directory`'s `NotFound` arm calls. This replaces section 3's "one function; no second helper" (the consultant had called either shape defensible). The differential in section 5 expects the walk and the creation loop unchanged in the second function; the mutants of section 5 apply to it.

## 10. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed this session; pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna as reported (advisor not exposed); tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 (A1).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The `has no parent` claim was false (reachable by a relative `--home` with a missing first component); caller list incomplete; weak `not a directory` pin; a mutant that does not compile; unstated partial-state and race behaviour; an optional second helper left to cs | spec text; the bug goes to its own spec on the owner's decision | engineering |
| Implementation | developer | BLOCKED: the arms "unchanged" cannot hold with a `&Path` parameter (`directory.as_path()` does not compile) | amendment A1 | engineering |
| Architect review | architect | `ensure_directory` alone left Bumpy Road Ahead (two loops in the `NotFound` arm, 9.84); the consultant had said either shape was defensible | amendment A2: `create_with_ancestors`, a named domain step; layout.rs 10.00 | engineering (the extraction names a step a reader looks for; it also clears the finding) |
| Tester pass | tester | The spec's claim "no nested-creation test" was false: two daemon tests create two missing components, killing the `rev()` mutant | review record (no code change) | engineering |
| Tester pass | tester | M5 (not-a-directory bail) and M6 (has-no-parent bail) survive | `docs/verification-debt.md` rows; M6 is closed by the relative `--home` fix spec | engineering |

Tester pass: six mutants, four killed (`set_permissions`, mode, chmod of an existing directory, creation order), two gaps. Architect: suite 1982 passed. Result: cs `layout.rs` 9.24 to 10.00.
