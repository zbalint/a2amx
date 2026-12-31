# Spec 3j256: split three assertion blocks by behavior

## 0. Status

LOCKED.

Scope: `tests/messaging/limits_and_envelopes.rs` and `tests/discord/rest.rs`. No file under `src/`, no other
test, no doc other than this spec (the architect updates the CodeScene ledger at acceptance).

Location: main checkout, branch `develop`. Test seams: the public `a2amx::messaging` and Discord client APIs
the tests already use. Context: `a2amx-i33-e179`.

## 1. Why

Three rows of the CodeScene ledger (E178, E179, E182: "Large Assertion Blocks") cover tests that each pin two
behaviors. The owner's delegate directed the splits even where a block stays reported (E178, E182). An
earlier trial (spec 3j189) did not adopt E179 because both halves stayed reported; a table-driven grammar
test removes both reports, which a `cs check` probe under a `tests/` path showed.

Every value assertion stays. The request count changes form: "two sends on one client make two requests"
becomes "each send makes exactly one request", one assertion in each new Discord test. What is no longer
pinned here is that a second send on the same client carries its own text; accepted, because `send` builds
each body from its argument and keeps no body between calls (`src/discord.rs`).

## 2. `tests/messaging/limits_and_envelopes.rs`

`limits_and_message_states_have_locked_values` becomes, with the statements unchanged and in order:

- `limits_have_locked_values`: the constant and `Limits::default()` assertions.
- `message_states_round_trip_and_report_openness`: the `states` table, its loop and the `"unknown"` assertion.

`names_hosts_and_addresses_follow_reserved_namespace_rules` becomes these four tests, in this order:

```rust
#[test]
fn names_and_hosts_share_one_grammar() {
    let longest = "a".repeat(63);
    for value in ["agent-plan", "a", longest.as_str()] {
        assert!(validate_name(value).is_ok(), "name {value:?}");
        assert!(validate_host(value).is_ok(), "host {value:?}");
    }
    let too_long = "a".repeat(64);
    for value in ["Agent", "-a", too_long.as_str()] {
        assert!(validate_name(value).is_err(), "name {value:?}");
        assert!(validate_host(value).is_err(), "host {value:?}");
    }
    assert!(validate_host(&default_host_name()).is_ok());
}

#[test]
fn the_session_id_form_is_reserved_for_names_only() {
    let reserved = validate_name("s12").expect_err("session id is reserved for names");
    assert!(reserved.to_string().contains("session"));
    assert!(validate_name("s12x").is_ok());
    assert!(validate_host("s12").is_ok());
}

#[test]
fn addresses_join_the_name_or_session_id_to_the_host() {
    assert_eq!(
        address(Some("agent-plan"), "s1", "host-a"),
        "agent-plan@host-a"
    );
    assert_eq!(address(None, "s1", "host-a"), "s1@host-a");
}

#[test]
fn local_part_accepts_only_this_host() {
    let cases = [
        ("agent-plan", Some("agent-plan")),
        ("agent-plan@host-a", Some("agent-plan")),
        ("agent-plan@host-b", None),
        ("a@b@host-a", Some("a@b")),
    ];
    for (value, expected) in cases {
        assert_eq!(local_part(value, "host-a"), expected, "value {value:?}");
    }
}
```

## 3. `tests/discord/rest.rs`

`rest_send_has_headers_mentions_and_fixed_limits` becomes:

- `rest_send_has_headers_and_disabled_mentions`: one scripted reply, the `"hello @everyone"` send and every
  assertion on that first request (path, authorization, user agent, content type, body), unchanged, plus
  `assert_eq!(fake.requests.lock().unwrap().len(), 1);` as the last statement.
- `rest_send_passes_text_of_the_maximum_length_whole`, directly after it:

```rust
#[tokio::test]
async fn rest_send_passes_text_of_the_maximum_length_whole() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"id":"11"}))]);
    let discord = discord_for_http(&fake);
    discord
        .send("10", &"x".repeat(MAX_CHAT_CHARS))
        .await
        .unwrap();
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let exact = serde_json::from_str::<Value>(&requests[0].body).unwrap();
    assert_eq!(
        exact["content"].as_str().unwrap().chars().count(),
        MAX_CHAT_CHARS
    );
}
```

