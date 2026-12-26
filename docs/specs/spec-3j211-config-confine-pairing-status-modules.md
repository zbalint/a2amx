# Spec 3j211: gateway config, harness config, pairing and status tests as modules by behaviour

## 0. Status

LOCKED.

Scope: four test files, each replaced by a directory of the same name:
`tests/config/gateway_file.rs` (`{mod,load_and_show,template,provider_and_workspace,bot_policy}.rs`),
`tests/confine/harness_config.rs` (`{mod,bwrap_writes,plan}.rs`),
`tests/relay/pairing.rs` (`{mod,in_process,cli}.rs`),
`tests/daemon/status_reporting.rs` (`{mod,timing,session_state,attach_frames}.rs`), and the file
paths in rows 107, 108 and 148 of `docs/verification-debt.md`. Main checkout, branch `develop`,
base `c695bf9`. Context: `a2amx-codescene-triage-2026-12-22`. Reference: the diffs in
`target/scratch/3j211-trial/diffs/` (`E121`, `E122`, `E125`, `E156`).

## 1. Why

Ledger E121, E122, E125 and E156 (Low Cohesion). Each file holds separate subjects: config
loading, templates, provider identity and bot policy; real `bwrap` write tests and plan-only
tests; in-process pairing runs and binary CLI pairing; pure duration timing, session state and
attach status frames.

Rejected: a single loading-and-show module for E121 (two new Code Duplication findings between
the two preservation tests); one daemon module for E156 beside `timing` (stays Low Cohesion).

## 2. Modules

- `gateway_file/`: `mod.rs` (`write_gateway_config`, declarations), `load_and_show.rs` (6
  tests), `template.rs` (3), `provider_and_workspace.rs` (11, with
  `assert_workspace_id_loads_from_file`), `bot_policy.rs` (3).
- `harness_config/`: `bwrap_writes.rs` (2 tests, with `CLAUDE_DATA_DIRS` and `WriteProbe`),
  `plan.rs` (17, with the plan helpers), `mod.rs` for what both use and the declarations.
- `pairing/`: `in_process.rs` (11 in-process tests with `announced_pairing_code`, `PairingProbe`,
  `start_probed_run` and the `Discord` import; the trial's `callbacks.rs`), `cli.rs` (2 binary tests with `write_binary_gateway`, `spawn_pair_child`,
  `announced_code`).
- `status_reporting/`: `timing.rs` (2), `session_state.rs` (9, with `create_claude`),
  `attach_frames.rs` (6, with `start_status_session`, `assert_status`,
  `assert_no_status_frames`), `mod.rs` (`team_scope`, `attach_status`, `generic_team_agent`,
  `eventually_session`).

The crate roots (`tests/{config,confine,relay,daemon}/main.rs`) are not edited.

## 3. Bodies unchanged

Every test, helper, constant and `impl` keeps its name and body; only module paths, `use` lines
and visibility needed across the new modules change. Test attributes are preserved.

## 4. `docs/verification-debt.md`

Row 107: `tests/confine/harness_config/plan.rs`. Row 108:
`tests/confine/harness_config/bwrap_writes.rs`. Row 148: `tests/daemon/status_reporting/`.
Nothing else in those rows changes.

## 5. Out of scope

`src/`, the crate roots, other tests, ledger, changelog, `docs/specs/` history, merging the two
near-identical template preservation tests.

## 6. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- For each of `config`, `confine`, `relay` and `daemon`, the sorted `--list` names before and
  after are equal once only the inserted child module is stripped, duplicates counted. That shows
  discovery; `cargo test` shows execution. The two `bwrap` write tests return early where `bwrap`
  is unavailable.
- A function-body comparison shows no difference.
- CodeScene compare: E121, E122, E125 and E156 are gone, nothing added.
- No mutants required: no body changes and every test is still listed and run.

## 7. Claims

| claim | where | verified |
| --- | --- | --- |
| test counts 23, 19, 13, 17 | `rg -c` of test attributes on the four files | read by architect |
| crate roots declare `gateway_file`, `harness_config`, `pairing`, `status_reporting` as modules | `tests/config/main.rs:39`, `tests/confine/main.rs:254`, `tests/relay/main.rs:279`, `tests/daemon/main.rs:153` | read by architect |
| outside specs, the CodeScene ledger and triage, and the backlog, only debt rows 107, 108 and 148 name these files by path | grep of docs, README, scripts, `.github` | read by architect |
| trial: 505 tests in the four targets passed, clippy and fmt clean, 100 items unchanged, new files without findings | scratch trial | probed by developer |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash
(OMP). BLOCKED cycles: 0. The splits are engineering. Final run by the architect: 2388 passed,
0 failed, 3 ignored; fmt and clippy clean. CodeScene 130 to 126, no new finding. The architect's
mutant (the allowed bot limit raised from 16 to 17) was killed by two moved tests.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | `callbacks.rs` did not describe all eleven in-process pairing tests | renamed `in_process.rs`, before lock |
| draft review | consultant | `--list` parity proves discovery only and duplicates were not counted | section 6 reworded, before lock |
| implementation | developer | the baseline test listing was cancelled partway | parity taken from the old sources; the tester redid it against a HEAD snapshot |
| tester pass | tester | an inherited `CARGO_TARGET_DIR` sent early builds into an older scratch directory | evidence rebuilt under its own directory; the architect removed the 15 GB build copy |
