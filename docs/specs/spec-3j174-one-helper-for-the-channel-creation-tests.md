# Spec 3j174: one helper for the two channel-creation tests

## 0. Status

LOCKED.

Scope: `tests/discord/rest.rs` only. No production code, no other test file, no docs.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `f0a8618`. Public seam unchanged
(`ensure_text_channel` against the HTTP fake). Context `a2amx-discord-tests-3j174-2026-12-23`.

## 1. Why

`rest_creates_a_channel_whose_name_exists_only_under_another_category` and
`rest_creates_a_text_channel_when_only_a_voice_channel_has_the_name` differ only in the channel listing the fake
serves. The other fifteen lines are the same, so a reader has to compare them line by line to see that. Rejected: a
table-driven single test (it loses the two names that say what each case pins).

## 2. `tests/discord/rest.rs`

Add, below `agent_listing`:

`async fn assert_creates_agent_text_channel_under_category_6(listing: Value)`, with a doc comment saying that the listing holds no
text channel `agent` under category `6`, so one is created. Its body is what the two tests share today: a fake that
serves `HttpReply::json(200, listing)` and then `HttpReply::json(200, json!({"id":"8"}))`; `ensure_text_channel("6",
"agent")` returns `"8"`; two requests were made; the second is a `POST` to `/guilds/123/channels` whose body is
`{"name":"agent","type":0,"parent_id":"6"}`.

Each of the two tests keeps its name and becomes one call of the helper with its own `json!` listing, unchanged.

No other test changes, including `rest_creates_a_missing_category_and_channel`, which has other inputs.

## 3. Out of scope

Production code, other tests, the other CodeScene rows of this file, CodeScene results.

## 4. Acceptance

1. `cargo test --test discord`: 48 passed, 0 failed (as at the base); the list of test names is unchanged.
2. The tester reads old against new: same listings, inputs, expected values and assertions.
3. In a scratch copy under `target/scratch/3j174/`, with a private `CARGO_TARGET_DIR` inside that directory, two production
   mutants in `src/discord.rs`, each isolated and run separately, fail the changed test that names the case on an
   assertion (a compile failure does not count): `ensure_text_channel_blocking` passes no parent to the lookup (near
   line 208), and `find_channel_id` drops the kind comparison (near line 312).
4. `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## 5. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the two tests differ only in the listing | `tests/discord/rest.rs:64-113` | read |
| the lookup asks for kind 0, the name and the parent, and creates on no match | `src/discord.rs:198-217`, `:309-317` | read |
| baseline: 48 tests pass | `cargo test --test discord` at `f0a8618` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant codex (model not stated in its report); developer Gemini Helium
(Medium) for planning and working, no advisor; tester opencode-go/deepseek-v4.1-flash, advisor not exposed.

BLOCKED/amend cycles: 0.

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the helper name read as creating an agent; the mutants were not marked isolated; one line anchor ran into the next function | renamed, marked, anchor fixed before lock |
| Implementation | developer | one mutant run hit its timeout during a cold build beside a full test run | rerun cleanly, caught |

Verification: developer 2 mutants, tester 7, architect 3 (wrong channel type or name in the create body; a second
create request), all caught. Architect run: fmt and clippy clean, 2368 passed, 0 failed, 3 ignored. CodeScene 214 to
211, none added. Change tags: tests only, `engineering`.
