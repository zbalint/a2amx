# Spec 3is: split `grant::denial_help` and `grant::parse_accepted` into named steps

## 0. Status

LOCKED after consultant review m_10571 (applied: acceptance wording, characterization pins, redundant guard dropped, pre-classified mutants; no rule of the target shape changed). Context `a2amx-3is-grant-split`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `7b38025`.

Scope (may edit): `src/grant.rs` (the functions in section 2); `src/commands/sessions.rs` (the one call of `denial_help`, one argument fewer); `tests/grant.rs` (the five `denial_help` call sites lose their `grant::all()` argument, nothing else); new `tests/grant_help.rs` (the characterization pins of section 3); `docs/verification-debt.md` only if a row is needed. The architect (not the developer) updates row 5b of `docs/cs-false-positive-candidates.md` in the accept commit.
Does not touch: the `GRANTS` table and every const above it; `lookup`, `validate`, `render_list`, `edit_distance*`, `consent_*`, `escape_notice`, `render_accepted` (no finding); `src/commands/grants.rs`, `src/suggest.rs`, `src/team/`, `src/wire.rs`; the unit test in `src/grant.rs`; docs (no responsibility moves).

## 1. Why

`cs check src/grant.rs` scores 7.81 with seven findings, all from two functions: `denial_help` (line 511: Complex Method cc 19, Large Method 128 lines, Bumpy Road 2 bumps, five arguments) and `parse_accepted` (line 649: Complex Method cc 12), plus the two file-level findings (Overall Code Complexity, String Heavy Function Arguments) that those functions drive. `denial_help` builds a five-part help text (access summary, hidden paths, grant hints, the uncovered-default hint, session overrides) in one body; each part is an independent decision over the same `ConfineInfo`. `parse_accepted` validates one project entry inline in a loop that also checks the document shape.

Rejected: a parameter object for `denial_help` (it would only move the argument count; the count falls because `rows` is dropped, see below); making `denial_help` a struct with a method per section (one caller, no state shared beyond the arguments); splitting `grant.rs` into files (cohesive, 898 lines, one responsibility: the table and its text).

Dropped parameter: `denial_help(.., rows: &[Grant], ..)` is always called with `grant::all()` (the one production call and every test call; claim C3). The table is a module constant, so the helpers read `all()` and `rows` goes away; `consent_lines` and `escape_notice` keep their `rows` (their tests pass a custom table, claim C4).

## 2. Target shape

Output bytes do not change. `denial_help` keeps its name and visibility; its signature becomes `(info: &ConfineInfo, cwd: Option<&str>, default_hides: &[String], exists: &dyn Fn(&str) -> bool) -> String`.

- `denial_help` calls the helpers in this order and concatenates: `access_summary`, `hidden_line`, the literal `to open a denied path:\n`, `grant_hints`, `uncovered_default_hint`, the two fixed hint lines (unchanged text), `session_overrides`.
- `fn present_default_hides(info, default_hides, exists) -> Vec<String>`: empty when `info.no_default_hides`; otherwise the default hides that exist and that no `info.unhide` entry equals (both sides trimmed).
- `fn access_summary(info, cwd) -> String`: the `confinement:` line (with `; harness config` when the `harness-config` grant is present, that grant not listed among the names, `none` when no other grant), the `writable:` line, the `read-only:` line and the `protected` line.
- `fn hidden_line(info, present_defaults) -> String`: the `hidden (present on this host): ...` line over present defaults then `info.hide`, or `hidden: nothing from the default set is present`.
- `fn grant_hints(info, exists) -> String`: one `  {paths}  grant {name} ({scope})` line per table row the session lacks whose distinct unhide and socket paths exist, in table order.
- `fn present_paths(row: &Grant, exists) -> Vec<&'static str>`: the distinct existing paths of one row, unhides first, then sockets.
- `fn uncovered_default_hint(present_defaults) -> String`: empty when every present default is a row's unhide or socket path (compared with trailing `/` trimmed); otherwise the `--confine-unhide PATH (no grant opens it)` line.
- `fn session_overrides(info) -> String`: the `this session also unhides:` line then the `this session also hides:` line, each only when non-empty.
- `parse_accepted` keeps its signature: empty text gives an empty map; `toml::from_str`; the `projects` entry must exist, be a table and be the only key (one error text for the three failures, as today); each key must start with `/`; `known_grant_names(project, value)?` gives the project's set; an empty set is not inserted.
- `fn known_grant_names(project: &str, value: &toml::Value) -> Result<BTreeSet<String>>`: the project value must be a table with only a `grants` key holding a list of strings; names that are not table rows are dropped. Every error text is today's text.

