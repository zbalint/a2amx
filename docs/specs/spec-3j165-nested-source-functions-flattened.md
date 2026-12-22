# Spec 3j165: the nested source functions are flattened

## 0. Status

LOCKED after the consultant pre-lock review. Context `a2amx-3j165-2026-12-22`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `8922fe5`. Scan baseline: `target/scratch/cand-3j164b` (255 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `build.rs`, `src/activity.rs`, `src/attach/picker.rs`, `src/client.rs`, `src/codex/rpc.rs`, `src/confine.rs` (its test module only), `src/slack.rs`, `src/table.rs`, `src/viewer.rs`, `docs/codescene-triage.md`. No test file changes.

## 1. Why

Group D of `docs/codescene-triage.md`, its Bumpy Road part: nine functions that hold a second job inside a nested block (10 rows). Behavior-preserving: same bytes written, same errors, same await points. A bug found is reported, not fixed. The other group D rows are a later spec.

## 2. Target shape

Names are binding, bodies are the developer's.

| File | Change |
| --- | --- |
| `build.rs` | `version(manifest_dir) -> String` (git describe, else a non-empty `CARGO_PKG_VERSION`, else `0.0.0`); `watch_git_state(manifest_dir)`: from the `git --version` check to the end of today's `main`. `main` keeps the directory, the `rustc-env` line, the three `rerun-if-changed` paths and the call. |
| `src/activity.rs` | `observe` records a changed state with a plain `if`; `settle(working, threshold_set)` holds the `settled`/`reference` update. |
| `src/attach/picker.rs` | `render` calls `row_text(line, rows) -> &str` (header text or session row, empty when the row is missing) and adds the marker once and `footer_text(height, total) -> String` (the set footer, else the filter/position text). |
| `src/client.rs` | `recv` keeps the `pending` pop and calls `async read_frames(&mut self) -> anyhow::Result<bool>`: one `read`, decode into `pending`; `false` at a clean end, the same error inside a frame, `true` after any non-empty read even with no complete frame. `incomplete += count` stays before the fallible `push`. The read is its only await (cancel safety). |
| `src/codex/rpc.rs` | `receive` calls `async read_frame(&mut self) -> anyhow::Result<(bool, u8, Vec<u8>)>` (fin, opcode, payload), with the length decoding and the size check. The size check stays before the payload `fill`, and `buffer` is drained only once the frame is complete. The message assembly and the ping reply stay in `receive`. |
| `src/confine.rs` | The test splits into three: `grant_sockets_and_environment_names_are_unique_and_allowed` (the grant loop), `credential_environment_names_avoid_the_excluded_prefixes`, `harness_credentials_remain_set`. No assertion changes. |
| `src/slack.rs` | `find_channel_blocking` keeps the page bound, the `channels` check (missing or not an array is `Invalid("response")`) and the entry scan. It calls `channel_page(cursor) -> Result<Value, SlackError>` (the form and the request) and, after the scan, `next_cursor(&Value) -> Option<String>` (`None` when missing, not a string or empty; never trimmed). |
| `src/table.rs` | `format_row` pads with `repeat_n(' ', widths[index].saturating_sub(value.len()))`, still in bytes and still not after the last column. |
| `src/viewer.rs` | `overlay` builds the four box lines first (top, two texts, bottom), then positions each in one loop; the reset `\x1b[0m` stays on the first line only. |

A finding left after this shape is reported, not split further.

## 3. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| Each of the nine functions carries a Bumpy Road row | `cand-3j164b/findings.tsv` | probed |
| `format_row` pads by byte length, and nothing when the value is wider | `src/table.rs` | read |
| `recv` has at most one await (the read) per loop turn and keeps partial data in `self` | `src/client.rs` | read |
| `receive` keeps a partial frame in `self.buffer`; the fragment assembly and a ping reply in progress are local, so it is not cancel safe today and this spec does not change that | `src/codex/rpc.rs` | read |

## 4. Verification (tester)

Branch by branch comparison with the base, then mutants in a scratch snapshot, one or two per new function (a dropped filter-mode arm in `footer_text`, `read_frames` returning true at end of stream, the size check moved after `fill`, an empty cursor kept by `next_cursor`, a swapped box line, `settle` without the `reference` condition). None may touch a path that re-executes the binary. Survivors are classified.

## 5. Acceptance

- `cargo test` passes; clippy `--all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean.
- No test file changes; no new suppression.
- Architect: scan of the staged tree against `cand-3j164b`: no row added. Group D in `docs/codescene-triage.md` is updated in the implementation commit.

## Amendment 1: an oversized frame is refused from its header

The tester's mutant that moves the size check in `read_frame` after the payload `fill` survived: every oversize test sends the whole payload. The bound protects against what the Codex app-server sends, so the gap is closed. Scope now also includes `tests/codex/delivery.rs` and `tests/common/fake_codex.rs`.

One new named test: the fake app-server sends only the header of a frame over the bound, no payload, and keeps the connection open; the test pins that the daemon drops that connection without waiting for a payload. It must pass on the base `read` code, fail with the check moved after the `fill`, and the failing case must be told apart from a call timeout by what is observed, not by a fixed sleep. No production change.
