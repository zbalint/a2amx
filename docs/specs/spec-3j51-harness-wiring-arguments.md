# Spec 3j51: the harness wiring functions take one value instead of six arguments

## 0. Status

LOCKED. Context id `a2amx-excess-args-3j51-2026-12-11`. Location: main checkout, branch `develop`, from the commit that
holds this spec (base `79a86db`, tree `15398ff5b91994d26c5c5a7f7345df6dace35dba`, 803 findings: src 44, tests 739, other 20).

Scope (edit): `src/harness.rs`, `src/commands/launch.rs`, and the call forms in `tests/messaging/harness_wiring.rs`,
`tests/statusline.rs`, `tests/claude_channel.rs` and `tests/omp_wiring.rs` (section 4: call forms only, no assertion,
name or fixture value changes). Does not touch: any other `src/` or `tests/` file, `docs/` other than this spec,
`AGENTS.md`, `CHANGELOG.md` (the Rust API is not the public interface under AGENTS.md "Versioning"; no operator-visible
behaviour changes), `Cargo.toml`, `.codescene/`. Public seams: `harness::wire_claude_argv`, `harness::wire_omp_argv`
(both change shape), exercised by the four test files above and by the launch-path tests that start a Claude, a Claude
channel and an OMP session. Behaviour-preserving: every produced argv is byte-identical to today's.

## 1. Why

CodeScene reports Excess Number of Function Arguments (max 4) on `wire_claude_argv` (6 arguments, `src/harness.rs:511`),
`wire_claude_channel_argv` (6, `:530`) and `wire_omp_argv` (5, `:954`). Spec 3gq flagged them for the owner as a design
choice with a large mechanical diff; the owner's goal is zero findings, so this is that spec.

The two Claude functions are not two behaviours: each builds the private `ClaudeArgvOptions` that already exists at
`:501` and calls the private `claude_argv`; they differ only in `channel: false` / `channel: true`. The caller in
`src/commands/launch.rs:297-301` then picks one of the two function items with an `if` on the same flag. So the wrappers
exist only to spell that one field, and the options type already exists. `wire_omp_argv` takes the installed
extension and overlay as two paths, while its only production caller holds an `omp::Installed` (`src/omp.rs:9`) that
carries exactly those two.

Rejected alternatives: keep the two Claude wrappers and give them a shared options value without `channel` (two
functions that differ in one boolean, kept to avoid editing call sites); a builder (no state to accumulate); a test-side
helper that builds the options (a pass-through that hides the arguments the tests pin); a `ClaudeDelivery` enum for the
flag (one boolean read in three places in the function body; an enum would add a type for no second variant).

Prior lesson stated here: spec 3gq kept the three functions' signatures because of the call-site count; spec 3ih
introduced `Wiring` for `wired_command` and left these functions alone.

## 2. `src/harness.rs`

Target shape (each item has one responsibility):

- `pub struct ClaudeArgvOptions<'a>`: the existing struct at `:501`, made `pub`, with every field `pub`. The fields,
  their order and their types are unchanged (`argv`, `exe`, `cwd`, `config_dir`, `authorize_peers`, `role`, `channel`).
  It is what one Claude session's wiring is built from.
- `pub fn wire_claude_argv(options: ClaudeArgvOptions<'_>) -> anyhow::Result<Vec<String>>`: the body of today's private
  `claude_argv` (`:549`), renamed and made `pub`. The destructuring `let ClaudeArgvOptions { .. } = options;` stays.
- Deleted: today's `wire_claude_argv` (`:511-528`), `wire_claude_channel_argv` (`:530-547`) and the private
  `claude_argv` name (it becomes `wire_claude_argv`).
- `pub fn wire_omp_argv(argv: Vec<String>, installed: &Installed, authorize_peers: bool, role: Option<&str>) -> Vec<String>`
  with `use crate::omp::Installed;` added to the imports. The body uses `installed.extension` and `installed.overlay`
  where it now uses `extension` and `overlay`; nothing else changes.

