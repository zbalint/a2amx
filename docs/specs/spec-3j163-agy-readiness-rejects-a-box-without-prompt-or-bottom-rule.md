# Spec 3j163: Agy readiness rejects a box without the prompt or the bottom rule

## 0. Status

LOCKED. Context `a2amx-3j163-2026-12-21`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `14c2f95`. Scan baseline: `target/scratch/cand-3j162` (270 findings). `AGENTS.md` carries an uncommitted edit of the owner's: do not touch or stage it.

Scope (may edit): `tests/messaging/agy_readiness.rs` only. Tests only; no production change.

## 1. Why

Spec 3j162's review found two product mutants in `agy_composer` (`src/harness.rs`) that no test kills: dropping the `>` prompt check at column 0, and accepting a composer that has no bottom rule. Readiness gates message delivery, so both are pinned now.

## 2. Target shape

One new test, `agy_readiness_rejects_a_box_without_the_prompt_or_the_bottom_rule`, placed after `agy_readiness_rejects_malformed_composers` (which is not grown), using `assert_agy_not_ready(&agy_screen_from(..))` for two screens:

1. `agy_composer_bytes(8, &[""], 2, true)` with the `>` of the `> ` marker replaced by `|` (found the way the `no_space` case finds the marker). Everything else is an accepted composer.
2. A top rule of 120 `─` at escape-sequence (one-based) row 9, `> ` at row 10, the visible cursor at row 10 column 3, bracketed paste on, and no bottom rule.

## 3. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| Both mutants survive `tests/messaging` today | spec 3j162 review record | probed |
| `agy_composer` requires a rule above and below the cursor row and `>` then space at columns 0 and 1 of the row under the top rule | `src/harness.rs` `agy_composer` | read |

## 4. Mutation plan (tester; scratch snapshot)

All in `agy_composer`, none on a path that re-executes the binary: (a) drop the `!= Some('>')` condition; (b) a missing bottom rule falls back to `row + 1`; (c) it falls back to `screen.size.rows`. The new test must fail for each.

## 5. Acceptance

- `cargo test --test messaging` passes with one more test (80); clippy `--all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean.
- Architect: scan of the staged tree against `cand-3j162`: no row added. Delete the matching row from `docs/verification-debt.md` in the implementation commit.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex CLI (model not stated); developer Antigravity CLI, Gemini Helium (Medium); tester OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | owner | A spec for three findings' worth of work is too narrow: findings are to be triaged and grouped by shared cause, several per spec (this spec clears none, it closes a test gap) | Later specs take whole groups |

Mutants (scratch copies): tester killed the three of section 4 and confirmed each screen is accepted once the missing part is restored; architect killed two more (the column-0 check accepting any character; `row_is_rule` accepting any row). No survivors.

CodeScene: 270 to 270, none added. `engineering`: one named test for two unpinned rejections.
