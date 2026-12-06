# Spec 3j11: the global-team directory guard keeps its protected paths in tables, and a team name has one slug step

## 0. Status

ACCEPTED (implementation committed with this record). Locked after consultant review (section 8); pin corrections in section 9. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j11-2026-12-06`. Developer plan file: `target/scratch/3j11/plan.md`.
Developer: senior (a safety path: a wrong prefix lets `team up` start a team in `/etc` or a home directory; the pins are the contract).

**Scope (may be edited):** `src/team/directory.rs`; one new test file `tests/team/global_guard.rs` with `mod global_guard;` added to `tests/team/main.rs` (alphabetical). No existing test is edited or moved.
**Does not touch:** `src/team.rs` and `src/team/validate.rs` (finished, 3j10), `src/commands/`, `docs/` (no responsibility moves: `directory` still owns the global-team guard and the team-name slug), `CHANGELOG.md` (no user-visible change), `Cargo.toml`, `.semgrep/`, `scripts/`, every other test.
Public test seam: `team::check_global_allowed(cwd, user_home, root)` and `team::team_name_for(dir, remedy)`, as `tests/team/parse_and_guards.rs` already uses them; no private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/team/directory.rs` has four (score 8.95): Bumpy Road (2 bumps) in `team_name_for` (`:6`), Complex Method in `system_reason` (cc 9, `:98`) and `container_reason` (cc 11, `:165`), and a Complex Conditional in `container_reason` (`:198`).

The design reading, not the numbers: the two `*_reason` functions are data (which directories a global team file may not start in) written as code. `system_reason` builds a 28-entry array of paths inside the function body and then hand-codes a WSL case and a Windows-folder case with five repeated `components[n].as_os_str().to_string_lossy().eq_ignore_ascii_case(..)` chains; `container_reason` inlines a 13-entry list and four conditions. A reader who must add or audit a protected path has to read both bodies. A senior developer would name each list once as a constant table, name the one repeated predicate (a path component equals a name, ignoring case), and give each WSL/Windows condition a name. `team_name_for` mixes slugging a directory name (a loop with a nested branch) with bounding and validating it; slugging is its own step.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `check_global_allowed` and `team_name_for` are the only public items (re-exported by `src/team.rs`); `home_reason`, `system_reason`, `container_reason`, `is_mnt_drive` are private. Callers: `src/team.rs:302`, `src/commands/team.rs:157,166`. | `src/team.rs:15`, `src/commands/team.rs` | read |
| The reason is the first of `home_reason`, `system_reason`, `container_reason` that answers; the order matters (a home directory is refused as `your home directory`, never as a container). | `src/team/directory.rs:46-50`, `tests/team/parse_and_guards.rs:263-286` | read |
| Today's pins (`is_err` only in `global_guard_rejects_protected_directories_in_order`; reasons asserted only in the `global_guard_characterizes_*` tests, `:255-350`): `/`, home, hidden under home, user-data `Documents` only, system paths `/state/project`, `/etc`, `/etc/x`, `/usr/local`, `/var/log/x`, `/MNT/WSL`, `/MNT/C/Windows`, `/mnt/C/users/x` (a length-5 Windows home), containers `/home`, `/tmp`, `/var`, `/mnt/c`, `/home/other`, `/Mnt/c/Users/u`; allowed `/mnt/c/p`, `/mnt/c/Users/x/p`, `/var/www/p`, `/srv/p`, `/tmp/p`. Not pinned: 9 of the 10 user-data names, 22 of the 25 system prefixes (not `/etc`, `/usr`, `/var/log`) and `/mnt/wslg`, three of the four Windows folders, 9 of the 13 containers, `/Users/x`, `/mnt/<letter>/Users` of length 4. So most entries of each list can be dropped or misspelled without a failing test. | `tests/team/parse_and_guards.rs:97-160,255-350` | probed (read every assertion; assertions, not test names) |
| The system-prefix match is case-sensitive (`starts_with` on paths) except the `/mnt/wsl`, `/mnt/wslg` and Windows-folder cases, which ignore ASCII case. `/mnt/wsl` and `/mnt/wslg` in the array are covered by the WSL case (`components[1]` equals `mnt`, `components[2]` equals `wsl` or `wslg`, ignoring case, is a superset of the exact `starts_with`), so dropping those two array entries changes nothing. Note: neither the WSL case nor `is_mnt_drive` checks that `components[0]` is the root, so today a relative `x/mnt/wsl` or `a/mnt/c` is refused; the target keeps index-based checks with no root check (behaviour preserved; the differential covers relative paths). | `:98-163` | read (the consultant tries to falsify this) |
| `is_mnt_drive` indexes `components[1]` and `[2]` and panics on a shorter list; both call sites guard the length (`>= 3`, `== 3`, `>= 4`). A safe `get`-based version answers `false` for a short list, which is what the guards produce. | `:98-163,194-218` | read |
| In `team_name_for`, a dash is only pushed before an alphanumeric byte, so the slug never ends with `-` while its length is at most 40; the `while name.ends_with('-') { pop }` loop matters only after the 40-byte truncation, and trimming trailing dashes unconditionally gives the same string. The slug is ASCII, so `truncate(40)` cannot split a character. | `:6-45` | read |
| `tests/team/parse_and_guards.rs` has its own warns that are not this spec's scope. | cs | read |

