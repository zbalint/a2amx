# Spec 3j29: `Layout::ensure` names the one-directory step

## 0. Status

DRAFT (awaiting consultant review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j29-2026-12-08`. Developer plan file: `target/scratch/3j29/plan.md`. Developer: junior (one function, no moved module, public API untouched).

**Scope (may be edited):** `src/layout.rs` only.
**Does not touch:** any test, any caller, any signature of a `pub` item, any error message text, `docs/`, `AGENTS.md` (the `layout` row stays true), `CHANGELOG.md`.

## 1. Why

Owner goal (standing): the best design; no CodeScene finding is cleared for its own sake. `src/layout.rs` (172 lines, 9.24) is flagged at `ensure` (line 138): Bumpy Road Ahead (bumps = 2) and Deep, Nested Complexity (nesting depth 4). `ensure` mixes two responsibilities: which directories a root needs (a list of eight) and how one directory is made present and owner-only (check it, else walk up to the first existing ancestor and create the missing chain at mode 0700). A reader looks for the second by name: "ensure one directory". The nesting exists only because the per-directory logic sits inside the loop's `match`.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `ensure` builds `dirs` (root, config, secrets, state, gateway state, run, link, log) and loops `for directory in dirs { match fs::metadata(&directory) { ... } }`. | `src/layout.rs:138-172` | read |
| The three arms: an existing directory is left alone (its mode is not changed); an existing non-directory bails with `a2amx path is not a directory: {path}`; `NotFound` collects the missing ancestors up to the first existing one (bailing `a2amx path has no parent` if a path has none), then creates them from the top, each with `set_permissions(0o700)`; any other metadata error returns it unchanged. | same | read |
| Callers: `src/gateway_proc.rs:52`, `src/gateway_launch.rs:99`, `src/commands/daemon.rs:29` and `:100`, and test setup in many test files. `ensure` keeps its signature. | grep | read |
| `tests/layout.rs::ensure_creates_private_dirs_without_bin_and_preserves_existing_root_mode` pins the created modes and the preserved root mode; `tests/daemon_cli/daemon_lifecycle.rs:169` pins the `not a directory` message through the CLI. | tests | read |
| `a2amx path has no parent` is reachable only for a path with no parent that does not exist (the filesystem root exists, so in practice never). | reasoning | recalled; the tester classifies the mutant |

The architect re-checks every row at lock time.

## 3. Target shape

One new private function in `src/layout.rs`, placed after the `impl Layout` block:

```rust
/// Makes one directory present: an existing directory is left as it is, a missing one is
/// created with its missing ancestors, each owner-only.
fn ensure_directory(directory: &Path) -> anyhow::Result<()>
```

Its body is the current `match fs::metadata(directory)` with the three arms moved unchanged (the `NotFound` arm may call a second private function `create_missing_chain(directory: &Path)` only if the nesting of `ensure_directory` is still above two conditionals; otherwise one function). `ensure` becomes: build the same `dirs` array in the same order, then `for directory in dirs { ensure_directory(&directory)?; }` and `Ok(())`. Same order of directories, same messages, same modes, same early return on the first error. No change to a `pub` item, no new `pub` item, no new dependency or import beyond what the moved code already uses. The final `layout.rs` score and findings: acceptance step 3.

Order of side effects (unchanged): directories are processed in array order; the first failure stops and leaves the earlier directories created.

## 4. Pins

None added: existing tests pin the modes, the root mode preservation and the message. The tester decides which survivors (if any) deserve a ledger row.

## 5. Mutation plan (tester)

Differential: the `match` arms of `git show HEAD:src/layout.rs` appear unchanged (right-stripped) in the new function; the only other changes are the new function header, the loop line and the call. Mutants (scratch snapshot under `target/scratch/3j29-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, bounded runs per AGENTS.md; none touches a re-exec path): drop the `set_permissions` call (`tests/layout.rs` ensure test must fail); change `0o700` to `0o755`; make the existing-directory arm also chmod (the preserved-root-mode assertion must fail); change `rev()` to forward order (the nested-creation test must fail, if none does report a gap); remove the `Ok(_) => bail!` arm; change the `has no parent` bail to a no-op. Run `cargo test --test layout --test config` and the daemon lifecycle test by name (`a2amx path is not a directory`); mark each mutant isolated or not. Name each survivor and classify it (equivalent, unobservable, no seam, gap).

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test layout --test config` and `cargo test --lib`; then the change.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/layout.rs`: no finding.
4. `git status --short` shows only `src/layout.rs`; scratch deleted.

## 7. Out of scope

The accessor list, `Layout::new`, resolution, any change to which directories exist, any mode change, any error text.