## 4. Out of scope

The other reported tests in both files, `src/`, and the two remaining reports (the limits block and the
header block of one request), which are accepted.

## 5. Acceptance

All new tests are contract tests: they pass on the current code. No red phase.

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. `scripts/codescene-count.sh` compare of `origin/develop` against the index: nothing under `added`; in the
   candidate scan's `findings.tsv`, `tests/messaging/limits_and_envelopes.rs` has no "Large Assertion
   Blocks" row for any of the four tests that replace the names test (the changed counts alone do not show it).
3. Mutation check by the tester in a scratch copy, test binaries `messaging` and `discord` only (isolated: no
   mutant touches a re-exec path). Each mutant is killed by the named new test: `max_pending_per_recipient` changed from
   50 to 51 (`limits_have_locked_values`); a changed `is_open` or state name
   (`message_states_round_trip_and_report_openness`); `validate_host` accepting "Agent" (an upper-case first byte)
   (`names_and_hosts_share_one_grammar`); `validate_name` not reserving `s[0-9]+`
   (`the_session_id_form_is_reserved_for_names_only`); `address` preferring the id over the name
   (`addresses_join_the_name_or_session_id_to_the_host`); `local_part` splitting at the first `@`
   (`local_part_accepts_only_this_host`); the Discord send dropping `allowed_mentions`
   (`rest_send_has_headers_and_disabled_mentions`); the Discord send cutting a maximum-length text short
   (`rest_send_passes_text_of_the_maximum_length_whole`).

## Claims about existing code

| claim | where | verified how |
| --- | --- | --- |
| The two target files hold the three tests named in §2 and §3 | `limits_and_envelopes.rs:10`, `:241`; `rest.rs:143` | read |
| No other file but two older specs names the old tests | `rg` over the tree without `target/` | probed |
| `local_part` returns `Some` for a bare name, splits at the last `@` | `src/messaging.rs:437-442` | read |
| `validate_host` has no session-id reservation | `src/messaging/validation.rs:64-69` | read |
| `cargo test --test messaging limits_and_envelopes` 12 passed; `--test discord rest` 17 passed | run 2026-12-31 | probed |
| The §2 shape removes both E179 reports and adds none; the §3 shape adds none | `cs check` on copies under a `tests/` path (a copy elsewhere scores 10.00 and proves nothing) | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the split dropped the "two requests on one client" count and the draft claimed nothing was weakened | each new test asserts one request; the dropped second-send content pin is stated in §1 |
| Draft review | consultant | two mutants were not precise enough to be killed for certain | §5.3 names the value and the byte |

Developer, tester and architect review: no problem found. Tester: eight mutants killed. Architect: four more
killed (label length 64, unknown state parsing, bare local part, address built without the host). The splits
are engineering. CodeScene from `origin/develop`: no added finding (89 to 88).

## Amendment 1 (2027-01-01): the second send on one client stays pinned

Found after the push by the owner's delegate. §1 accepted losing "a second send on the same client carries its
own text" because `send` keeps no body today. That is no reason to drop a regression pin; it is restored.

Scope: `tests/discord/rest.rs`. In `rest_send_passes_text_of_the_maximum_length_whole`: script a second reply
(`{"id":"12"}`), send `"first"` to channel `"10"` before the maximum-length send, assert two requests, and
take the content length from the second (`requests[1]`), also asserting that content equals
`"x".repeat(MAX_CHAT_CHARS)`. The other Discord test is unchanged.

Acceptance: `cargo test --test discord`, clippy and fmt pass; CodeScene adds nothing. A mutant in a scratch
copy that makes a client send its first body again fails this test.

Review record of this amendment: the owner's delegate found the dropped pin after the push of `ed2f67a`
(architect's miss; the consultant had offered the literal form). Developer and tester: no problem found; the
repeated-first-body mutant and a same-length corruption mutant were killed. CodeScene: unchanged (86).