## 3. Target shape

`src/team/directory.rs`, behaviour-preserving. Names the architect probed in a scratch copy (`CS_DISABLE_VERSION_CHECK=1 cs check --file-name src/team/directory.rs < scratch.rs`: score 10.00, no warn); the developer keeps this shape and may rename for clarity, not restructure.

1. Four constant tables at the top of the module, each with a one-line comment saying what it protects (the `SYSTEM_DIRECTORIES` comment names `is_wsl_system` as the owner of `/mnt/wsl` and `/mnt/wslg`, so an auditor does not read WSL as unprotected): `USER_DATA_FOLDERS` (the ten names `home_reason` lists), `SYSTEM_DIRECTORIES` (the 28 current entries minus the a2amx `root`, which is a parameter, minus the two WSL entries `/mnt/wsl` and `/mnt/wslg` that `is_wsl_system` covers: 25 paths), `WINDOWS_SYSTEM_FOLDERS` (four names), `TOP_LEVEL_CONTAINERS` (thirteen paths).
2. `fn is_component(components: &[Component<'_>], index: usize, name: &str) -> bool`: the component at `index` exists and equals `name` ignoring ASCII case. It replaces every repeated `components[n]...eq_ignore_ascii_case` chain.
3. `is_mnt_drive(components)` rewritten with `is_component` and `get` (index-based, counting every component, no root check), plus three small named predicates over the same slice: `is_wsl_system` (`/mnt/wsl`, `/mnt/wslg`, ignoring case), `is_windows_system` (a drive's `Windows`, `Program Files`, `Program Files (x86)`, `ProgramData`), `is_windows_home` (a drive's `Users` or `Users/<name>`: length 4 or 5). The developer may instead return the components after `/mnt/<letter>` from one function and match slice patterns on it (container: empty; Windows system: first is a Windows folder; Windows home: `[users]` or `[users, _]`), if the pins and cs agree; either shape is acceptable.
4. `home_reason` unchanged in behaviour (its user-data list becomes the table); `system_reason` is `cwd.starts_with(root)` or a prefix in `SYSTEM_DIRECTORIES` or `is_wsl_system` or `is_windows_system`; `container_reason` keeps its four checks in the current order (container table, direct child of `/home` or `/Users`, `/mnt/<letter>`, then `is_windows_home`) with the same reason strings. If the probe of the final text shows a cs warn, split the longest condition into a named predicate; do not add parameters.
5. `team_name_for` takes the slug out: `fn slug(component: &str) -> String` (lowercase ASCII letters and digits, each run of anything else as one dash between them), then `name.truncate(MAX_TEAM_NAME)` (`const MAX_TEAM_NAME: usize = 40`) and `trim_end_matches('-')`, then the unchanged `validate_name` call and error texts.
6. Everything else unchanged: the public signatures, every error text and reason string, the order of checks.

## 4. Behaviour preservation (pins, written first and green on the current tree)

New file `tests/team/global_guard.rs` (own file: `parse_and_guards.rs` already carries warns). Named tests, literal expected values, `team::check_global_allowed(Path::new(p), Some(home), root)` with `home = /home/u`, `root = /state` unless noted:

