# Spec 3j226: pin three input validations

## 0. Status

LOCKED. Location: main checkout, branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.
Scope: one new named test in each of `tests/daemon/session_creation/validation.rs`,
`tests/mcp/tools_and_messages.rs` and `tests/messaging/limits_and_envelopes.rs`. Does not touch
`src/`, existing tests, helpers, `AGENTS.md` or `CHANGELOG.md`. The architect removes four rows of
`docs/verification-debt.md` at acceptance: the three these tests close, and the reset
authorization row, which existing tests already close (§3).
Seams: the daemon's `new_session` request, the `a2amx mcp` stdio server, and the public
`a2amx::messaging::valid_bot_name`.

## 1. Why

Three input checks can be weakened without any test failing: the order of the session name check
against later checks, extra arguments on two MCP tools, and uppercase letters after the first
character of a bot name.

## 2. New tests

- `validation.rs`, `new_session_checks_the_name_before_reset_steps_and_control_from`: the
  `assert_edits_refused(&mut client, worker, ..)` shape with two rows, both expecting
  `invalid name "Bad_Name": expected [a-z0-9][a-z0-9-]{0,62}`: name `Bad_Name` plus
  `reset = ["clear"]`, and name `Bad_Name` plus `control_from = ["Bad_Peer"]`.
- `tools_and_messages.rs`, `mcp_rejects_an_extra_argument_on_send_message_and_message_status`:
  through `mcp_scenario(&["agent-plan"], ..)`, `send_message` with `to` `nobody@host-a`, `subject`
  `x`, `message` `y` and `extra` `true`, and `message_status` with `id` `m_1` and `extra` `true`;
  each answers `error.code == -32602`. Every required value is a string: a wrong type is rejected
  with the same code and would make the test vacuous.
- `limits_and_envelopes.rs`, `valid_bot_name_rejects_uppercase_after_the_first_character`:
  `assert!(!valid_bot_name("aB"))`.

## 3. Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| the name is validated before reset steps and watch lists | `src/daemon/session_request.rs:39-55` | read |
| the name error text is `invalid name "..": expected [a-z0-9][a-z0-9-]{0,62}` | `tests/daemon/session_creation/validation.rs`, the `control_from entry` row | read (passing test) |
| both MCP arms require exactly their keys; anything else is `-32602` | `src/mcp.rs:590-625`, `tests/mcp/tools_and_messages.rs` `mcp_tool_calls_validate_their_arguments` | read |
| `valid_bot_name` accepts only lowercase, digits and `-` | `src/messaging.rs:350-367` | read |
| dropping the `control_from` check in `reset_permitted` fails `reset_denies_unlisted_and_unnamed_senders_without_touching_the_screen` and `reset_checks_permission_before_exited_for_unlisted_sender` | `tests/broker/reset_basics.rs` | probed (scratch mutant, 32 passed, 2 failed) |

## 4. Out of scope

Production code; other ledger rows; changing existing tests or helpers.

## 5. Acceptance

1. All three tests pass on the current code (contract tests).
2. `cargo test --test daemon`, `cargo test --test mcp`, `cargo test --test messaging`,
   `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. Scratch snapshot only, bounded as `AGENTS.md` says; no mutant touches a re-exec path. Each
   fails its named test on the asserted value:
   - M1: in `validate_session_inputs`, the name check moved below `validate_reset_steps` and
     above `validate_watch_lists` (the first row fails).
   - M2: the order `validate_watch_lists`, name, `validate_reset_steps` (the first row passes,
     the new test fails on the second row's text; an existing row also fails, which is fine).
   - M3, M4: the `send_message` arm, then the `message_status` arm, only require their keys to be
     present.
   - M5: `is_label_char` also accepts ASCII uppercase (other tests may fail too, since host and
     session names share it; require the new test's failure).
4. `scripts/codescene-count.sh compare` of `origin/develop` against the staged tree shows no added
   finding.

## Amendment 1: pin the bot-name alphabet after the first character

The tester's mutants survive the messaging tests: uppercase accepted only from the third character,
`.` accepted by `is_label_char`, and Unicode lowercase instead of ASCII lowercase. It replaces
the third bullet of §2 and M5 stays.

The diff's own third test (not an existing test in the sense of §0 and §4) is replaced in place:
it is renamed `valid_bot_name_rejects_other_characters_after_the_first` and asserts
`!valid_bot_name(name)` for each of `aB`, `abC`, `a.b` and `aé`, naming the value on failure as
`valid_bot_name_enforces_pattern` does. The current code rejects all four
(`src/messaging.rs:350-367`, read). Scratch mutants, applied one at a time, each fails this
test: in the characters after the first, ASCII uppercase allowed from overall position 3 on
(index 1 or more of the remaining characters); `.` added to `is_label_char`; only
`ch.is_ascii_lowercase()` in `is_label_char` replaced by `ch.is_lowercase()`. `aé` uses the
precomposed U+00E9.
