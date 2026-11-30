# Spec 3ii: `create_session` builds its environment in one named function

## 0. Status

LOCKED after consultant review m_10213 (findings applied; no second review: no rule changed beyond the two pins and `Copy`). Context `a2amx-3ii-launch-env`. Location `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog batch A second half (consultant REPORT m_10166), after spec 3ih. A behaviour-preserving refactor of `src/commands/launch.rs`.

Scope (may edit): `src/commands/launch.rs`, `tests/codex/app_server_launch.rs` (two new pins, section 2), `tests/omp_wiring.rs` (one new pin, Amendment 2), and tests only for further pins that the mutation pass shows missing.
Does not touch: `src/harness.rs`, `src/daemon/launch.rs` (the daemon half of the carriers), `src/codex.rs`, CHANGELOG, docs.

## 1. Why

`create_session` (`commands/launch.rs:~383-470`) validates options, wires the argv, assembles the session environment and sends the request: four jobs in one 87-line function (cs: Complex Method cc 10, Large Method). The environment block (`:~431-449`) is its own concept: the client half of the three environment carriers the daemon reads back in `daemon/launch.rs` (`A2AMX_ROLE` for Codex, `A2AMX_NO_AUTHORIZE_PEERS` for Codex, `A2AMX_CLAUDE_CHANNEL` for Claude), plus `A2AMX_BIN`, which no daemon code reads: it passes through to the OMP child, whose extension reads it. Nothing in `create_session` says so, and the daemon half names the carriers while this half does not.

Target shape: `fn session_env(wiring: Wiring<'_>) -> anyhow::Result<Vec<(String, String)>>` in `commands/launch.rs`, next to `wired_command`, with a doc comment naming the three carriers and the daemon functions that read them (`apply_session_identity_env`, the channel read near `daemon/launch.rs:175`, `prepare_codex`) and saying that `A2AMX_BIN` is a child variable, not a carrier. `Wiring` gets `#[derive(Clone, Copy)]` (every field is Copy), so `wired_command` keeps taking it by value and its callers do not change; `session_env` takes it by value too; `create_session` builds a named `let wiring = Wiring {..}` and passes it to both. It takes the process environment, drops any inherited `A2AMX_ROLE` (`codex::ROLE_ENV`), and adds per harness exactly what `create_session` adds today: OMP `A2AMX_BIN` = `current_exe()`; Codex `NO_AUTHORIZE_ENV=1` when `!wiring.authorize_peers`, Codex `ROLE_ENV=<role>` when a role is set; Claude `CHANNEL_ENV=1` when `wiring.channel`.

Order, unchanged from today: validation, then `wired_command` (which may install the OMP extension), then `session_env` (which can fail on `current_exe()`), then the request. The env entries keep today's order: inherited environment minus `A2AMX_ROLE`, then OMP `A2AMX_BIN`, Codex no-authorize, Codex role, Claude channel (the daemon reads the role with `.rev().find_map`, the others with `.any`, and the `retain` leaves at most one role entry, so order is not observable today, but it is kept). `session_env` ignores `wiring.cwd` and `wiring.install_extension`; that is accepted.

Rejected: moving the function into `harness.rs` (it needs `Wiring`, a commands type, and `harness` should not depend on `commands`); a trait; passing the four values separately (the bool trap 3ih just removed).

## 2. Pins and acceptance

Existing killers (consultant read): OMP `A2AMX_BIN` push and condition by `tests/omp_wiring.rs` (the OMP launch, and `generic_sessions_get_no_a2amx_bin`); the Claude channel carrier by `tests/claude_channel.rs` (the bridge test with and without `--no-channel`); the `retain` of an inherited `A2AMX_ROLE` by `tests/codex/app_server_launch.rs::inherited_role_is_removed_by_the_cli_before_codex_launch`. No test kills the Codex role push or the Codex no-authorize push: every other Codex test sends `NewSession` straight to the daemon with the carrier already set, so it never runs the client half.

Pins first, in `tests/codex/app_server_launch.rs`, run through `a2amx new --harness codex` as `inherited_role_is_removed_by_the_cli_before_codex_launch` does, shown PASSING on the current code (contract tests): (a) with `--no-authorize-peers` the Codex app server's arguments carry no `developer_instructions`; (b) with `--role developer` they carry `developer_instructions` containing the role line (assert on `developer_instructions`, not on the child's `A2AMX_ROLE`, which the daemon sets from the role field).