1. `global_guard_refuses_every_system_directory`: each of `/bin /boot /dev /etc /lib /lib32 /lib64 /libx32 /proc /run /sbin /sys /usr /snap /nix /lost+found /System /Library /Applications /private/etc /var/lib /var/log /var/cache /var/spool /var/mail /mnt/wsl /mnt/wslg`, the root `/state`, and a child of each (`<dir>/x`) is refused with `the a2amx directory or a system directory`. Call with `user_home = None` so the home rule cannot answer first. (`/Library` and `/Applications` as system paths: they are absolute directories, not under `/home/u`.)
2. `global_guard_system_prefixes_are_case_sensitive_except_wsl_and_windows`: `/ETC` and `/Usr/x` are allowed; `/MNT/WSLG/x`, `/mnt/Wsl`, `/MNT/C/PROGRAM FILES (X86)/x`, `/mnt/c/programdata` are refused as system directories.
3. `global_guard_refuses_every_windows_system_folder`: `/mnt/c/Windows`, `/mnt/d/Program Files/x`, `/mnt/c/Program Files (x86)`, `/mnt/c/ProgramData` refused as system; `/mnt/cc/Windows`, `/mnt/1/Windows`, `/mnt/c/Winds` allowed (a drive is exactly one ASCII letter byte: `len() == 1` and `is_ascii_alphabetic`; a one-character non-ASCII name is not a drive).
4. `global_guard_refuses_every_top_level_container`: each of `/home /Users /root /tmp /var /opt /srv /mnt /media /Volumes /private /private/tmp /private/var`, with `user_home = None` (with the default home `/home/u`, `/home` answers `your home directory`), is refused with `a top-level container directory`: assert the reason text for each; and `/tmp/p /var/www/p /opt/p /srv/p /media/p /Volumes/p /private/tmp/p /private/var/folders` are allowed.
5. `global_guard_refuses_another_users_home_and_a_windows_home`: `/home/other`, `/Users/x` refused as `another user's home directory`; `/mnt/c/Users`, `/mnt/c/Users/u`, `/MNT/D/USERS/u` refused as `a Windows home directory`; `/mnt/c/Users/u/p` and `/mnt/c/Users2/u` allowed; `/mnt/c` and `/mnt/Z` refused as containers; `/mnt/data`, `/mnt/data/p` and `/mnt/1` allowed.
6. `global_guard_refuses_every_user_data_folder_under_home`: each of the ten names under `/home/u` refused as `a user-data folder`, and `/home/u/<name>/p` allowed. (`Library` and `Applications` are also system paths at the root, but `/home/u/Library` does not start with `/Library`, so only the home rule can answer here.)
7. `global_guard_answers_system_before_container`: `check_global_allowed("/tmp", None, root = "/tmp")` is refused as `the a2amx directory or a system directory`, not as a container. This is the only input where the system and container rules overlap (the `root` parameter), so it is the only pin that kills a swap of `system_reason` and `container_reason`. Home before system and home before container are already pinned (`parse_and_guards.rs:263,274`).
8. `team_name_slug_drops_leading_and_collapses_separators`: `/work/__a` -> `a`, `/work/a__b..c` -> `a-b-c`, `/work/a_` -> `a`, `/work/Caf\u{e9}x` -> `caf-x` (a non-ASCII character is a separator), `/work/A1_b2` -> `a1-b2`.
9. `team_name_is_bounded_at_forty_and_a_cut_dash_is_trimmed`: a 40-letter name is kept as is; 41 letters give 40; 40 letters plus `-x` give the 40 letters; and `/work/` + 19 `a` + `-` + 19 `b` + `-x` (a dash at byte 39, so the cut keeps it) gives `a`x19 `-` `b`x19: the case that kills "trim removed" (corrected in section 9; the first draft used 20 `a`, whose dash falls at byte 40 and is cut away).

## 5. Mutation plan (for the tester)

