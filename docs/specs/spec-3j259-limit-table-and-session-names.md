# Spec 3j259: a limits table and one resolver for a session's names

## 0. Status

LOCKED.

**Scope.** Edit `src/config/daemon_file.rs`, `src/team/resolve.rs`, add two tests to
`tests/config/daemon_file.rs` and one to `tests/team/validation_errors.rs`. Does not touch: any other
file, `docs/`, `CHANGELOG.md`, `AGENTS.md`. Main checkout, branch `develop`, context
`a2amx-i33-e56`. Public test seams: `config::load_daemon`, `team::parse`.

## 1. Why

`resolve_limits` states every limit four times: a seven-line helper call with two bindings, a field
in the struct literal, and a position in a `[KeySource; 10]` array that must stay in step with the
keys. One row per limit says it once.

`src/team/resolve.rs` passes `session_name` through five functions, and `ReferenceContext::scope`
is an `Option` that is always `Some` (its only construction follows `session.team = Some(..)`), so
`resolve_reference` has a branch that cannot run. One value that holds what a session may refer to,
with the resolving functions as its methods, removes both.

Behaviour must not change: the same values, sources, error messages and order of errors.

## 2. `src/config/daemon_file.rs`

- `fn resolve_limits(path: &Path, file: FileLimits) -> anyhow::Result<(Limits, Vec<KeySource>)>`.
- It starts from `let mut limits = Limits::default()` and walks two arrays of rows
  `(key, value in the file, &mut limits.<field>)`: the seven counters, then the three durations
  (`retention`, `lease`, `code_ttl`), each in today's order. For each row: parse the file value
  (`parse_counter`, or `parse_limited_duration` with `DurationRule::WholeSeconds` mapped to
  seconds), `resolve(*limit, value, None)`, store the result in `*limit`, push `(key, source)`.
- `resolve_counter` and `resolve_seconds` are removed (their only caller is `resolve_limits`).
- `away_secs` is not a row; keep a comment that `load_daemon` resolves it afterwards.
- `load_daemon` changes only as the return type forces (it should not need any change).

## 3. `src/team/resolve.rs`

`ReferenceContext` becomes:

```rust
/// The names one team session may refer to.
struct SessionNames<'a> {
    base_names: &'a HashSet<String>,
    team: &'a TeamScope,
    session: &'a str,
}
```

with these methods, taking over the free functions of the same work:

- `allow_agents(&self, entries: &[String]) -> anyhow::Result<Vec<String>>` (was
  `resolve_agent_allow`)
- `allow_agent(&self, entry: &str) -> anyhow::Result<String>` (was `resolve_agent_allow_entry`;
  `validate_allow_agent_part` becomes a closure inside it; the two identical "must be TEAM/AGENT"
  bails may become one)
- `resolve_all(&self, kind: ReferenceKind, references: &mut [String]) -> anyhow::Result<()>`
- `resolve(&self, kind: ReferenceKind, reference: &str) -> anyhow::Result<String>`: the `None`
  scope branch is removed
- `resolve_explicit(&self, kind: ReferenceKind, reference: &str) -> Option<anyhow::Result<String>>`

`is_single_segment` and `ReferenceKind` stay free. `resolve_team_sessions` keeps its signature and
its order: allow_agents, then `watch`, then `control_from`.

## 4. Tests (written first)

All three are contract tests: they pass before the change.

In `tests/config/daemon_file.rs`:

```rust
#[test]
fn limit_sources_keep_the_table_order() {
    let (_dir, layout) = layout();
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    let keys: Vec<&str> = loaded.sources.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        keys,
        [
            "listen",
            "host_name",
            "owner_away",
            "limits.max_pending_per_recipient",
            "limits.rate_per_minute",
            "limits.human_inbound_per_minute",
            "limits.human_outbound_per_minute",
            "limits.bot_inbound_per_minute",
            "limits.bot_inbound_per_hour",
            "limits.max_stored_messages",
            "limits.retention",
            "limits.lease",
            "limits.code_ttl",
        ]
    );
}

#[test]
fn the_first_invalid_limit_in_table_order_is_the_one_reported() {
    let invalid = [
        ("max_pending_per_recipient", "0"),
        ("rate_per_minute", "0"),
        ("human_inbound_per_minute", "0"),
        ("human_outbound_per_minute", "0"),
        ("bot_inbound_per_minute", "0"),
        ("bot_inbound_per_hour", "0"),
        ("max_stored_messages", "0"),
        ("retention", "\"0s\""),
        ("lease", "\"0s\""),
        ("code_ttl", "\"0s\""),
    ];
    for pair in invalid.windows(2) {
        let [(first, first_value), (second, second_value)] = [pair[0], pair[1]];
        let body = format!("[limits]\n{second} = {second_value}\n{first} = {first_value}\n");
        let (_dir, layout) = layout();
        fs::write(layout.daemon_config(), &body).unwrap();
        let error = config::load_daemon(&layout, &empty_overrides())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("key limits.{first}:")),
            "{body}: {error}"
        );
    }
}
```