Placement: all of this is already in `harness.rs`'s responsibility (argv wiring per harness). `harness` gains a
dependency on `omp` (a type only); `omp.rs` does not name `harness` (probe: `grep -n harness src/omp.rs` empty), so no
cycle.

## 3. `src/commands/launch.rs`

`wire_claude` (`:288-313`) builds a `ClaudeArgvOptions` inside the `spawn_blocking` closure from the owned values it
already clones (`command`, `exe`, `wire_cwd`, `wire_config_dir`, `wire_role`) and `wiring.authorize_peers` and
`wiring.channel`, and calls `crate::harness::wire_claude_argv(options)`. The `let wire = if wiring.channel { .. } else { ..
};` selection is deleted. `wire_omp` (`:342-355`) passes `&installed` instead of `&installed.extension,
&installed.overlay`. Nothing else in the file changes.

## 4. Tests: call forms only

Every call becomes the new form; no assertion, test name, fixture value or comment changes.

- `wire_claude_argv(a, b, c, d, e, f)` becomes `wire_claude_argv(ClaudeArgvOptions { argv: a, exe: b, cwd: c, config_dir: d,
  authorize_peers: e, role: f, channel: false })`; `wire_claude_channel_argv(..)` the same with `channel: true`.
  `tests/messaging/harness_wiring.rs` has no `use` lines (it gets `harness` through `use super::*` from
  `tests/messaging/main.rs:4`, which is out of scope): write `harness::ClaudeArgvOptions { .. }` there and add no
  import. That file's `wire_err` closure (`:478`) is a call site too. `tests/claude_channel.rs:12` and
  `tests/statusline.rs:13` change their `use a2amx::harness::{..}` lists: add `ClaudeArgvOptions`, drop
  `wire_claude_channel_argv` where it was imported by name.
- `wire_omp_argv(argv, Path::new("E"), Path::new("O"), true, None)` becomes `wire_omp_argv(argv, &Installed { extension:
  PathBuf::from("E"), overlay: PathBuf::from("O") }, true, None)` (`a2amx::omp::Installed`; in `tests/omp_wiring.rs` the calls are fully qualified, so write the type that way too, and
  change `use std::path::Path;` at `:3` to `use std::path::{Path, PathBuf};`).
- Use the field names in struct literals, not positional guesses; where a test passes a named local, use field init
  shorthand. No helper function is added to any test file.

## 5. Order of effects

None: both functions are pure over their inputs except `take_user_settings` (reads the `--settings` file under `cwd`)
and the status-line resolution (reads files under `cwd` and `config_dir`), whose order inside the body is unchanged.
A rejected call leaves nothing behind: it returns an error from `take_user_settings`, or from `merge_settings`
(`harness.rs:920`, `:935`, `:945`, after the status-line files were read), before any argv is returned, as today.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| the two Claude wrappers differ only in `channel` | `src/harness.rs:511-547` | read |
| `ClaudeArgvOptions` and `claude_argv` are private and used only by the wrappers | `src/harness.rs:501,519,538,549`; `grep -rn "claude_argv\|ClaudeArgvOptions" src` shows only those | probed |
| one production caller of each public function | `src/commands/launch.rs:298-300,350`; `grep -rn "wire_claude\|wire_omp_argv" src` | probed |
| test call sites: `harness_wiring.rs` 24, `statusline.rs` 5, `claude_channel.rs` 2, `omp_wiring.rs` 4 | `grep -cE '(wire_claude_argv\|wire_claude_channel_argv\|wire_omp_argv)\(' ` per file | probed |
| `omp::Installed` has exactly `extension` and `overlay`, both `PathBuf`, and is `pub` in the `pub mod omp` | `src/omp.rs:9-12`, `src/lib.rs:39` | read |
| `omp.rs` does not name `harness` | `grep -n harness src/omp.rs` | probed |
| the three findings are the only ones in `harness.rs` | `target/scratch/base-3j51/findings.tsv` | probed |
| docs name none of these functions as current API | `grep -rn "wire_claude_argv\|wire_omp_argv" docs/*.md README.md` returns nothing (only older specs, history) | probed |
| launch-path tests reach `wire_claude` and `wire_omp` through `wired_command`: Claude with and without channel `tests/claude_channel.rs:620-680` and `tests/team/dry_run.rs:517-521`; peer authorization `tests/attach_cli/attach_session.rs:255-300`; role `tests/team/dry_run.rs:548-563` (a team dry run, no daemon); OMP `tests/omp_wiring.rs:39,72` | read (consultant) |