- Drop each table entry, one mutant per entry (about 60): killed by pins 1, 3, 4, 6.
- Misspell an entry (`/boot` to `/bot`); a prefix changed from `starts_with` to equality; `eq_ignore_ascii_case` replaced by `==` in `is_component` (pin 2, 3, 5); `is_mnt_drive` length check `== 1` replaced by `>= 1` or the alphabetic check dropped (pin 3, 5); `is_windows_home` length `4 | 5` changed to `4 | 5 | 6` or `4` (pin 5; with the slice-pattern shape, `[users, _]` widened to `[users, ..]`); the order of `system_reason` and `container_reason` swapped (pin 7); a root-component check added to `is_component` or `is_mnt_drive` (killed only by the differential over relative paths, section 6.5); the order of the three reasons swapped (existing order tests, pin 7); a reason string changed (pins assert each).
- `trim_end_matches('-')` removed; `truncate` removed or changed to 41; the separator rule changed (leading, repeated, non-ASCII) (pins 8, 9).
- Equivalent in advance: none expected; the two WSL array entries are removed in the target shape, and the tester confirms that no input distinguishes the old and new function by diffing both over a generated list of paths in the scratch copy (a throwaway differential check, not a test).
- What the spec does not say: a relative `cwd` (the callers pass an absolute directory; behaviour stays as today and is not pinned), and a non-UTF-8 component (`to_string_lossy` keeps today's behaviour).

## 6. Order of work, and acceptance

1. Add `tests/team/global_guard.rs`, run `cargo test --test team` green on the current tree (the pins describe today's behaviour; if a pin fails, stop: the spec or the code is wrong, report BLOCKED).
2. Make the change.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
4. `CS_DISABLE_VERSION_CHECK=1 cs check src/team/directory.rs tests/team/global_guard.rs`: no `warn:` line in either.
5. Differential check in a scratch copy under `target/scratch/3j11/` (delete afterwards): the old and the new `check_global_allowed` give the same result and the same message over every path the pins name plus the cross product of a small component vocabulary (`mnt`, `MNT`, `c`, `cc`, `1`, `Users`, `Windows`, `wsl`, `wslg`, `home`, `u`, `tmp`, `etc`, `.ssh`) up to depth 5, built both absolute (`/...`) and relative (no leading `/`), plus the empty path, with `user_home` `None` and `/home/u`.
6. `git status --short` shows only the assigned files.

## 7. Out of scope

Behaviour changes of any kind (a new protected path, a different reason string), `src/team.rs` and `src/commands/team.rs`, the cs findings of `tests/team/parse_and_guards.rs`, a shared "protected path" module for other guards.

## 8. Review record (pre-lock)

Consultant findings, all accepted: (F1) pin 7 did not separate the system and container rules, so the order mutant survived: the only overlap is the `root` parameter, pin 7 now asserts `/tmp` with root `/tmp`; (F2) pin 4 contradicted itself for `/home` under the default home; now `user_home = None`; (F3) the claims row listed too few existing pins, corrected to the exact assertions; (F4) the WSL and drive predicates have no root check, so a relative path is refused today; stated in the target, and the differential covers relative and empty paths; (F5) pin 9's name leaned on an existing case, renamed and a dash-at-the-cut case added; (F6) wording (four checks, byte rule for a drive); (F7) a slice-pattern shape that removes the length arithmetic is offered as an accepted alternative, with the `SYSTEM_DIRECTORIES` comment naming `is_wsl_system`; (F8) mutation plan extended. Claims 2 and 3 and the old/new walk of the reasons were confirmed by hand, with no differing input found.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (pre-lock review only); developer (senior, agy) Gemini 4 Hydrogen (Medium); tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft | architect | Pin 7 did not separate the system and container rules (order mutant would survive); pin 4 contradicted itself for `/home`; the claims row listed too few existing pins; pin 9's name leaned on an existing case; the WSL and drive predicates' lack of a root check was unstated (`#review-miss`: an order pin needs an input both rules answer) | consultant F1-F8, all absorbed before the lock (section 8) | engineering |
| Tester pass | tester | The spec's pin 9 case (`20a-19b-x`) did not kill "trim removed": `truncate(40)` drops the dash at byte 40, so the claim "keeps a second one here" was false (architect miss: the byte arithmetic was not worked) | fix request 1: case `19a-19b-x` (39 bytes, dash at byte 39); the senior developer showed the mutant now fails it | engineering |
| Tester pass | tester | Gap: a root-component check added to `is_component` or `is_mnt_drive` survived (relative and empty paths unpinned); the spec had declared them unpinned | fix request 1: pin `global_guard_judges_a_relative_path_by_its_components` (a safety path takes the pin, not a debt row); both mutants now fail it | engineering |
| Tester pass | tester | Swapping the container-table and other-users-home checks survives | equivalent: the two sets are disjoint; no debt row | engineering |
| Architect review | architect | `is_system_prefix` is a one-caller helper that exists to keep `system_reason` short | kept: it names a concept (the prefix tables plus the a2amx root) and the two parts of the old function read separately; no other change | engineering |

Result: 97 mutants (every table entry dropped, entry misspelled, the predicates, reason strings, the check order, the slug rules), 94 killed, 1 equivalent, 2 gaps closed by the relative-path pin. The tester's independent differential (2,317,092 old-vs-new comparisons over absolute and relative paths, both home settings) found no difference; the developer's own run agreed. `cargo test --test team` 154 passed; whole `cargo test` recorded in the commit message; `src/team/directory.rs` and `tests/team/global_guard.rs` cs 10.00, no warn. No verification-debt row is added.
