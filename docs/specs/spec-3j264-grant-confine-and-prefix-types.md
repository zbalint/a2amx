# Spec 3j264: grant modules and confine list fields

## 0. Status

LOCKED.

**Scope:** `src/grant.rs` and new files under `src/grant/`; `src/team.rs`, `src/team/tests.rs`,
`src/team/confine_table.rs`, `src/commands/grants.rs`, `tests/grant/escapes.rs`,
`tests/team/confine_config.rs`. Does not touch `AGENTS.md`, `CHANGELOG.md`, the grant table's
rows, any wire type, or `src/prefix.rs`. Main checkout, branch `develop`, context
`a2amx-3j264-types`. Public test seams: `a2amx::grant`, `a2amx::team::parse`,
`a2amx::team::new_auto_grants`.

## 1. Why

`docs/cs-closeout-review.md` F06 and F16. `src/grant.rs` is one 932-line module holding the grant
table, help text, the accepted-grants file, consent text and name lookup, and it passes
(grant, reason) as a pair of strings although `wire::GrantReason` already names that pair.
`confine_table.rs` pairs each list's label and accessor twice.

F08 (`src/prefix.rs`, Primitive Obsession) was considered and stays as a trade-off: a
`Prefix(pub u8)` type must keep every byte representable, so it guarantees nothing, the status
hint and the viewer need their own notations anyway, and no two byte parameters are confused
today.

Behavior is unchanged: every message, every output byte, every check order.

| Claim | File:line or test | Verified |
| --- | --- | --- |
| Lists are merged and limited in the order write, hide, unhide, grants, keep_env, all merges first and pure | `src/team/confine_table.rs` `merge_confine` | read |
| A nonempty team `keep_env` is rejected before any merge | `validate_confine_tables`; `tests/team/confine_config.rs` `confine_table_keeps_credentials_per_session_only` | read |
| `wire::GrantReason` is the pair `new_auto_grants` takes apart | `src/team.rs:113` | read |
| Splitting `grant.rs` this way and this `ListField` shape clear both findings | `cs check` on scratch copies | probed |

## 2. `src/grant.rs` (F06)

`src/grant.rs` keeps the module doc, the `mod` declarations and re-exports, so every path a
caller uses today (`grant::Grant`, `grant::all`, `grant::lookup`, ...) still resolves. Items
move unchanged to:

| File | Items |
| --- | --- |
| `src/grant/table.rs` | `Grant`, the path and environment constants, `GRANTS`, `all` |
| `src/grant/help.rs` | `denial_help` and its private helpers, `render_list` |
| `src/grant/accepted.rs` | `Accepted`, `parse_accepted`, `known_grant_names`, `render_accepted` |
| `src/grant/consent.rs` | `consent_question`, `consent_refusal`, `consent_lines`, `escape_notice`, the unit test |
| `src/grant/lookup.rs` | `lookup`, `validate`, the two edit-distance functions |

`consent_refusal` and `consent_lines` take `&[crate::wire::GrantReason]` in place of
`&[(String, String)]`. `team::new_auto_grants` returns `Vec<GrantReason>`, and
`commands/grants.rs` `confirm_new_grants` takes `&[GrantReason]`. Expected names and reasons in
existing tests do not change.

## 3. `src/team/confine_table.rs` (F16)

A private `enum ListField { Write, Hide, Unhide, Grants, KeepEnv }` with
`label(self) -> &'static str`, `values(self, &ConfineTable) -> &[String]` and

```rust
fn merged(
    self,
    session_name: &str,
    team: Option<&ConfineTable>,
    own: Option<&ConfineTable>,
) -> anyhow::Result<Vec<String>>
```

which concatenates the team and session entries with the existing `deduplicated_values` and
applies the entry-count and entry-length limits to its own result (the body of
`validate_confine_list`). `merge_confine` calls it once per field, in the order write, hide,
unhide, grants, keep_env, then calls `grant::validate`. `validate_confine_syntax` iterates
`[Write, Hide, Unhide]`. `merge_confine_list` and `validate_confine_list` go away. A nonempty
team `keep_env` is rejected before any merge, so merging it like the other fields changes
nothing.

## 4. Tests

Written first and passing on the unchanged code, as named tests in
`tests/team/confine_config.rs`:

1. Team and session tables where `write`, `hide`, `unhide` and `grants` each have distinct,
   unsorted entries, one entry shared by both and one nonconsecutive repeat (grants: team
   `cargo`, `go`; session `go`, `ssh`), plus a session `keep_env` with a repeat: the five merged
   lists are exact, team first, no repeats.
