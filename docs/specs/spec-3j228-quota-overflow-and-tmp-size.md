# Spec 3j228: pin the weekly quota boundary, the overflow count width and the /tmp size

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context:
`a2amx-codescene-triage-2026-12-22`.

**Scope:** `tests/status/bar_details.rs`, `tests/status/team_line.rs`, `tests/gateway_up/argv.rs`.
The architect removes three rows of `docs/verification-debt.md` at acceptance (weekly quota
boundary, `fit_members` suffix length estimate, `/tmp` tmpfs size). Does not touch `src/`, other
tests, helpers, `AGENTS.md`, the changelog or any gate script.

## 1. Why

Three recorded mutation gaps. Each mutant passes the whole suite today (2416 passed, scratch
snapshot, 2026-12-28): the weekly quota threshold moved from 15 to below 15; the `+N` suffix width
computed from one count too many; the gateway's `/tmp` size bound shrunk to 4096 bytes.

## 2. `tests/status/bar_details.rs`

Add `weekly_quota_is_shown_from_fifteen_percent_down`, built like the five-hour assertions in
`low_quota_boundary_resetting_and_held_activity_match_the_bar_contract` (lines 100-115), at
width 40 through `bar_text`, with `info("a")` and only `weekly_left` set. Keep it short: one loop
over the two literal cases.

- 15 renders `" a │ wk 15% "` followed by 27 spaces;
- 16 renders `" a "` followed by 36 spaces.

Take the exact spacing from the current output if it differs, and report the difference.

## 3. `tests/status/team_line.rs`

Add `team_line_keeps_a_member_that_fits_exactly_beside_the_overflow_count`: eleven members with
one-character ids and names, the first one current, team `dev`, `render_team_line` at 27
columns. Ids and names are `a` to `k`; build the members with the `team_member` helper the file
already uses, and check the two regions in one loop. Room is 14: the prefix `" team dev │ "` is 12 of the 26 usable columns. Two members
(5 columns each) and `" +9 "` (4) fill it exactly. Assert that the rendered bytes contain `" +9 "`
and that the regions hold a `TeamTarget::Session` for each of the first two members.

## 4. `tests/gateway_up/argv.rs`

In `sandbox_argv_mounts_tmpfs_over_the_root_then_over_tmp`, also assert that the argument vector
contains the consecutive words `--size`, `1073741824`, `--tmpfs`, `/tmp`, and rename the test to
`sandbox_argv_mounts_tmpfs_over_the_root_then_over_a_bounded_tmp`.

## 5. Acceptance

1. `cargo test --test status --test gateway_up`, `cargo clippy --all-targets -- -D warnings` and
   `cargo fmt --check` pass. All three tests pass on current code (contract tests; no red phase).
2. In a scratch copy, bounded as `AGENTS.md` says, one at a time, each mutant fails its new or
   changed test: M1 `src/status/bar.rs:254` `percent <= 15` to `percent < 15`; M2
   in `fit_members` only, the suffix estimate formatted with `dropped + 1` (the suffix that
   `lay_out_team` renders stays unchanged); M3 `src/gateway_launch.rs:54`
   `"1073741824"` to `"4096"`.
3. CodeScene compare against `origin/develop` adds no finding (the architect runs it).

## 6. Out of scope

Production code; the other ledger rows; `run_daemon_background` (a re-exec path).

## Claims

| claim | file:line or test | verified how |
| --- | --- | --- |
| M1, M2, M3 survive the whole suite | scratch run, 75 suites, 2416 passed each | probed |
| the low-quota test is `percent <= 15` for both windows | `src/status/bar.rs:250-255` | read |
| the five-hour boundary is pinned at 15 and 16, the weekly one is not | `tests/status/bar_details.rs:100-115` | read |
| the prefix is the team label plus `│` and a space | `src/status/team_line.rs`, `src/status/spans.rs:59-64` | read |
| a member cell is dot, space, name, two spaces | `src/status/team_line.rs` `member_cell` | read |
| members are dropped from the end, never the current one | `src/status/team_line.rs` `fit_members` | read |
| the mutant changes the width only at a dropped count of 9, 99, 999 and so on, so eleven members with two kept | `fit_members` | read |
| `/tmp` is mounted as `--size 1073741824 --tmpfs /tmp` | `src/gateway_launch.rs:45-57` | read |