Probe (text only, `cs check` without compiling, `target/scratch/3is-probe/grant.rs`): the file scores 9.68 with one finding, String Heavy Function Arguments (the file-level share of string-typed arguments). It scored 10.00 while `uncovered_default_hint` still took `info` for its redundant guard; the finding came back when the guard went. It is not chased: clearing it would need an artificial parameter. The developer does not add one; the finding is recorded as the residual of this spec. The developer compiles the probe; the probe was not compiled, so a deref or borrow adjustment (for example `exists(path)` on a `&&String`) is the developer's to make without changing the behaviour. The probe's `uncovered_default_hint` still takes `info` and checks `no_default_hides`; the guard is redundant (`present_default_hides` already returns an empty list in that case, as `src/grant.rs:603` is today), so the spec drops both the guard and the parameter. Every helper carries a one-line doc comment. The developer may rename a helper or change a private signature when it reads better, if the section 3 pins stay green and `cs check src/grant.rs` stays at the section 4 bound.

## 3. Pins

**Characterization pins first.** Existing tests leave these behaviours unpinned (consultant m_10571 F2); the developer writes them in new `tests/grant_help.rs` BEFORE the refactor, in the old five-argument form, shows them passing on the base, then drops the argument in the same edit as the call sites. Each is a named test: `denial_help` with empty grants prints `grants: none`; with `auto: true` prints `confinement: auto`; a present podman socket gives a `grant podman (session only)` line (a row with `team_default_ok` false; check the table); a non-empty `info.hide` follows the present defaults in the hidden line (`hidden (present on this host): <default>, <hide>`) and prints `this session also hides: ...`; an `unhide` entry with surrounding spaces still removes the default; a default ending in `/` (for example `~/.ssh/`) is not reported as uncovered when a row path matches without the slash (probe the real row to choose the value; if no row path can match, the pin is the `--confine-unhide` line for it and the mutant is classified equivalent); `parse_accepted` rejects `projects = 1`, a second root key next to a valid `projects` table, and a project value that is not a table, each with `is_err()` and the exact shared message for the first two. These are contract tests (green on the base).

The behaviour is otherwise pinned by existing tests, run unchanged but for the call-site edit: `tests/grant.rs` `denial_help_renders_a_typical_confined_session` (the whole text), `denial_help_respects_custom_hides_and_grants` (no default hides, unhide of a present default, a granted `ssh`, the uncovered `~/.docker`), `accepted_grants_validate_shape_and_absolute_keys` (some shape errors, not all; the pins above add the rest), `accepted_grants_round_trip_and_drop_unknown_names`, `accepted_grants_round_trip_keys_with_toml_delimiters`, `empty_project_grants_are_not_rendered`, and `tests/explain.rs` `exited_confined_explain_reports_denial_help` (through the binary).