Predicted classifications for the tester to confirm or refute: the harness half of the Claude channel condition and of the Codex role condition always true: equivalent (the daemon gates on the harness and overwrites or strips); the Codex no-authorize condition always true for a non-Codex harness: observable only as a leftover `A2AMX_NO_AUTHORIZE_PEERS` in a non-Codex child, probably a gap with no test (verification-debt row). Mutants: drop each of the four pushes and the `retain`; negate each condition; wrong `A2AMX_BIN` value.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; whole-tree cs not above 821; `create_session` loses its Complex Method finding or the spec records why not. Design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| The env block is `commands/launch.rs:431-449`: one `retain` (432) and four pushes (OMP `A2AMX_BIN` 434, Codex no-authorize 440, Codex role 445, Claude channel 448); only `create_session` builds it | `rg "NO_AUTHORIZE_ENV\|ROLE_ENV\|CHANNEL_ENV\|A2AMX_BIN" src` | probed (consultant) |
| The daemon reads the three carriers in `daemon/launch.rs` | lines 94-97, 177-178, 351-352 | read |
| `dry_run_start` builds no env | `commands/team/dry_run.rs` | read |
| `wired_command` has exactly two callers | `rg wired_command src tests` | probed in spec 3ih |

## 4. Out of scope

The daemon half; renaming carriers; changing which harness gets which variable; the validation block of `create_session`.

## 5. Amendments

