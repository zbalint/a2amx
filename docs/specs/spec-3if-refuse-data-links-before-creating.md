# Spec 3if: a harness data link the plan refuses is refused before anything is created through it

## 0. Status

LOCKED after consultant reviews m_10112 and m_10114 (all findings applied; no third review). Context `a2amx-3if-ensure-before-plan`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Owner decision 2026-11-29: "ok" to scheduling this as its own spec (residual recorded in spec 3hg, section 4, first bullet).

Scope (may edit): `src/confine/harness_data.rs`, `src/confine/builder.rs` (`PlanBuilder::new` becomes `pub(super)`, nothing else), `src/confine.rs` (one `pub use` line), `src/daemon/launch.rs` (replace two calls by one), `tests/confine/harnesses.rs` (new tests). `docs/architecture.md` has no mention of the call order (grepped); the architect removes the closed row in `docs/verification-debt.md` (line 8, the symlinked-parent residual), the developer does not touch it.
Does not touch: `ensure_data_dirs`, `ensure_data_files`, `secure_data_dir`, `ensure_sidecars` and their existing tests (they stay the creation primitives, called directly by the tests that exist); any refusal rule or its text; `validate_harness_data_paths`; the plan's order; CHANGELOG (the architect adds the line).

## 1. Why

`launch.rs:141-142` creates missing harness data directories and OMP sidecars (`ensure_data_dirs`, `ensure_data_files`) before `plan_with_preflight` (`launch.rs:144`) runs the refusals. The plan already refuses a harness data source or path whose link target the owner never allowed: the a2amx state directory, the runtime directory, `$HOME`, a mandatory hidden root (`check_write_allowed`, `check_write_runtime_allowed`) and a path outside its harness root (`check_inside`), all in `validate_harness_data_paths`. Every data directory is a direct child of a checked source (OMP: `~/.omp/agent` and `~/.omp`; Claude: `~/.claude`; Agy: its root), and the sources are validated first, so a link at a source is refused today; the defect is only the order. With `~/.omp/agent` a link to the a2amx state directory (the case in `symlinked_harness_data_paths_are_refused_before_setup`, `tests/confine/harnesses.rs:489`) `ensure_data_dirs(Omp)` succeeds and creates `agent/sessions`, `agent/projects`, `agent/cache`, `agent/blobs` in the state directory, and `ensure_data_files(Omp)` reads the link target as `agent`; when that target holds a `*.db` file it creates `<name>.db-wal` and `-shm` beside it (0600, `create_new`; an existing sidecar is left alone). In a real layout the message database is `<root>/state/messages.db`, so a link to the a2amx `state/` subdirectory puts sidecars next to the live database; the test fixture seeds a `.db` file in its link target to show the mechanism. The plan refuses afterwards. No mode changes (spec 3hg); what remains is files and directories created where the plan says nothing may be written.

Alternatives rejected:
- Moving `ensure_*` after the plan: the plan reads which data directories exist (`harness_data`, `mount_harness_data`), so a directory created afterwards is never mounted (spec 3hg).
- Resolving a missing path through its deepest existing ancestor in the validation (the first draft): not needed, since every data path hangs off a validated source, and `check_write_allowed` canonicalizes its argument and fails on a missing path, so the change would have refused every fresh launch.
- A containment check inside `ensure_data_dirs` alone: it has no `ConfineRequest`, so it cannot see an operator's `write = [...]` that deliberately opens a link target; it would refuse a launch that works today.
- A separate public check function the caller must remember to call first: the order would be a caller's job and would need a daemon-level pin and a real `bwrap`.

## 2. Change

0. `builder.rs`: `fn new` of `PlanBuilder` becomes `pub(super) fn new` (it is private today and `harness_data.rs` is a sibling module; E0624 otherwise).
1. `harness_data.rs`: extract the computation of the explicit writes in `bind_harness_data` (`request.write` entries through `user_path` and `canonical_if_exists`, as a `BTreeSet`) into one private `PlanBuilder` method that `bind_harness_data` and the new function both call. Behaviour unchanged.
2. `harness_data.rs`: a new `pub fn prepare_harness_data(request: &ConfineRequest, harness: Harness, host: &Host) -> Result<()>`: builds `PlanBuilder::new(host, harness)?`, runs `validate_harness_data_paths(&harness_data(harness, &builder.home), &explicit_writes)`, and only if that returns `Ok` calls `ensure_data_dirs(harness, &host.home)` and `ensure_data_files(harness, &host.home)`. Nothing is created before the validation has passed. Re-exported from `confine.rs` next to `ensure_data_dirs`; those two stay `pub` because the existing tests call them directly.
3. `launch.rs`: replace the two calls at `:141-142` by `confine::prepare_harness_data(&confine_request, harness, &host)?` (`host` is already built above them).

