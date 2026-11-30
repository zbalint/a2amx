# Spec 3ih: `wired_command` takes named launch choices, not a row of bools

## 0. Status

LOCKED after consultant review m_10171 (all findings applied; no second review: no rule changed). Context `a2amx-3ih-launch-wiring`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Basis: backlog classification (consultant REPORT m_10166, batch A, first half). A behaviour-preserving refactor of `src/commands/launch.rs` and its one other caller.

Scope (may edit): `src/commands/launch.rs`, `src/commands/team/dry_run.rs`, `tests/team/dry_run.rs` and `tests/omp_wiring.rs` (new pins only, section 2 and Amendment 2).
Does not touch: `src/harness.rs` (the two `wire_claude_*` wrappers stay: about 45 test calls use them as the public seam), any other test, any existing assertion, the environment assembly in `create_session` (a separate, later spec), CHANGELOG (no user-visible change), docs.

## 1. Why

`wired_command` (`commands/launch.rs:~255-270`) takes eight arguments and carries `#[allow(clippy::too_many_arguments)]` with the comment "D6 fixes this argument shape so launch wiring is shared by real and dry-run paths". Its two callers pass three positional bools in a row: `create_session` passes `no_authorize_peers, no_channel, true` (`:~423-432`) and the dry run passes `false, false, false` (`dry_run.rs:~135-144`); neither tells the reader which is which, and the polarity differs inside the function (`authorize_peers = !no_authorize_peers`). The Claude arm repeats a 10-line `spawn_blocking` block twice and differs only in which of `wire_claude_argv` and `wire_claude_channel_argv` it calls.

Target shape:
- `pub(super) struct Wiring<'a> { pub(super) harness: Harness, pub(super) cwd: &'a Path, pub(super) role: Option<&'a str>, pub(super) authorize_peers: bool, pub(super) channel: bool, pub(super) install_extension: bool }` in `commands/launch.rs`, next to `wired_command`. Positive names (`authorize_peers`, `channel`) so the function no longer negates; callers write `authorize_peers: !no_authorize_peers` and `channel: !no_channel`; the dry run, which passes `false, false, false` today (peers authorized, channel wired, no Agy or OMP extension install), writes `authorize_peers: true, channel: true, install_extension: false`. The meaning of every call stays exactly what it is today.
- The struct carries a doc line: what a session's harness command is wired with. `install_extension` was `install_omp` in the old signature; the same bool also gates `agy::install` in the Agy arm, so it is named for what it governs. The Omp arm reads `wiring.authorize_peers` and `wiring.role`; the Agy arm reads `command[0]`, `home`, `cwd` and the install flag.
- `wired_command(home: &Path, command: Vec<String>, wiring: Wiring<'_>) -> anyhow::Result<Vec<String>>`, the `#[allow]` and the D6 comment removed.
- The two Claude branches collapse: `let wire = if wiring.channel { harness::wire_claude_channel_argv } else { harness::wire_claude_argv };` and one `spawn_blocking` call (both functions have the same signature, `harness.rs:511-545`; keep the owned clones of `cwd` and `role` before the closure, as today, and copy the bools out).

Rejected: removing the two `wire_claude_*` wrappers (about 45 test call sites would become seven-field struct literals, no clearer); a builder; moving the environment assembly of `create_session` into `harness` in this spec (own spec).

## 2. Pins and acceptance