Mutation plan (the tester runs it in a scratch snapshot; every mutant is killed by a named test or classified equivalent, unobservable, no seam or gap): the tester proposes the list. Pre-classified (fixed table, no seam to vary it): the dedup `contains` in `present_paths` and the unhides-before-sockets order are equivalent today because no table row has both lists or repeats a path (read `src/grant.rs` table; the tester confirms or kills them). At least: `present_default_hides` ignores `no_default_hides`, ignores `unhide`, drops the `trim`; `hidden_line` swaps present defaults and `info.hide`, the empty branch inverted; `grant_hints` shows a granted row, shows an empty-path row, duplicates a path, orders sockets before unhides; `present_paths` skips the `contains` dedup; scope text swapped; `uncovered_default_hint` drops the trailing-`/` trim, inverts the filter, empty case emits a line; `session_overrides` drops one line; `access_summary` drops `; harness config`, `none`, the `harness-config` filter; `parse_accepted` accepts a second root key, accepts a non-table `projects`; `known_grant_names` keeps unknown names, accepts a second project key, accepts a non-string grant. The tester also asks what the spec does not say (a project key `/` alone, duplicate grant names in a list).

A gap on a mutant the existing tests do not kill is closed with a named test in `tests/grant.rs` (the file is 989 lines: add the test in a new `tests/grant/` module only if the file would pass 1,000; otherwise append), by amendment, not by a debt row; there is no security or delivery path here, but the confinement help is what an operator reads to open a denied path, so a wrong line misleads.

## 4. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass (run as in `AGENTS.md`).
- `CS_DISABLE_VERSION_CHECK=1 cs check src/grant.rs` reports at most one `warn:` line, `String Heavy Function Arguments`, and a score of 9.68 or better; whole tree (`git ls-files '*.rs' > list; cs check --file-list list`, count `^warn:`, adding `tests/grant_help.rs`) is 781 or fewer (787 before).
- The build compiles every `denial_help` call with four arguments, and `rg -n "grant::all\(\)" tests/grant.rs src/commands/sessions.rs` shows no `denial_help` call among its hits (`escape_notice`, `consent_lines` keep theirs); `rg -n "fn (present_default_hides|access_summary|hidden_line|grant_hints|present_paths|uncovered_default_hint|session_overrides|known_grant_names)" src/grant.rs` finds each once.
- `git diff --stat` touches only the scope files; no literal text is added or changed in `src/grant.rs`: the set of distinct string literals is identical before and after (the three identical `must contain only a projects table` literals may become one; the tester compares).
- Judge for readability: the architect and the consultant (design read).

## 5. Claims (read or probed before locking)

| # | Claim | Where | How |
| --- | --- | --- | --- |
| C1 | `denial_help` has one production caller | `src/commands/sessions.rs:219` | read (`rg -n "denial_help" src tests`) |
| C2 | `parse_accepted` has one production caller; its tests check `is_err()` only, no message, and omit a non-table `projects`, a second root key and a non-table project value | `src/commands/grants.rs:48`; `tests/grant.rs:160-175` | read (consultant m_10571) |
| C3 | Every call passes `grant::all()` as `rows` | `src/commands/sessions.rs:223`, `tests/grant.rs:37,81,89,103,121` | read |
| C4 | `consent_lines` and `escape_notice` tests pass a custom table, so their `rows` stays | `tests/grant.rs:206-257` | read |
| C5 | The probe scores 9.68 with one finding (String Heavy Function Arguments) | `target/scratch/3is-probe/grant.rs` | probed (`cs check`, text only) |
| C6 | Output order today: summary, hidden, `to open a denied path:`, grant hints, uncovered default, two fixed lines, unhides, hides | `src/grant.rs:543-642` | read |
| C7 | The three `projects` shape failures share one error text | `src/grant.rs:655-663` | read |
| C8 | `src/grant.rs` is 898 lines; `tests/grant.rs` is 989 lines | `wc -l` | probed |

## 5b. Review disclosures

Dropping `rows` removes the seam that could have pinned `present_paths` dedup and order with a custom table; the review record says so. The `uncovered_default_hint` guard is dropped as redundant.

## 6. Out of scope

The `GRANTS` table and detection logic; `lookup` and the edit-distance helpers; `render_accepted`; `consent_*`; `explain` text; moving `grant.rs` code to another file; the two open CodeScene classification rows for the table.

## 7. Amendments