Order of effects in the launch closure after this spec: bwrap resolved and preflighted, `ensure_empty_file(&layout)`, `Host` built, **validation (no side effect)**, data directories, sidecars, `ensure_grant_dirs`, `plan_with_preflight` (validates again, mounts). A request the validation refuses leaves nothing created by this step; `ensure_empty_file` already ran, as before.

## 3. Pins

Public seam: `confine::prepare_harness_data` (tests call it with a `Fixture` host, as `confine::plan` tests do). Tests go in `tests/confine/harnesses.rs`, named for the behaviour.

| Test | Fixture | Expected | Fails on old code |
| --- | --- | --- | --- |
| `prepare_refuses_a_data_link_into_the_state_dir_and_creates_nothing` | OMP; `~/.omp/agent` is a link to the state dir; a `messages.db` file seeded in the state dir (the fixture's `state`, the link target) | `Err` with the text `writable path <state canonical> overlaps the a2amx directory`; the state dir has no `sessions`, `projects`, `cache`, `blobs`, no `messages.db-wal`, no `messages.db-shm` | yes (an old `ensure_*` pair returns `Ok` and creates all of them; the test is the pin written first, run against a scratch `prepare` that only calls the two `ensure_*`) |
| `prepare_creates_data_for_a_fresh_home` | OMP, `~/.omp` exists with a real `agent` dir holding `a.db`; `agent/sessions` missing | `Ok`; `agent/sessions` exists (0700); `a.db-wal` and `a.db-shm` exist | no (contract test: the old pair does the same) |
| `prepare_creates_through_a_link_the_operator_opened` | OMP; `~/.omp/agent` is a link to the fixture's temp root (an ancestor of home and the state dir); `write = ["<temp root>"]` | `Ok`; `sessions` exists inside the target | no (contract test) |
| `prepare_refuses_the_same_link_without_the_operator_write` | same link, empty request | `Err` mentioning `$HOME` (`writable path $HOME is not allowed`); nothing created in the target | yes |

The fixture of rows 3 and 4 is chosen so that the link target is refused only when it is not explicit (`check_write_allowed`: `!explicit && is_within(home, path)`), so the `explicit` argument is observable; the developer probes the exact text once and records it.

Mutants (tester): drop the validation call from `prepare_harness_data` (row 1 and row 4 fail); validate but ignore the explicit set (row 3 fails); validate after the creation (row 1 fails); call only `ensure_data_dirs` and drop `ensure_data_files` (row 2 fails on the missing `a.db-wal` and `a.db-shm`); discard the validation's `Err` with `let _ =` (rows 1 and 4 fail). Using `host.home` instead of `builder.home` for `harness_data` is equivalent under a canonical `HOME`: record it as equivalent if tried, do not "fix" it.

## 4. Claims (verified before locking)

| Claim | Where | How |
| --- | --- | --- |
| Every data dir and file hangs off a validated source | `harness_data.rs:~56-121` (`claude_data`, `omp_data`, `agy_data`), `:264-268` (`DataRoots::new`) | read (consultant) |
| The plan refuses an `~/.omp/agent` link into the state dir with the state-dir text | `tests/confine/harnesses.rs:527-546` | read |
| `ensure_data_dirs` succeeds and creates under that link; `ensure_data_files` creates sidecars next to a database found in the target | `harness_data.rs:~312-326`, `:360-396` | read |
| `check_write_allowed` canonicalizes its argument and fails on a missing path | `confine.rs:~264`, `:202-211` | read |
| `PlanBuilder::new` is private to `builder.rs` today | `builder.rs:164`, one caller `:79` | read (consultant) |
| `explicit_writes` is exact equality against canonicalized write entries | `harness_data.rs:~486-490` | read |
| `ensure_data_dirs` and `ensure_data_files` have no other production caller than `launch.rs:141-142` | `rg ensure_data src` | probed |
| `host.home` is the `HOME` the closure reads, and the same value is passed to `ensure_*` today | `launch.rs:129-141` | read |
| No daemon test asserts an `ensure_*` error text | `rg "is not a directory" tests` | probed (consultant) |

## 5. Out of scope

`ensure_grant_dirs` (it already refuses links itself); the plan's mount logic; any permission change; error-text changes; a daemon-level ordering pin (the order now lives inside one function); resolving missing paths.

## 6. Acceptance

`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; the pins of section 3, row 1 and row 4 shown failing against a scratch `prepare` that only calls the old pair, then passing; whole-tree cs not above 821; the touched files' cs not below their current score. Tester pass with the mutants above. Design read by the consultant (extracted method clearer than before; `prepare_harness_data` one responsibility).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (read-only); developer a2amx-senior-developer (agy, Gemini 4 Hydrogen Medium, no advisor); tester a2amx-tester (omp, opencode-go/deepseek-v4.1-flash, advisor attached). BLOCKED/amend cycles: 0. Design read: consultant, m_(design read of this diff), verdict acceptable.

| Found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Before the draft | architect | Draft 1 resolved a missing path through its ancestors in the validation (`canonical_through_missing`) and called a separate `check_data_paths` before the creation | Wrong design (see next rows); rewritten |
| Draft review (m_10112) | consultant | Draft 1 would refuse every fresh launch (`check_write_allowed` canonicalizes and fails on a missing path); the resolver was not needed because every data path hangs off a validated source; row 1 and 2 did not test change 1; the ordering pin needed a real `bwrap`; a harm the draft did not name (sidecars created next to a `*.db` found in the link target) | Spec rewritten: validate with the existing function first, one entry point |
| Second review (m_10114) | consultant | `PlanBuilder::new` is private to `builder.rs` (E0624 from a sibling module); a mutant row named the wrong pin; the real database is under `state/`, not the layout root; the matching `docs/verification-debt.md` row was not in the spec | `builder.rs` added to scope, row fixed, wording fixed, row deleted at acceptance |
| Assignment | architect | The ASSIGN told the developer to put the tests in a new file `tests/confine/harness_prepare.rs` while the locked spec named `harnesses.rs` (a 1,392-line file) | Deviation recorded; accepted (smaller files are the project's goal); the spec text was not amended |
| Tester pass (m_10124) | tester | Gap: mutant M6 (validation over directories only) survives, because no test drives `prepare_harness_data` with a data-file link (`~/.claude.json`); a refusal path may not stay open | Developer added `prepare_refuses_a_claude_home_file_link_to_outside_home_and_creates_nothing`; the tester confirmed M6 and M1 killed (m_10133) |
| Tester pass | tester | Observation: the validation now runs before `check_request_limits`/`grant::validate`, so a request invalid in both places reports the data-link error first | Accepted: no side effect before any refusal; no test for the combined case |
| Tester pass | tester | Observation: `host.home` vs the canonical home differ only when `HOME` is itself a link, and then only for `~/.claude.json` | Accepted: the code uses the canonical home like `bind_harness_data` |
| Design read | consultant | The extracted method `explicit_writes` had the name of a builder field with a different meaning; a vague test name; `claude_json_canon_parent` misnamed | `engineering`: renamed to `requested_write_targets`, `prepare_creates_missing_data_dirs_and_db_sidecars`, `claude_json_in_home` |
| Design read | consultant | Claimed `fixture._root` has no other readers and proposed renaming it | Declined: about 40 existing test sites read it; the rename would touch many files for a name. The consultant's claim was false (the architect checked) |
| Design read | consultant | `ensure_data_dirs` and `ensure_data_files` stay `pub` only for tests, so a future caller can skip the validation | Follow-up, not done: make them private and move the Agy test onto `prepare_harness_data` |

Tags: all changes `engineering`; none `cs-driven`. Whole-tree cs unchanged at 821. Closed ledger row: the data-directory-before-plan residual (spec 3hg section 4).