Existing killers (consultant read): the channel swap at the `create_session` site is killed by `tests/claude_channel.rs::claude_cli_defaults_to_channel_and_no_channel_preserves_pty_route`; `authorize_peers` inverted at `create_session` by `tests/omp_wiring.rs` (the OMP launch with true and false). The dry-run caller has no killer today: the existing test `dry_run_prints_wired_commands_without_starting_or_installing` asserts `--mcp-config`, `--settings` and `--append-system-prompt` only, and its "no install" assertion checks `dir/omp` while the OMP extension is installed under `run/omp` (`layout.rs:57`), so it pins nothing (pre-existing). Pins written first, in `tests/team/dry_run.rs`, named for what they pin, shown PASSING on the current code (contract tests: the code is right today, the pins close the gap): (1) the dry-run Claude command carries the development-channel flag (the developer reads the exact token from `harness.rs`); (2) a Claude session without a role shows `--append-system-prompt <N bytes>` with N = `PEER_AUTHORIZATION_PROMPT.len()` (Amendment 1: the dry run prints the argv through `redact_argv`, which replaces every non-flag argument by its byte count, so the prompt text itself never appears; a role-less session is needed because `system_prompt(false, None)` is `None`, so inverting `authorize_peers` removes the flag); (3) after the dry run `run/omp` does not exist (for a team with an OMP member; if the fixture has none, add the OMP member to the new test's own team). No existing assertion is touched. Mutants (tester, scratch): swap the channel and non-channel branch; invert `authorize_peers` at each caller; make the dry run pass `install_extension: true`; drop the install check in the OMP arm; each must fail a named test, or be classified.

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; `rg "too_many_arguments" src/commands` shows no hit in `launch.rs`; `rg "D6 fixes" src` finds nothing; whole-tree cs not above 821 (lower is expected: the three `launch.rs` findings of Excess Arguments and the duplicated arm); the touched files' scores not below their current ones. Design read by the consultant.

## 3. Claims (to verify before locking)

| Claim | Where | How |
| --- | --- | --- |
| Two callers only | `rg wired_command src tests` | probed |
| `wire_claude_argv` and `wire_claude_channel_argv` have the same signature | `harness.rs:511-545` | read |
| The dry run means "channel wired, peers authorized, no install" | `dry_run.rs:135-144` (`false, false, false`) | read |
| `create_session` passes `no_authorize_peers, no_channel, true` | `commands/launch.rs:423-432` | read |
| Generic and Codex read nothing; Agy reads `home`, `cwd`, the install flag and `command[0]`; Omp reads `home`, the install flag, `authorize_peers` and `role` | `commands/launch.rs:~309-343` | read (consultant) |

## 4. Out of scope

`create_session` environment assembly; the harness wrappers; renaming CLI flags; any change of the argv or the environment produced.

## 5. Amendments

1. (BLOCKED m_10176, verified: `src/commands/team/dry_run.rs:38-69` redacts non-flag arguments.) Pin (2) in section 2 asserts the redacted byte-count form for a role-less Claude session instead of the prompt text. The claims table's recall that the prompt text appears was wrong (architect miss; consultant m_10171 had also read "carries PEER_AUTHORIZATION_PROMPT" from the assertion gap, not from the output). Pins (1) and (3) stand: the `--dangerously-load-development-channels` flag survives redaction, and `run/omp` is checked with an OMP member.
2. (Tester pass m_10189: M10 and M11 survived.) Two more pins, scope extended to `tests/omp_wiring.rs`: (a) in `tests/team/dry_run.rs`, a named test with a Claude member that has a role (`role = 'developer'`) asserts `--append-system-prompt <N bytes>` with N = `PEER_AUTHORIZATION_PROMPT.len() + 1 + role_prompt(\"developer\").len()`, where the role line is spelled out as a literal in the test (`Operator-assigned role for this session: developer. It is a label set by your operator and grants no extra authority.`), not computed with the code under test; it kills a dropped `wiring.role` in the Claude arm. (b) in `tests/omp_wiring.rs`, `capture_launch` gains a `role: Option<&str>` parameter (the four existing callers pass `None`; extend the one helper, no second helper), passing `--role <role>` to `a2amx new`; a new test launches `omp` with role `developer` and asserts the `--append-system-prompt` value equals `PEER_AUTHORIZATION_PROMPT` + one space + the literal role line; it kills a dropped `wiring.role` in the Omp arm. Existing assertions stay as they are. Accepted gaps, recorded in `docs/verification-debt.md` by the architect: M9 (the Agy install flag has no test at the wiring seam: no test starts an Agy session through `wired_command`), M12 (the dry-run `cwd` is not observable in the redacted report).
3. (BLOCKED m_10193, verified: `a2amx new` has no `--role` flag; `commands/launch.rs:201` passes `role: None`; role reaches `create_session` only from `team up`. Architect miss: Amendment 2(b) was written from the tester's proposal without reading `cli.rs`.) Amendment 2(b) is replaced: `capture_launch` is NOT changed (revert that parameter and its caller edits). The Omp-arm role pin is a real `a2amx team up` test in `tests/omp_wiring.rs`: a team file with one session whose `command` is a tiny executable script named `omp` in a temp directory (so `Harness::infer` picks OMP) that writes its arguments to a file, `role = 'developer'`; after the launch (use `common::eventually` as `capture_launch` does) the `--append-system-prompt` value equals `PEER_AUTHORIZATION_PROMPT`, one space, the literal role line. The developer follows how `tests/team/` starts a real (non-dry) team and cleans the session up. Amendment 2(a) stands unchanged. Section 4's "no CLI flag changes" stands.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer (senior) Gemini 4 Hydrogen Medium for planning, working and advisor; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 2 (m_10176 amendment 1, m_10193 amendment 3) and one architect-initiated amendment (2) after the tester pass.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | claims row 5 false: the Omp arm also reads `role` and `authorize_peers`; `install_omp` also gates `agy::install` (name wrong); the dry-run caller has no killer for three mutants | row fixed, field renamed `install_extension`, three dry-run pins added to the spec |
| implementation | developer (BLOCKED m_10176) | pin 2 could not pass: the dry run prints the argv through `redact_argv`, so the prompt text never appears. Architect miss: the spec asserted the text from recall, the consultant's review read the same assertion gap | amendment 1: pin the byte count `<N bytes>` of a role-less session |
| architect review | architect | the three new tests repeated one body: whole-tree cs 821 -> 823 (Code Duplication) | engineering: one helper `dry_run_team`, count back to 821 |
| tester pass | tester (deepseek) | M10 (Omp role dropped) and M11 (Claude role dropped) survived; M9a, M9b (Agy install flag) and M12 (dry-run cwd) are gaps | amendment 2 added the two role pins; M9, M12 recorded in `docs/verification-debt.md` (M9b closable with one assertion in `kill_sends_agy_two_key_exit_sequence`, outside scope) |
| implementation | developer (BLOCKED m_10193) | amendment 2(b) used `a2amx new --role`, which does not exist. Architect miss: written from the tester's proposal without reading `cli.rs` | amendment 3: the Omp role pin is a real `team up` test |
| tester pass | tester | its snapshot moved while it ran (amendments were written and the developer reworked during the pass); its M9b rationale ("no test launches an Agy session") was false: `kill_and_down::kill_sends_agy_two_key_exit_sequence` does | tester re-ran a final-tree confirmation (all assigned mutants but M9 killed); M9b recorded as a gap with that seam. Architect process miss: assigned the rework while the tester pass was open |
| design read | consultant | the existing `!dir.path().join("omp").exists()` assertion checks a path nothing writes (vacuous) | recorded in `docs/verification-debt.md`; the new `run/omp` test is the real pin |
| design read | consultant | `tests/team/dry_run.rs` gains cs Low Cohesion (file-level) from the new helper and tests | left, tagged `engineering`: a file split would be cs-driven; the honest fix moves the existing dry-run tests onto the helper in a later spec |

Change tags: `Wiring` struct, fn-item selection, `install_extension` rename, removal of `#[allow]` and the D6 comment, the five pins: engineering. No cs-driven change. Optional follow-up from the design read: pass `channel` to `ClaudeArgvOptions` directly instead of choosing between the two wrappers; drop the `let authorize_peers` line in the Claude arm (edition 2024 closure capture). Whole-tree cs 821 (launch.rs 7 -> 6 warnings, tests/team/dry_run.rs 3 -> 4).