In `tests/team/validation_errors.rs`:

```rust
#[test]
fn a_malformed_explicit_reference_names_its_field_and_session() {
    for (field, reference) in [("watch", "/a/b"), ("control_from", "a/")] {
        let text =
            format!("[[session]]\nname = 'worker'\ncommand = ['cat']\n{field} = ['{reference}']");
        let error = match team::parse(&text, std::path::Path::new("/work/demo"), false) {
            Ok(_) => panic!("{field} {reference:?} was accepted"),
            Err(error) => error.to_string(),
        };
        assert_eq!(
            error,
            format!("invalid {field} reference \"{reference}\" in demo-worker")
        );
    }
}
```

## 5. Out of scope

`load_daemon` beyond the type change, the `Key` table and its display functions, `show_daemon`,
`src/team/file.rs`, every other finding, any message wording.

## 6. Acceptance

1. The three new tests pass on the unchanged code (developer reports the run).
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass; the test
   count is the baseline plus 3, with no existing test changed.
3. `cs check` reports no finding for `src/config/daemon_file.rs`, `src/team/resolve.rs` and the two
   test files.
4. Architect, after staging: `scripts/codescene-count.sh scan --out DIR` once for `HEAD` and once for
   `--index` (distinct directories), then `compare`: the two findings removed, nothing added.
5. Tester: a mutation pass in a scratch snapshot over the row table (key, file value and field of a
   row swapped or mismatched; row order), the allow_agents rules and the reference forms.

## 7. Claims about existing code

| claim | file:line | how |
| --- | --- | --- |
| `resolve_limits` has one caller; its helpers have no other caller | `src/config/daemon_file.rs:292-402` | grep |
| File values of all ten limits are asserted with distinct values | `tests/config/daemon_file.rs:21-60` | read |
| Each key's source is asserted per key | `tests/config/daemon_show.rs:60-110` | grep |
| The new tests pass on the current code | both test files | probed |
| `ReferenceContext::scope` is always `Some` | `src/team/resolve.rs:20-29` | read |
| No test pins the "invalid KIND reference" message | grep of `tests/` | grep |
| Both target shapes clear their findings with no new one | copies checked with `cs check` | probed |

## Amendment 1: pin allow_agents before watch

Section 3 keeps the order allow_agents, `watch`, `control_from`. No test pinned the first step: the
tester's mutant that resolved allow_agents last survived. Added
`an_allow_agents_error_is_reported_before_a_watch_error` to `tests/team/reset_and_validation.rs`
(the architect's edit; the mutant fails it). Scope grows by that file.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex GPT-6; developer Gemini Helium (Medium),
planning and working, no advisor; tester opencode-go/deepseek-v4.1-flash, planning and working
(harness advisor attached, model not queried). BLOCKED/amend cycles: 0. Change tag: engineering
for both shapes.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The order pin covered 3 of 9 adjacent limit pairs and nothing pinned the order of `sources` | All pairs, plus a source-order test |
| Draft review | consultant | The message pin used `contains`; the count comparison step was not spelled out | Exact equality; section 6 item 4 rewritten |
| Architect review | architect | The developer removed the row arrays' names and comment to stay under the CodeScene line limit | Sent back |
| Architect review | architect | The readable form was 71 lines against a limit of 70 | The strings are passed by value and borrowed once in the loop (architect's edit); 10.00 |
| Tester pass | tester | The order of allow_agents before `watch` was unpinned | Amendment 1 |
| Architect review | architect | The architect applied one mutant in the checkout, not a scratch snapshot, to check the new pin | Restored from a copy; the other mutants ran in a snapshot |
| Implementation | developer | `preflight_env_refuses_an_env_without_the_flags` failed once in the baseline run, before any change | Handled separately as a flaky test |

Mutants: 29 by the tester (27 killed, 1 equivalent: `Vec::with_capacity` against `Vec::new`;
1 gap, closed above) and 5 by the architect, all killed.
