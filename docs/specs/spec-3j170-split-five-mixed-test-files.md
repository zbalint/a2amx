# Spec 3j170: five test files are split by subject

## 0. Status

LOCKED. Location: main checkout, branch `develop`, base 593c27e. Developer scope: the
five files below, the new files, `tests/broker/main.rs` and `tests/team/main.rs` (`mod` lines),
`tests/confine/main.rs` (`mod` lines and the three shared helpers), and the rows of
`docs/verification-debt.md` that name a moved test's file.
`AGENTS.md` carries the owner's uncommitted edit and stays untouched.

## 1. Why

Each file holds two or three unrelated subjects, so a reader has to skim past one to find the other.
This is a move: no test body, helper body, name or assertion changes.

## 2. Target shape

| Today | New file | What moves there |
| --- | --- | --- |
| `tests/broker/sessions_and_naming.rs` | `tests/broker/tokens.rs` | the four token tests (distinct and replaced, refused for admin and session requests, admin token refused, status does not echo) and the helpers and constants only they use |
| | `tests/broker/identity_env.rs` | the five `session_identity_env_*` tests and what only they use |
| | `tests/broker/message_status.rs` | the visibility-and-hold-reason test and the observed-evidence test, `ready_recipient` and what only they use; `sessions_and_naming.rs` keeps naming, lifecycle and listing |
| `tests/confine/git_dirs_and_roots.rs` (removed) | `tests/confine/git_dirs.rs` | the git worktree, submodule, git-pointer, `commondir` and repository tests and their helpers |
| | `tests/confine/roots_and_symlinks.rs` | the harness data symlink, implicit-workspace and a2amx root tests and `link_claude_todos_to` |
| | `tests/confine/main.rs` | `plan_in`, `assert_writable`, `plan_refusal`, which both halves call |
| `tests/team/plan_and_status.rs` (removed) | `tests/team/plan.rs` | the `reset_targets`, `plan` and `inspect` tests (no daemon) and their helpers |
| | `tests/team/status.rs` | the `status` tests and `start_config_agent`, `start_fake_claude` |
| `tests/team/team_config.rs` (removed) | `tests/team/activity_config.rs` | the heartbeat and activity tests, `assert_activity_cycle` and the two ring constants |
| | `tests/team/confine_config.rs` | the confine table tests |
| `tests/gateway_background.rs` (removed) | `tests/gateway_background/main.rs` | `mod common;` (by `#[path]`), any helper both modules use |
| | `tests/gateway_background/gateway_proc.rs` | the lock, status, stop, log-open, tail and readiness-scan tests, and `run_gateway` (only they call it) |
| | `tests/gateway_background/launch.rs` | the bubblewrap rig and every test that launches the gateway |

The test target stays named `gateway_background`. A helper used by both halves of one split stays in
the file that keeps the original name (`pub(super)`, imported by the sibling; `created_id` is one), or in
that directory's `main.rs`, with the least visibility that compiles. Field order of a moved struct is
kept, since it sets drop order. Imports are trimmed to what each file uses.

## 3. Claims

| Claim | How |
| --- | --- |
| No CI workflow or script names these source files or modules, and `Cargo.toml` sets no explicit test target for them; only the target name `gateway_background` matters | read (architect, consultant) |
| A directory with `main.rs` is discovered as the target of the directory's name, as `tests/confine/` is | read; developer confirms with `--list` |
| Which helpers each half uses, beyond those named above | developer reads |
| Ledger: the message-status row names both `tokens.rs` and `identity_env.rs` afterwards; the gateway row names the path twice; the `reset_targets` row moves to `plan.rs` | read (consultant) |

A false claim is a BLOCKED. The trailing activity test of `team_config.rs` belongs to
`activity_config.rs`.

## 4. Verification (tester)

Per target (`broker`, `confine`, `team`, `gateway_background`), the leaf test names of
`cargo test -- --list` are the same multiset before and after (module paths change). Every function,
struct and constant of the old versions of the touched files appears exactly once, unchanged apart
from visibility, somewhere in the new versions of the same target, with the same attributes. `use`
lines are ignored. No mutants: no assertion changes.

## 5. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check`
  pass with `A2AMX_REQUIRE_NODE=1` and `A2AMX_REQUIRE_BWRAP=1`; the test count is unchanged.
- No file is over 1,000 lines.
- `scripts/codescene-count.sh` scan and compare against the base: the five Low Cohesion rows are
  expected to clear. A finding that only moved with its unchanged code to a new path is not a new
  finding and is listed as moved in the review record. A Low Cohesion finding on a new file, or any
  finding that did not exist before, is reported, not worked around.

## Amendment 1

The scan of the moved code reports four Code Duplication findings that the large files hid:
`identity_env.rs` (the named and unnamed tests) and `git_dirs.rs` (the two tests that make a hidden git
directory writable). Two helpers, the only body changes in this spec:

- `tests/broker/identity_env.rs`: `async fn probe_identity(admin: &mut Client, session: NewSession, out: &Path) -> (String, String)`
  sends `NewSession(session)`, takes the id with `created_id`, reads `out` with `probe_output` and
  returns `(id, text)`. The named, unnamed, overrides-request-env and ambient-role tests use it. The
  confined test keeps its own request.
- `tests/confine/git_dirs.rs`: `fn assert_pointed_git_directory_is_writable(fixture: &Fixture, git_dir: &Path, request: ConfineRequest)`
  creates the `direct` pointer repo to `git_dir`, plans it for the generic harness and asserts
  `git_dir` is writable. The two writable tests call it.

Every assertion and expected value stays. Acceptance section 5 then requires no added finding; if one
of these remains after its helper, that helper is reverted and the finding is reported.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED cycles: 0; amendments: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | Both confine halves call three helpers the draft gave no home, outside the edit scope | `tests/confine/main.rs` added to section 2 and the scope |
| Draft review | consultant | The tester check ("every item in exactly one new file") excluded items kept in retained files | Section 4 rewritten |
| Draft review | consultant | `primitives.rs` was a vague name; the broker file kept two subjects | Named `gateway_proc.rs`; `message_status.rs` added |
| Architect review | architect (scan) | The smaller files showed four duplication findings the large files hid; the draft allowed only a move | Amendment 1: two named helpers, all four gone |

Tester: no findings. Architect: full suite 2359 passed. CodeScene 226 to 221, none added. The five splits and both helpers are `engineering`.