2. For each of `write`, `hide`, `unhide`, `grants`, `keep_env`: 65 distinct session-only entries
   (unknown names are fine for `grants`) give
   `session worker: <label> has at most 64 entries`. For each adjacent pair (write/hide,
   hide/unhide, unhide/grants, grants/keep_env), both over the limit report the earlier label.
3. The last validator runs and loses to nothing earlier: `keep_env` over the limit together
   with an unknown session grant reports `keep_env`.
4. Byte limit: an entry of 4096 bytes is accepted and 4097 bytes is rejected, counted in bytes
   (use a two-byte character); the first oversized entry is the one named; a list that is over
   both limits reports the count; an oversized entry in `write` is reported before a count
   overflow in `hide`; 65 raw entries that deduplicate to 64 are accepted.
5. Syntax checks: an empty `unhide` entry is reported alone, and after a valid first entry; a
   team `unhide = [""]` is reported before a session `write = [""]`; an invalid entry in both
   `write` and `hide`, and in both `hide` and `unhide`, reports `write` and `hide`; of two
   different invalid entries in one list the first is reported; a team syntax error is
   reported before `auto = true` with `enabled = false`.

The existing tests of consent text, accepted grants, help, lookup and `confine list` hold §2.

## 5. Mutation check

Each isolated, in a scratch copy: swap two `label` arms; swap two `values` arms; `merged` puts
session entries first; `merged` skips the count check; skips the length check; checks length
before count; counts characters, not bytes; checks before deduplicating; reorder two `merged`
calls; drop `Unhide` from the syntax loop; reorder the syntax fields; `consent_lines` drops the
reason; `consent_refusal` prints reasons in place of names; `new_auto_grants` keeps the last
reason.

## 6. Out of scope

F08; other findings in the touched files; the grant table's content; `wire::GrantReason`.

## 7. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `cs check` reports no finding for any touched or new file under `src/`, and no new finding in
  a touched test file; every file stays under 1,000 lines.
- Architect: `scripts/codescene-count.sh` compare removes exactly F06 and F16.

## Amendment 1

Adding the §4 tests to `tests/team/confine_config.rs` gives it a `Low Cohesion` finding, which §7
forbids. The §4 tests are one subject, the confine lists: they move to a new module
`tests/team/confine_lists.rs`, declared in `tests/team/main.rs`. Both files join the scope.
`tests/team/confine_config.rs` returns to its previous content. The moved tests do not change.

## Amendment 2

The mutation pass found two §3 rules that no test holds. Add named tests to
`tests/team/confine_lists.rs`; no production change. Both pass on unchanged source.

- The 4096-byte limit applies to `hide`, `unhide`, `grants` and `keep_env` too: one 4097-byte entry
  in each gives `session worker: <label> entry exceeds 4096 bytes: <entry>` (debug-quoted).
- The path-syntax check covers `write`, `hide` and `unhide` only: `keep_env = ['']` parses and is
  kept as given, and `grants = ['']` fails with the unknown-grant message of `grant::validate`,
  pinned as the full literal unchanged source gives, not with `grants entry is empty`.

Mutants that must be killed: the length check applied to `write` only; the syntax loop also taking
`Grants`; the syntax loop also taking `KeepEnv`.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6, as it reported); developer Gemini
Helium (Medium), one model for planning, working and advisor; tester `deepseek-v4.1-flash` (high)
on OMP, advisor model not exposed. BLOCKED cycles: 0. Amendments: 2.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Codex) | No test would fail if `unhide` were dropped from the syntax check | Syntax order cases in §4 |
| Draft review | consultant (Codex) | Limit and order rules were only partly pinned | §4 and §5 extended before lock |
| Draft review | consultant (Codex) | Separate merge and check steps per list field left the shape half done | One `ListField::merged` call |
| Draft review | consultant (Codex) | The `--prefix` key type (F08) would guarantee nothing | F08 reclassified as a trade-off |
| Implementation | developer (Gemini) | The new tests gave `confine_config.rs` a `Low Cohesion` finding; the architect had not checked the test file before lock | Amendment 1 |
| Tester pass | tester (DeepSeek) | A byte limit applied to `write` only passed every test | Amendment 2 |
| Tester pass | tester (DeepSeek) | A syntax check that also covered `grants` or `keep_env` passed every test | Amendment 2 |

Design read (consultant, before lock): the split of `grant.rs` and `ListField` are
`engineering`.

Result: `codescene-count.sh` compare of the staged tree against `7f0458f` goes from 76 to 74
findings, F06 and F16, none added. Architect's run: 77 suites, 2472 passed, 0 failed, 3 ignored;
clippy and fmt clean. Five mutants of the architect's own were all killed.