1. (BLOCKED m_10218, verified: `a2amx new` has no `--role` flag, `commands/launch.rs:201` passes `role: None`; a role reaches `create_session` only from `team up`, `commands/team.rs:387-393`. Architect miss, the second time after spec 3ih amendment 3: the consultant's review and my claims table both missed it; a claim about a CLI path must be probed by running the command.) Pin (b) runs through `a2amx team up --detach --file <team.toml>` with one session whose `command` is the Codex stub as an executable whose basename is `codex` (so `Harness::infer` picks Codex, as `TeamSession` has no harness field), `role = 'developer'`, then `team down` and the same teardown as the OMP team-up test in `tests/omp_wiring.rs` (`omp_team_up_with_role_carries_role_line_in_system_prompt`). The developer reuses the existing fixture of `app_server_launch.rs` for the app-server stub. Pin (a) stands (`--no-authorize-peers` exists on `new`). If `team up` cannot start a Codex session in the fixture, the developer reports BLOCKED again with the failing step, not a workaround.
2. (Tester pass m_10228: M6 survived, a gap on an authorization carrier; the verification standard does not let a security-path gap stay open without the owner, and the pin is cheap.) One more pin in `tests/omp_wiring.rs`, shown PASSING on the current code: a non-Codex session (harness `generic`) launched with `a2amx new --detach --no-authorize-peers` must not see `A2AMX_NO_AUTHORIZE_PEERS` in its environment (the daemon strips that carrier only in `prepare_codex`, so a wrongly set carrier would leak into the child). Reuse `capture_launch` by extending it, or write the test with the same pattern; if `capture_launch` is extended, the existing callers keep their assertions. The test also asserts that the same launch of a `codex`-harness session is not needed here (pin (a) covers Codex). Accepted without a pin: M8 and M11 (equivalent: the daemon gates on the harness and overwrites or strips). Observation recorded, not fixed: an ambient `A2AMX_NO_AUTHORIZE_PEERS` in the launcher's environment is not stripped client-side and could suppress the Codex operator line without the flag (pre-existing; for the owner as a possible follow-up); pin (a) depends on the client dropping an inherited `A2AMX_ROLE` and does not say so.
3. (Architect, after the Sonar gate of the 3ih+3ii batch failed new coverage: 58.3%.) `Wiring` does not derive `Clone, Copy`: the derived `clone` is instrumented code that no test calls (10 uncovered new lines) and nothing needs the copy. `wired_command` and `session_env` take `&Wiring<'_>`; `create_session` builds `let wiring = Wiring {..}` and passes `&wiring` to both, and `dry_run_start` passes `&Wiring {..}`. This is the spec's first draft; the consultant's `Copy` suggestion (m_10213, finding 5) is reversed on this evidence. Separately, the gate failure had a second cause outside the code: `scripts/prepush-sonar.sh` kept instrumented test binaries of older sources, and their line tables mapped onto the current source made comment, struct and signature lines count as uncovered; the script now runs `cargo llvm-cov clean --workspace` before the test run.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer (senior) Gemini 4 Hydrogen Medium (planning, working, advisor); tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 1 (m_10218, amendment 1) plus one architect-initiated amendment (2) after the tester pass.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | count wrong (four pushes and one retain, not five pushes); `A2AMX_BIN` is not a daemon carrier; no CLI pins exist for the Codex role and no-authorize carriers; `Wiring` could derive `Copy` | spec fixed, two pins added, `Copy` adopted |
| implementation | developer (BLOCKED m_10218) | pin (b) used `a2amx new --role`, which does not exist. Architect miss, the second time after spec 3ih amendment 3: the consultant and my claims table did not run the command | amendment 1: the pin runs through `team up` |
| architect review | architect | the Codex role pin was an 82-line test (cs Large Method) repeating the launch setup of pin (a) | engineering: helpers `run_a2amx`, `server_args` |
| tester pass | tester (deepseek) | M6 (the no-authorize push without its Codex gate leaves `A2AMX_NO_AUTHORIZE_PEERS=1` in a non-Codex child) survived on an authorization carrier | amendment 2: pin `generic_no_authorize_peers_leaves_carrier_unset`; developer showed it killed M6 |
| architect review | architect | the new generic pin duplicated the setup of `generic_sessions_get_no_a2amx_bin` (cs Code Duplication) | engineering: helper `launch_generic` |
| design read | consultant | the doc comment cited a line number two lines off and did not say why the inherited `A2AMX_ROLE` is dropped; `run_a2amx` removed only `A2AMX_BIN`, so pin (a) depended on the ambient environment | fixed by the architect (tiny change): reason added, line number dropped, `A2AMX_ROLE` and `A2AMX_NO_AUTHORIZE_PEERS` removed in `run_a2amx` before the test env; the tester confirmed the pin is hermetic (M4 killed with the carrier exported) |
| tester pass | tester | its list omitted the OMP-condition mutant | tester ran it on the final tree: killed by `omp_new_wires_the_extension_overlay_and_operator_line` and `generic_sessions_get_no_a2amx_bin` |

Mutants: 15 on session_env and its callers, 13 killed or confirmed killed after amendment 2, M8 and M11 equivalent (the daemon gates on the harness and overwrites or strips). Change tags: `session_env`, `Copy`, the Codex pins and helpers, `launch_generic`: engineering; no cs-driven change. Whole-tree cs 821 -> 819 (launch.rs 6 -> 4 warnings). Follow-ups recorded, not done: strip an inherited `A2AMX_NO_AUTHORIZE_PEERS` on the client (security-adjacent default: owner's call); drop the Codex role carrier in favour of the `NewSession.role` field (needs a probe of `prepare_codex`); move `inherited_role_is_removed_by_the_cli_before_codex_launch` onto `run_a2amx` and `server_args`; a shared Codex CLI fixture next to `Case`; `capture_launch` could return the no-authorize value instead of a side file.
