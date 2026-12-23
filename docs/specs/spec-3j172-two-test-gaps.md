# Spec 3j172: two tests that close the gaps found in 3j171

## 0. Status

LOCKED.

Scope: add one test to `tests/discord/rest.rs` and one to `tests/quota/daemon_limits.rs`. Nothing else: no production
code, no existing test, fixture or helper, no `tests/common`, no docs (the architect removes the two
`docs/verification-debt.md` rows and writes the review record in the acceptance commit).

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `86a9388`. Public seams: `discord::Discord` against
the HTTP fake; the daemon's `SendMessage` request. Context `a2amx-gaps-3j172-2026-12-23`.

## 1. Why

Both behaviors are on a message path and no test notices when they break (`docs/verification-debt.md`, last two rows):

- `ensure_text_channel` reuses a channel only when its name and its category match. Ignoring the category passes the
  `discord`, `gateway` and `relay` targets; an agent's messages could then go to the same-named channel of another category.
- A send to a quota-exhausted recipient reports the quota and changes nothing about delivery. Both recipients in the
  existing tests are held (`deliver_hold`), so reporting a hold for an exhausted recipient with automatic delivery passes
  the `quota` target.

## 2. `tests/discord/rest.rs`

Add `rest_creates_a_channel_whose_name_exists_only_under_another_category`, after
`rest_creates_a_missing_category_and_channel`.

- Fake replies: one channel listing, then `{"id":"8"}`. The listing is
  `[{"id":"4","type":4,"name":"category","parent_id":null}, {"id":"5","type":0,"name":"agent","parent_id":"4"},
  {"id":"6","type":4,"name":"other","parent_id":null}]` (`type` is a number, ids are strings).
- `ensure_text_channel("6", "agent")` returns `"8"`.
- Exactly two requests; the second is a `POST` to `/guilds/123/channels` with the JSON body
  `{"name":"agent","type":0,"parent_id":"6"}`.

## 3. `tests/quota/daemon_limits.rs`

Add `send_message_reports_an_exhausted_recipient_with_automatic_delivery_without_a_hold`, after
`send_message_reports_omp_limit_without_changing_delivery`.

- One recipient named `agent-auto`, built with a struct update over `common::new_session` with
  `["sh", "-c", EXHAUSTED_SCRIPT]`: `cols: 80`, `rows: 24`, `harness: Harness::Claude`, `deliver: Some(Deliver::Auto)`.
  Do not change `status_line_session_sized`, which fixes `Deliver::Hold`.
- Wait for its quota with `quota_of`, create the sender as the two tests above do, and send with `send_to` to
  `agent-auto@host-a`.
- Assert the returned hold is `None` and the quota notice, through `.as_deref()`, is `Some("5h quota exhausted")`.
- End with `daemon.shutdown()` like the tests above. The test pins the acceptance reply only, not what happens to the
  message afterwards.

## 4. Out of scope

Production code. Renaming, moving or merging existing tests. Removing the repetition between the new test and the
existing setup. CodeScene findings.

## 5. Acceptance

1. Both tests pass on the unchanged production code (they are pins, there is no red phase).
2. `cargo test --test discord --test quota`: discord 47, quota 60, 0 failed (46 and 59 at the base).
3. In a scratch copy only (both mutants are isolated), each new test fails under its mutant and the mutant is restored:
   - `find_channel_id(&value, 0, name, Some(parent_id))` with `None` for the parent (`src/discord.rs`, in
     `ensure_text_channel_blocking`);
   - `recipient_hold` in `src/daemon/admission.rs` also returning `Some("deliver_hold")` when
     `session_quota(recipient, ..)` is exhausted.