## 7. Out of scope

`wire_agy_argv` (4 arguments), `take_user_settings`, `Wiring` in `launch.rs`, the other Excess Number of Function
Arguments rows (`session/native.rs:47`, `messaging/envelope.rs:17`, `client.rs:155`, `dry_run.rs:67`), the String Heavy
and Primitive Obsession rows that exist for the harness module, the length of `harness.rs` (1,100 lines, over the goal; a
split by harness is a separate spec), the test findings in the four test files, any rename, `CHANGELOG.md`.

## 8. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass (judge: the
   architect's fresh run).
2. `scripts/codescene-count.sh compare` of the baseline (tree `15398ff`, 803) against the staged tree shows the three
   `src/harness.rs` Excess Number of Function Arguments rows gone and no added key; any added key is explained in the
   review record (judge: the architect).
3. `git diff --stat` names only the six files of section 0's scope.
4. `grep -rn "wire_claude_channel_argv" src tests` matches nothing; `grep -rn "fn claude_argv" src` matches nothing
   (judge: the architect).
5. Every test body outside the call expression is unchanged: `git diff` of each test file shows only call-site lines and
   imports (judge: the architect, reading the diff).
6. Mutation pass (tester, scratch snapshot, the bounded-run rules of AGENTS.md, narrow-then-full run per Amendment 1; M1 to M6 are all
   isolated: they change struct fields and argument order, none touches the exe value or a spawn, though `wire_claude`
   calls `current_exe()` for the exe value, which the mutants leave alone): M1 the
   launch call passes `channel: !wiring.channel`; M2 it passes `authorize_peers: !wiring.authorize_peers`; M3 it drops
   `role` (`None`); M4 `wire_omp_argv` swaps `installed.extension` and `installed.overlay`; M5 `wire_claude_argv` ignores
   `options.channel` (always false); M6 it ignores `options.config_dir` (uses `cwd`). Each must be killed by a named
   test or reported SURVIVED with a class. A survivor on the launch path (M1 to M3) that is not killed by a launch-path test (a daemon launch or a team
   dry run, both through `wired_command`) is a no-seam or gap row for `docs/verification-debt.md` and goes to the owner for approval.
   Expected killers: M1 `tests/claude_channel.rs:620-680` and `tests/team/dry_run.rs:517-521`; M2
   `tests/attach_cli/attach_session.rs:255-300`; M3 `tests/team/dry_run.rs:548-563`; M4 `tests/omp_wiring.rs:188` and the
   daemon OMP launch tests; M5 `tests/claude_channel.rs:556-590` and `tests/messaging/harness_wiring.rs:131,151`; M6 the
   `harness_wiring.rs` test near `:615-700` that reads the global status line from `config_dir`.

## Amendment 1: how each mutant is run

A tester whose runtime rules forbid running the whole suite when narrower tests answer the question blocked on item 6
(`m_12613`). A failing named test is a conclusive kill, so the full suite is needed only to confirm a survivor.
Section 8 item 6 therefore reads: run each mutant first against the tests named as its expected killer (build the
mutated snapshot, run those test targets or test names with `cargo test --test <target> <name>`); a mutant that makes a
named test fail is KILLED. A mutant that passes every named killer, or whose named killer cannot be run, is then run
against the full `cargo test` before it may be reported SURVIVED; only that full run, not the narrow one, decides a
survivor. The bounded-run rules, the isolation marks, the scratch location and the cleanup are unchanged. No expected
killer, mutant, scope file or acceptance item other than item 6's run form changes.