1. (Tester REPORT m_10581: two gap-class survivors.) M04: removing the default-side `trim` in `present_default_hides` survived, because the existing pins trim only the unhide entry. M34: removing `if !names.is_empty()` in `parse_accepted` survived, because only `render_accepted` pinned empty sets. Two more pins are added to `tests/grant_help.rs` (both contract tests, green on the base): `denial_help_default_with_surrounding_spaces_is_removed_by_a_trimmed_unhide` and `parse_accepted_leaves_out_a_project_with_no_known_grant`. The architect wrote them (tiny change, test only); the tester confirms by re-running M04 and M34 against them. Section 3's list gains no other mutant.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (harness `claude`, model not confirmed this session); developer (senior) Gemini 4 Hydrogen Medium; tester opencode-go/deepseek-v4.1-flash (advisor not exposed). BLOCKED/amend cycles: 0 BLOCKED; 1 amendment (two pins from the tester pass).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the 'string-literal multiset identical' acceptance check fails once the three identical `projects table` literals merge | reworded to the set of distinct literals |
| draft review | consultant | the claims table said `parse_accepted` errors were pinned; the tests check `is_err()` only and omit three shape cases; several branches had no pin (`none`, `auto`, `session only`, hide order, trims, trailing slash) | claim C2 corrected; eight characterization pins written first in `tests/grant_help.rs` |
| draft review | consultant | the `no_default_hides` guard in `uncovered_default_hint` is redundant; dedup and path-order mutants become equivalent once `rows` is dropped; the acceptance grep for four arguments cannot pass (multi-line calls, the definition matches) | guard and parameter dropped; mutants pre-classified; acceptance replaced by compile plus a grep of the old argument |
| draft review | architect | the probe scored 10.00 only while the redundant guard kept an `info` parameter; without it String Heavy Function Arguments returns (9.68) | accepted as the residual; the developer must not add a parameter to clear it |
| tester pass | tester | M04: the default-side `trim` in `present_default_hides` is unpinned | amendment 1: pin `denial_help_default_with_surrounding_spaces_is_removed_by_a_trimmed_unhide` (architect-written, tester-confirmed killed) |
| tester pass | tester | M34: `parse_accepted` inserts a project with an empty set; only `render_accepted` pinned empty sets | amendment 1: pin `parse_accepted_leaves_out_a_project_with_no_known_grant` |
| design read | consultant | `.filter(|_| root.len() == 1)` in `parse_accepted` reads clever: a predicate that ignores its argument hides an unrelated condition | rewritten as a `let (1, Some(projects)) = (..) else { bail! }` (cs-driven as drafted, engineering as rewritten) |
| design read | consultant | the `present_default_hides` doc comment omitted the subtle both-sides trim | comment extended |
| design read | consultant | `docs/cs-false-positive-candidates.md` row 5b stale | updated in this commit |

Architect misses: the draft pin list covered the entry-side trim but not the default-side trim, and the empty-set insert (the 3ir lesson, listing every guard, applied only partly); the probe's 10.00 depended on the redundant guard and was not re-measured after I dropped it until after the lock. Recorded, not fixed: the `uncovered_default_hint` and `grant_hints` closure shape (consultant F3, nit); `present_paths` dedup and order are equivalent only while the GRANTS table has no row with both unhides and sockets or a repeated path (no seam after dropping `rows`). Debt rows: none. Pre-existing flake seen once in a full run (not this spec): `tests/daemon/daemon_lifecycle.rs` `failed_start_after_the_tokens_are_written_removes_every_state_file` (isolated 5/5 pass; the documented flock race), not investigated.

Change tags: dropping `rows`, the seven helpers, `known_grant_names`, the pins: engineering (the consultant concurs); the `let (1, Some(..))` rewrite: engineering; `present_paths`: engineering (consultant: a concept of its own, not only a Bumpy Road fix). No remaining cs-driven change. `src/grant.rs` cs 7.81 to 9.68 (six findings gone); whole tree 787 to 781.