4. `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| the text channel lookup passes kind `0`, the name and `Some(parent_id)`; `find_channel_id` compares all three | `src/discord.rs:208`, `:309-318` | read |
| ignoring the parent passes `discord`, `gateway` and `relay` | 3j171 architect mutant | probed |
| `http_fake` serves replies by position and records each request | `tests/common/fake_discord/http.rs:110-135` | read |
| `recipient_hold` is `deliver_hold` for a held recipient, else the channel's `hold_reason` | `src/daemon/admission.rs:150-157` | read |
| a Claude session without a channel uses the PTY channel, whose `hold_reason` is the session's `hold`; it starts `None`; it is set for corrupted submissions, a human draft, and an unsubmitted envelope found at a submit recheck | `src/delivery.rs:99-106,145`, `src/session.rs:113,442-444,641-644` | read |
| in the new quota fixture no hold can appear before the reply is read: admission notifies delivery first, but the script draws no bracketed-paste enable and no Claude prompt, so the session is never ready and no submission starts; there is no human input | `src/daemon/admission.rs:147-159`, `src/harness.rs:375-386`, `src/delivery.rs:135-146`, `src/session.rs:476-521` | read |
| the first quota `quota_of` can see already has the 5h window at 0 | `src/quota.rs:274-346`, `src/wire.rs:555-559` | read |
| an exhausted-hold mutant passes `quota` | 3j171 architect mutant | probed |
| `common::new_session` returns a `NewSession` with `Deliver::Hold`, 40x10, `Harness::Generic` | `tests/common/mod.rs:32-51` | read |
| `quota_of` lives in `tests/quota/main.rs` and `send_to` in `daemon_limits.rs` | `tests/quota/main.rs:27`, `tests/quota/daemon_limits.rs:53` | read |

## Amendment 1

The architect's review mutant found a third, older gap on the same lookup: dropping the kind comparison for a lookup with
a parent passes `discord`, `gateway` and `relay`, so a voice channel named like the agent, in the agent's category, would
be reused as its text channel.

Add to `tests/discord/rest.rs`, after the test of section 2,
`rest_creates_a_text_channel_when_only_a_voice_channel_has_the_name`, with the same scope limits:

- Fake replies: the listing
  `[{"id":"6","type":4,"name":"other","parent_id":null}, {"id":"7","type":2,"name":"agent","parent_id":"6"}]`, then
  `{"id":"8"}`.
- `ensure_text_channel("6", "agent")` returns `"8"`; exactly two requests; the second is a `POST` to
  `/guilds/123/channels` with the JSON body `{"name":"agent","type":0,"parent_id":"6"}`.
- It passes on unchanged production code, and fails in a scratch copy when `find_channel_id` in `src/discord.rs` accepts
  any kind for a lookup with a parent (`(channel.kind == kind || parent_id.is_some())`).

Acceptance changes: discord 48, quota 60; `cargo test` total one higher than without this test.

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (draft review); developer Gemini Helium (Medium), no advisor;
tester openai-codex/gpt-6.1-terra (first pass) and opencode-go/deepseek-v4.1-flash (amendment), advisors not exposed.

BLOCKED/amend cycles: 0. One amendment from review.

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | section 6 claimed a session hold is set only for corrupted submissions or a human draft; a submit recheck also sets one, after admission has already notified delivery | claim replaced by the argument why the fixture never starts a submission |
| Draft review | consultant | the listing's numeric `type` values and the scope of "passes every test" were not stated | stated before lock |
| Architect review | architect (own mutant) | a third gap on the same lookup: dropping the kind comparison survives, so a voice channel would be reused | amendment 1, one more test |
| Amendment | developer report | the developer built its second mutant into the checkout's `target/`, so a mutated binary could be reused | architect ran `cargo clean -p a2amx` before verifying |
| After the push | architect (count taken for 3j173) | the new tests added 4 CodeScene findings in `tests/discord/rest.rs` (220 to 224); the findings were not compared before the push | recorded in the ledger as not reviewed, in the commit accepting 3j173 |

The architect missed the kind gap when drafting: the 3j171 mutant varied the parent only. Change tags: tests only,
`engineering`.