## Amendment 2: one binding for the repeated `Installed` in one test

The architect's fresh CodeScene compare on the developer's tree (803 to 801) shows the three `src/harness.rs` rows gone
but one added key: `tests/omp_wiring.rs` Large Method, 86 lines, for
`wire_omp_argv_inserts_before_a_separator_and_honors_authorize_peers`. The test passes the same
`&a2amx::omp::Installed { extension: PathBuf::from("E"), overlay: PathBuf::from("O") }` at five call sites, and rustfmt
expands each literal to six lines. Section 4 ("call forms only, no helper") did not foresee that. Section 8 item 2
("no added key") stands and takes precedence. In that one test only, bind the value once at the top,
`let installed = a2amx::omp::Installed { extension: PathBuf::from("E"), overlay: PathBuf::from("O") };`, and pass
`&installed` at the five sites. The test's `argv` closure, expected vectors and assertions do not change, and no other
test or file changes. Item 3 (diff stat names only the six files) is unchanged. The count compare must then show no added key; if the test is still
flagged, report it instead of splitting the test.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); developer Antigravity CLI Gemini 4 Hydrogen (Medium); tester openai-codex/gpt-5.6-luna (first pass, lost to a computer restart, not run) then openai-codex/gpt-6.1-terra. BLOCKED/amend cycles: 1 (Amendment 1), plus Amendment 2 for a measured added finding.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the import rule did not fit `harness_wiring.rs` (it takes its names from `use super::*`); the `wire_err` closure at `:478` is a call site; `omp_wiring.rs` needs `PathBuf` (process) | spec reworded to path-qualified names, call sites and import listed |
| draft review | consultant | section 5 said the wiring only fails in `claude_argv`; `merge_settings` also errors (`harness.rs:920,:935,:945`) | sentence corrected |
| draft review | consultant | mutants M1 to M6 needed an isolation note (`current_exe` in `wire_claude`); M3's killer is the team dry run, not a daemon launch test; `channel` is read three times, not two | notes and anchors fixed |
| tester pass | tester | its runtime rules forbid a whole-suite run per mutant (m_12613) | Amendment 1: named killers first, full suite only for a survivor |
| tester pass | tester | first fresh baseline ran in the main checkout (runner lacked a `cd`); discarded, tracked files verified untouched | disclosed, rerun in scratch |
| tester pass | architect | computer restart interrupted the first pass | treated as not run; scratch deleted; tester reset and re-assigned |
| architect review | architect | fresh CodeScene compare: 803 to 801 with one added key, `tests/omp_wiring.rs` Large Method (86 lines): the spec's "call forms only" did not foresee rustfmt expanding five `Installed` literals | Amendment 2: one `let installed` in that test; compare then 803 to 800, no added key (engineering) |
| architect review | architect | Amendment 2 said five call sites; the test has four (miss of the architect, found by the developer) | recorded |
| tester pass | tester | own mutant O1 (`launch.rs` passes `cwd` as `config_dir`) SURVIVED the full suite: no launch-path test pins the global status-line lookup (gap, launch path; the old positional call passed the same value) | owner approval needed; push held at the owner's request (Majel m_12626); closed by a test-only follow-up spec |

Mutants M1 to M6 and O2 (swapped `Installed` fields in the launch call) were killed by named tests. Fresh checks: `cargo fmt --check`, `git diff --check`, clippy `-D warnings` clean; full `cargo test` 2,055 passed before Amendment 2, `omp_wiring` rerun after it (9 passed). CodeScene 803 to 800: the three `src/harness.rs` Excess Number of Function Arguments rows gone, no added key. Tags: the Claude merge is `engineering`; the OMP half is `engineering, borderline` (consultant); Amendment 2 is `engineering`. The consultant noted `ClaudeArgvOptions` reads oddly for a public type whose fields are all required (`ClaudeWiring` would say more); the spec forbids renames.
