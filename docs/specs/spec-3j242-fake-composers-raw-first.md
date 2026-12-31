# Spec 3j242: fake composers enter raw mode before they show they are ready

## 0. Status

LOCKED. Scope: `tests/fixtures/fake_claude.sh`, `tests/attach_cli/chunked_input.rs`,
`tests/attach_cli/scroll_and_mouse.rs`, `tests/attach_cli/status_and_team_line.rs`,
`tests/attach_cli/list_and_messages.rs`. Does not touch: `src/`, any other test or fixture,
`docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout, branch `develop`. Context
`a2amx-flaky-raw-mode-3j242`.

## 1. Why

Several test scripts print the text the test waits for and only afterwards run `stty raw -echo`.
On a loaded machine the test, or the daemon, can type into the terminal while echo and line
editing are still on. For `fake_claude.sh` the echoed paste spoils the composer screen, the
daemon finds the screen not ready, and the message ends `unsubmitted` / `screen_not_ready`
instead of `submitted`. With a one second delay added before `stty raw -echo`, a run of three
tests in `tests/delivery.rs` failed this way, all three. Two of them,
`a_tab_in_the_body_matches_after_claude_expands_it` and
`corruption_restores_draft_without_cr_and_release_redelivers`, had also failed in a loaded run.

## 2. Changes

In every script below, `stty raw -echo` moves to run before the script's first output to the
terminal (writes to files may stay where they are; `size=$(stty size)` stays). Nothing else in the script changes: same commands, same order otherwise.

| File | Script |
| --- | --- |
| `tests/fixtures/fake_claude.sh` | the line `stty raw -echo` moves above the `printf` that draws the composer |
| `tests/attach_cli/chunked_input.rs` | the four `printf READY; stty raw -echo; exec cat > {}` scripts |
| `tests/attach_cli/scroll_and_mouse.rs` | the two scripts that start `printf '\\033[?1000h\\033[?1006h'; printf ...; stty raw -echo` |
| `tests/attach_cli/status_and_team_line.rs` | the `alpha` command in `DEMO_TEAM` |
| `tests/attach_cli/list_and_messages.rs` | `printf '\\033[?2004h'; stty raw -echo; cat >/dev/null` |

`stty raw` also turns output processing off. None of the terminal output that follows the switch relies on a newline.

## 3. Out of scope

Scripts that already set the terminal before printing; scripts using `stty -echo` before their
output; any timeout or wait value; the product code; other flaky tests (backlog I35, I37).

## 4. Acceptance

1. `cargo test --test delivery --test attach_cli`, `cargo clippy --all-targets -- -D warnings`,
   `cargo fmt --check` pass.
2. No script in the five files prints before `stty raw -echo`:
   `rg -n 'printf[^"]*; stty raw' tests/attach_cli` matches nothing, and in `fake_claude.sh`
   the `stty raw -echo` line is above the first `printf`.
3. Forced delay, on a temporary edit that is reverted afterwards (restore by checksum): write
   `sleep 1; stty raw -echo` in place of `stty raw -echo` in `fake_claude.sh`, then
   `cargo test --test delivery` passes. The same edit on the old script fails
   `a_tab_in_the_body_matches_after_claude_expands_it`,
   `corruption_restores_draft_without_cr_and_release_redelivers` and
   `ready_delivery_pastes_exact_bytes_then_separate_cr_after_gap` (contract: probed before this
   spec).
4. The same forced delay in the eight changed `attach_cli` scripts, and only there:
   `cargo test --test attach_cli` passes. The tester also reports which tests fail with the delay
   on the old scripts; none is an acceptable answer.
5. Architect, after staging: `scripts/codescene-count.sh scan --out <base> HEAD`,
   `scan --out <cand> --index`, `compare <base> <cand>` lists no added row.
6. The full `cargo test` passes in the pre-push gate.

Temporary edits for items 3 and 4 are reverted and the file checked by checksum, or made in a
scratch copy.

## 5. Claims about current behavior

| Claim | Where | Verified |
| --- | --- | --- |
| `fake_claude.sh` draws the composer and writes its credentials before `stty raw -echo` | the script | read |
| With the mode switch delayed, delivery ends `unsubmitted` / `screen_not_ready` | forced run of the three tests | probed |
| The other scripts print before switching mode | `rg 'printf.*; *stty (raw\|-echo)'` over `tests` | read |
| Timeouts seen in loaded runs of the two delivery tests come from this race | the failure text of those runs was not kept | not verified |

## Amendment 1 (2026-12-31)

In §4 item 4, "none is an acceptable answer" means that the tester may report that no test fails
with the delay on the old `attach_cli` scripts. It does not require a failure. The tester found
none, and that satisfies the item.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (a2amx-consultant, model not stated);
developer Antigravity CLI, Gemini Helium (Medium), one model slot; tester OMP,
`opencode-go/deepseek-v4.1-flash`. BLOCKED/amend cycles: 1 (wording of §4 item 4).

| Found in | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | The draft said "every time" for one forced run, restricted the delay loosely and named no CodeScene commands | amended before lock |
| tester pass | tester | §4 item 4 could be read as requiring a failure | Amendment 1; the architect's wording |
| tester pass | tester | With the delay, the old `attach_cli` scripts fail nothing: their tests read the terminal's echo as well as child output, so those eight moves are hardening with no demonstrated failure | kept; backlog row added |

With the delay, the old fixture fails 20 of 27 delivery tests and the new one passes all 27.
CodeScene stays at 98 with nothing added. The change is `engineering`. Consultant did not review
the built diff.
