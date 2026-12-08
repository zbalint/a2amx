# Spec 3j33: the dry run shares the team confinement plan and `redact_argv` loses its bumps

## 0. Status

ACCEPTED (consultant review absorbed, section 8; amendment A1, section 9; review record, section 10). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j33-2026-12-08`. Tag for every change below: engineering.

**Scope (may be edited):** `src/commands/team.rs` (`validate_team_session` and two new private functions next to it) and `src/commands/team/dry_run.rs`.
**Does not touch:** any other file, any message text, the order of any output line, `dry_run_report`'s signature, tests, `docs/`, `src/daemon/launch.rs` (its real-start plan block differs: other error texts, `create = true`, harness data).

## 1. Why

CodeScene scores `src/commands/team/dry_run.rs` 9.13: `redact_argv` has two `continue` branches before its real work (Bumpy Road), `dry_run_start` is 76 lines, and `dry_run_report` takes five arguments. The consultant's pre-lock review found the real cause of the length: `dry_run_start` carries a line-for-line copy of `validate_team_session` in `team.rs` (the `HOME` and `XDG_RUNTIME_DIR` reads, the confine request, the `Host`, `ensure_grant_dirs`, `plan_with_preflight`), which `team up` already runs first through `validate_start_actions`. The honest fix is one shared function, not a second private copy under new names. The same two places also each compute the session's working directory the same way. The five arguments of `dry_run_report` are five unrelated inputs from its one caller; a parameter object would only rename them, so that finding is left and recorded as accepted.

A probe in the tree (then reverted) of the target shape below: `team.rs` 10.00, `dry_run.rs` 9.68 with only the `dry_run_report` finding left, `cargo check` clean, net -15 lines.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `validate_team_session` (`team.rs:312-347`) and `dry_run_start` (`dry_run.rs:103-134`) run the same plan block: `HOME`, `XDG_RUNTIME_DIR`, `resolved_confine_request`, `Host { Layout::new(home) }`, `ensure_grant_dirs(.., false)`, `plan_with_preflight` with the same `PlanTarget` and `PATH`; the only difference is that the dry run applies `.with_bwrap(PathBuf::from("bwrap"))` and keeps the plan. Both compute `resolved_cwd` identically and call `validate_session_confine` before the block. | read both | read |
| `run_team_up` runs `validate_start_actions` (team.rs:535, which calls `validate_team_session` for every `Start` action) before `dry_run_report` (team.rs:547), so every environment, request and planning error surfaces first from `team.rs` with the same text. | `team.rs:526-548`, `:640-651` | read |
| `ensure_grant_dirs` with `create = false` has no filesystem side effect: `grant_dirs.rs:112` returns before `create_dir_all`. | `src/confine/grant_dirs.rs:108-114` | read |
| `redact_argv`, `is_redactable_flag`, `dry_run_start`, `session_details` are private to `dry_run.rs`; `dry_run_report` has one caller (`team.rs:547`). | grep | read |
| Redaction is pinned through the CLI: `tests/team/dry_run.rs:402-404` and `:530`, `:555`. | grep | read |

The architect re-checks every row at lock time and repeats the probe.

## 3. Target shape

In `team.rs`, private:
1. `fn session_cwd(origin: TeamOrigin<'_>, session: &TeamSession) -> PathBuf`: `session.cwd` joined to `origin.dir`, else `origin.dir` (the expression both callers now repeat).
2. `fn team_confine_plan(home: &Path, origin: TeamOrigin<'_>, session: &TeamSession, resolved_cwd: &Path) -> anyhow::Result<Option<crate::confine::Plan>>`: `None` without a `confine` request; otherwise the block now in `validate_team_session`, statements and order unchanged (`HOME`, `XDG_RUNTIME_DIR`, `resolved_confine_request`, `Harness::infer(&session.command)`, `Host`, `ensure_grant_dirs(.., false)`, `plan_with_preflight`), returning `Ok(Some(plan))`. A doc comment says what it is and that it plans before anything starts.
3. `validate_team_session` becomes: `session_cwd`, `team::validate_session_confine`, `team_confine_plan(..)?; Ok(())`.

Visibility: the two new functions stay private (`fn`, no qualifier): a child module reads its parent's private items, and `pub(super)` on a function whose signature names the private `TeamOrigin` fails `private-interfaces` under `-D warnings` (amendment A1). The child imports `use super::{TeamOrigin, session_cwd, team_confine_plan};`). In `dry_run.rs`: `dry_run_start` uses `session_cwd`; its plan block becomes `let confine_plan = team_confine_plan(home, origin, session, &resolved_cwd)?.map(|plan| plan.with_bwrap(PathBuf::from("bwrap")));` in the same place (after `validate_session_confine`, before `wired_command`); the now-unused imports `resolved_confine_request` and `anyhow::Context` are dropped. `redact_argv` and the new `redact_argument(argument: &str) -> String` as in the earlier draft: `match (is_redactable_flag(flag), value)`: `(true, Some(v))` gives `{flag}=<redacted, {len} bytes>`, `(true, None)` the argument unchanged, `(false, _)` `<{len} bytes>`; the loop is `if after_separator { size placeholder } else if argument == "--" { set, push } else { push(redact_argument(argument)) }`, no `continue`. `redact_argument` follows `redact_argv`. No behaviour change.

Order of effects: unchanged for `team up` and `--dry-run`. The plan path has no side effect (section 2); the dry run now builds the plan a second time after validation exactly as before. A request rejected in validation creates nothing.

## 4. Pins

No new test. Differential: per-function body comparison of every function not named in section 3 (`team_detail`, `is_redactable_flag`, `dry_run_report`, `session_details`, `activity_summary`, and all other `team.rs` functions: byte-identical), and a statement comparison of the moved plan block against the old `validate_team_session` block.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j33-tester/` with its OWN `CARGO_TARGET_DIR`, bounded runs per AGENTS.md; neither file re-execs the binary (isolated). Run `cargo test --test team --test auto_confine` per mutant. Mutants: `redact_argument` `(true, Some)` length uses the flag; `(true, None)` redacts; `(false, _)` leaves the argument plain; `redact_argv` separator never set; `session_cwd` ignores `session.cwd`; the `PlanTarget` cwd (call site) set to `origin.dir`; `.with_bwrap` dropped in `dry_run_start` (confirm a test pins the bwrap path before calling it killed); `ensure_grant_dirs` flag `false` flipped to `true` (the dry run would create directories; killed by the skipped-directory pins). The `HOME`/`XDG_RUNTIME_DIR` context texts, their read order, and dropping a `?` in the plan function are unobservable through the CLI (validation reports first, same text): record them as unobservable, not gap, unless a test seam reaches them.

## 6. Order of work and acceptance

Move first, no other edit. Then `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`, `CS_DISABLE_VERSION_CHECK=1 cs check` on both files (expected: `team.rs` 10.00; `dry_run.rs` only the `dry_run_report` argument count), `git status --short` shows exactly the two files.

## 7. Out of scope

The `dry_run_report` argument count (accepted), sharing with `daemon/launch.rs`, keeping each plan from `validate_start_actions` to avoid building it twice (a data-flow change), any report text change.

## 8. Pre-lock review record

Consultant (Claude): 7 findings. Absorbed: (1) blocking design, the plan block duplicates `validate_team_session`, so the shape became one shared function plus `session_cwd`; (2) the "filesystem side effect" claim was false for `create = false`, rewritten; (3) the env-error and order mutants are unobservable, reclassified; (4) the cwd mutant belongs at the call site, `with_bwrap` and the preflight flag clarified. Confirmed: the redaction split and leaving the five-argument finding.

## 9. Amendments

A1 (developer BLOCKED, architect adjudicated): section 3 said `pub(super)` for `session_cwd` and `team_confine_plan`; `TeamOrigin` is private to `team.rs`, so clippy `-D warnings` rejects it (`private-interfaces`). Fixed to plain private `fn` (the child `dry_run` already imports the private `TeamOrigin` the same way). The earlier probe used `cargo check`, which does not run that lint at deny level: a spec's compile claim must be probed with the acceptance clippy command. No other change.

## 10. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (senior, agy) Gemini 4 Hydrogen Medium as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The plan block in `dry_run_start` duplicated `validate_team_session`; the draft's two private helpers would have kept the copy | shape changed to one shared `team_confine_plan` plus `session_cwd` (probe 10.00 / 9.68, net -15 lines) | engineering |
| Draft review | consultant | The claim that `ensure_grant_dirs` is a filesystem side effect was false for `create = false` | rewritten: the plan path has no side effect | engineering |
| Implementation | developer (BLOCKED) | The spec said `pub(super)` for functions whose signature names the private `TeamOrigin`; clippy `-D warnings` rejects it (`private-interfaces`). The architect's probe used `cargo check`, not the acceptance command | amendment A1, plain private `fn`; a compile claim is probed with the acceptance clippy command | engineering |
| Tester pass | tester | The spec called the env-text, read-order and `?` mutants unobservable "because validation reports first"; after the move the text lives in the shared function the validation calls, so the CLI prints the mutated text. The consultant's reasoning and the architect's lock both missed it | reclassified as gaps, ledger row (a pre-existing absence of a pin, not introduced here) | engineering |
| Tester pass | tester | Survivors: separator state (M4), plan cwd (M6), env errors (M9-M12); M7 (`with_bwrap`) equivalent because `dry_run_lines` never reads `Plan::bwrap` | ledger rows; none is a security or message-delivery path (the report text only; real starts plan elsewhere) | engineering |

Tester pass: 12 mutants, M1, M2, M3, M5, M8 killed, M7 equivalent, the rest gaps as above; semantics probes (confined subdir cwd, missing HOME and XDG, `team up` without `--dry-run`) match. Architect: clippy, fmt and `-D warnings` rustdoc clean; cs `team.rs` 10.00, `dry_run.rs` 9.13 to 9.68 (only the accepted `dry_run_report` five-argument finding left, recorded as not worth a parameter object).

