# Spec 3j107: wire visibility tests split by wire shape and name one exact-JSON round trip

## 0. Status

LOCKED. Context `a2amx-wire-visibility-tests-3j107-2026-12-18`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `afc8130` (spec 3j106 pushed).

Scope (may edit): `tests/wire/visibility.rs` only. Does not touch: `tests/wire/main.rs` and the other wire test files, `src/`, `docs/`.

## 1. Why

`tests/wire/visibility.rs` (489 lines, 6 tests of the `a2amx::wire` serde shapes) has four CodeScene Large Methods in `target/scratch/base-3j106/findings.tsv`, no other finding: L4 `additive_visibility_fields_round_trip` (121 lines), L128 `confinement_visibility_fields_are_backward_compatible` (72), L207 `status_frames_and_attach_opt_in_preserve_wire_compatibility` (88) and L416 `confine_request_round_trips_and_defaults_missing_fields` (73). Each packs several independent wire shapes (three responses, old payloads against round trips, a status frame against its malformed inputs and an attach request, a confine request against three legacy payloads); a failure names the whole test, and the names list one or two of the shapes. The first test writes the same pair of assertions four times: serialize the value and compare with the literal JSON, then deserialize the JSON and compare with the value.

Alternatives rejected: a table of `(value, json)` rows (the four values have different types: `Response` for all three of the first test's shapes, but the other tests need `StatusInfo`, `Request` and `ServerFrame`; a generic helper over one type serves exactly the four-times-repeated pair, not the other tests); moving the helper to `tests/wire/main.rs` for the other wire files (`messaging.rs` and `summaries.rs` repeat the pattern; adopting it there is a separate spec).

## 2. Target shape

All in `tests/wire/visibility.rs`:

- `fn assert_exact_json<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, json: serde_json::Value)`: `assert_eq!(serde_json::to_value(value).unwrap(), json)` then `assert_eq!(serde_json::from_value::<T>(json).unwrap(), *value)`. The file-local home of the repeated pair (the first test's four uses). The file adds `use serde::{Serialize, de::DeserializeOwned};` and `use std::fmt::Debug;` (`Debug` is not in `super::*`); `serde` is a `[dependencies]` entry of the package. `value` is passed by reference, `json` by value; the calls change from `&accepted` shapes accordingly. The helper carries `#[allow(clippy::unwrap_used)]` (Amendment 1): `clippy.toml`'s `allow-unwrap-in-tests` covers only `#[test]` functions, `Cargo.toml` denies `unwrap_used`, and the other test targets allow it crate-wide in their `main.rs` (`tests/confine/main.rs:1`, `tests/common/mod.rs:4`); `tests/wire/main.rs` is out of scope, so the allow sits on the one helper.
- `fn confine_request() -> Request`: the `Request::Confine { confine: ConfineRequest { .. }, request: Box::new(Request::NewSession(..)) }` built at L417-L447, returned. Used by three of the four confine tests below (not by the empty-object test).

`additive_visibility_fields_round_trip` (L4-L125) becomes three tests, each with its own values and JSON moved unchanged:
- `accepted_response_has_exact_json_with_and_without_owner_presence` (about L5-L40: `Response::Accepted` with `recipient_hold` and `owner_present`, and `Accepted` with none; two `assert_exact_json` calls),
- `sessions_response_has_exact_json_for_a_held_session` (L41-L87: `Response::Sessions` with one `SessionSummary`),
- `status_response_has_exact_json_for_a_held_message` (L88-L124: `Response::Status` with a `MessageInfo` carrying `hold_reason`, `evidence`, `hold_explanation` and the two `i64` timestamps).

`confinement_visibility_fields_are_backward_compatible` (L128-L204) becomes two tests:
- `old_payloads_default_the_confinement_fields` (L129-L166: the old session, agent, status and `ConfineInfo` payloads decode with `confine`/`confine_auto`/`hide`/`unhide`/`no_default_hides` defaulted),
- `confine_info_round_trips_and_omits_default_fields` (L168-L204: the populated `ConfineInfo` round trip and the default `ConfineInfo` serializing without `hide`, `unhide` and `no_default_hides`).

`status_frames_and_attach_opt_in_preserve_wire_compatibility` (L207-L294) becomes four tests (the function-local `use` lines move into the tests that need them):
- `status_frame_carries_the_remote_status_and_round_trips` (L210-L240: the `StatusInfo` with `remote`, `ServerFrame::Status` encoded with tag `0x04`, the `remote` JSON, the decode round trip),
- `old_status_frame_and_member_payloads_default_the_new_fields` (L241-L258: the old status payload frame and the old `TeamMember` payload),
- `malformed_and_oversized_status_frames_are_rejected` (L259-L265: `[0x04, b'x']` and a body of `MAX_SERVER_DATA_LEN + 1` spaces fail to decode),
- `attach_request_status_flag_is_opt_in` (L266-L294: the `Request::Attach` string form with `status: true` and the shorter payload decoding with `status: false`).

`confine_request_round_trips_and_defaults_missing_fields` (L416-L489) becomes four tests, each calling `confine_request()`:
- `confine_request_round_trips_with_team_file_and_kept_environment` (L448-L459: the round trip and the two JSON members `team_file` and `keep_env`),
- `old_confine_request_without_team_file_or_keep_env_decodes_to_defaults` (L460-L474: the two keys removed, `team_file` `None` and `keep_env` empty),
- `an_empty_confine_object_decodes_to_the_default_request` (L475-L477: `{}` equals `ConfineRequest::default()`; it needs no `confine_request()`),
- `legacy_allow_containers_is_ignored_and_grants_default` (L479-L489: `grants` removed and `allow_containers: true` inserted decodes with empty `grants`).

Line ranges above are for orientation (counted on base `afc8130`); the developer follows the statements named, not the numbers.

The other two tests (L296 `status_members_default_omit_and_round_trip`, L357 `team_fields_round_trip_and_old_new_session_defaults_are_compatible`) are untouched. Test count: 6 - 4 + (3 + 2 + 4 + 4) = 15.

No production code, JSON literal, struct value or `unwrap` message changes, and no byte except the one named below; each moved block keeps its statements and order. A split test that needs a value declared earlier in the old body builds it itself, with exactly these opening lines: the round-trip confine test starts `let request = confine_request(); let encoded = serde_json::to_value(&request).unwrap();` and keeps `encoded.clone()`; the old-payload confine test starts `let mut old = serde_json::to_value(confine_request()).unwrap();`; the legacy test starts `let mut old_allow = serde_json::to_value(confine_request()).unwrap();`. The function-local `use a2amx::harness::Harness; use a2amx::wire::{QuotaInfo, StatusInfo};` lines go to `status_frame_carries_the_remote_status_and_round_trips` only (the other three frame tests need neither; `StatusInfo` is also in `super::*`). The new tests keep the old tests' order at the old positions.

One deliberate byte change, the only one: in `malformed_and_oversized_status_frames_are_rejected` the oversized input becomes a valid status body padded with spaces past the limit, `[vec![0x04], br#"{"address":"a","pending":0}"#.to_vec(), vec![b' '; a2amx::wire::MAX_SERVER_DATA_LEN]].concat()`, because the base input (`MAX_SERVER_DATA_LEN + 1` spaces) is invalid JSON and is rejected without the size check (mutant M4 survives on base). The malformed input `[0x04, b'x']` stays. The two inputs now each fail for exactly one reason, which is what the test name says.

Expected CodeScene effect (a prediction to be measured, not a target): all four Large Methods cleared; no row added; a Code Duplication row on the status-frame or confine tests is possible (shared setup shape, as in spec 3j103) and is judged on merit against the engineering standard: each test shows its own input, a shared builder would hide it.

## 3. Claims about existing code

| Claim | Where | Verified how |
| --- | --- | --- |
| The file has 6 tests; Large Method rows at L4 (121), L128 (72), L207 (88), L416 (73) and no other finding | `rg "wire/visibility" target/scratch/base-3j106/findings.tsv`, `rg -n "^fn " tests/wire/visibility.rs` | probed |
| The pair `to_value == json` then `from_value == value` occurs four times in the first test (accepted, accepted_without_owner, sessions, status) | `tests/wire/visibility.rs` L17-L19 region (accepted), L35-L39, L82-L86, L120-L124 | read |
| `serde` (derive) and `serde_json` are `[dependencies]` of the package, so an integration test may name `serde::Serialize` | `Cargo.toml:17-18` | read |
| `Accepted` fields `recipient_hold`, `recipient_quota`, `owner_present` carry `skip_serializing_if = "Option::is_none"`; `ConfineInfo.hide/unhide/no_default_hides` and `StatusInfo.starting/confined/confine_auto` carry `skip_serializing_if = "is_default"`; `Request::Attach` `status/top_rows/viewer` likewise | `src/wire.rs:357-362, 489-493, 650-656, 200-208` | read |
| `ServerFrame::decode` rejects a status body over `MAX_SERVER_DATA_LEN` and a non-JSON body | `src/wire.rs:722-752` | read |
| `ConfineRequest` fields `keep_env` and `team_file` are `#[serde(default)]` | `src/confine.rs:104-107` | read |
| No code or test outside the file names the four replaced tests; docs only (`docs/backlog.md` F94, three older specs: records, no edit) | `rg -n "additive_visibility_fields_round_trip|confinement_visibility_fields_are_backward_compatible|status_frames_and_attach_opt_in|confine_request_round_trips_and_defaults" --glob '!target' .` (no `-r`) | probed |
| A status body of `MAX_SERVER_DATA_LEN + 1` spaces is invalid JSON, so the base size-check input is rejected without the check; trailing whitespace after a valid JSON body is accepted by `serde_json::from_slice` | `src/wire.rs:746-751`; consultant read | read (consultant); the developer shows the new input failing with the check removed |
| `Option` fields default to `None` without `#[serde(default)]` (M7 equivalent) | serde_derive behaviour, `src/confine.rs:107-108` | recalled; the tester runs M7 and records the outcome |

## 4. Mutation plan (tester)

All isolated: `src/wire.rs`, `src/confine.rs` and `src/messaging.rs` serde attributes and `ServerFrame::decode`, pure; no process, no `current_exe`. Base test file against candidate. M1 drop `skip_serializing_if` of `Accepted.owner_present` (`src/wire.rs:361`): `accepted_response_has_exact_json_with_and_without_owner_presence`. M2 drop `skip_serializing_if` of `ConfineInfo.hide` (`:488-489`): `confine_info_round_trips_and_omits_default_fields`. M3 drop `#[serde(default)]` of `StatusInfo.confine_auto` (`:655`): `old_payloads_default_the_confinement_fields`, `old_status_frame_and_member_payloads_default_the_new_fields` and the untouched `status_members_default_omit_and_round_trip` (three failures expected). M4 `ServerFrame::decode` loses the `MAX_SERVER_DATA_LEN` check for status (`:747-749`): killed on the candidate by `malformed_and_oversized_status_frames_are_rejected`; survives on base (the base input is invalid JSON), which is the reason for the byte change above. M5 `Request::Attach.status` loses `#[serde(default)]` (`:202`): `attach_request_status_flag_is_opt_in` (the shorter payload fails to decode). M5b `Request::Attach.status` loses `skip_serializing_if` (`:202`): the named split test survives (it serializes only `status: true`); `requests.rs` `request_json_uses_exact_tagged_shapes` kills it; expected, not a gap. M6 `ConfineRequest.keep_env` loses `#[serde(default)]` (`src/confine.rs:104`): `old_confine_request_without_team_file_or_keep_env_decodes_to_defaults`. M7 `ConfineRequest.team_file` loses `#[serde(default)]` (`:106`): equivalent (an `Option` field defaults to `None` without the attribute); expected survivor, recorded as equivalent. M6 is also killed by `an_empty_confine_object_decodes_to_the_default_request`. M11 `#[serde(skip_deserializing)]` on `Accepted.owner_present` (`:361`): `accepted_response_has_exact_json_with_and_without_owner_presence`. M8 `Response::Status` `MessageInfo.hold_explanation` dropped from serialization (`:608`): `status_response_has_exact_json_for_a_held_message`. M9 `ServerFrame::Status` encode pushes tag `0x05` instead of `0x04` (`src/wire.rs:710`): `status_frame_carries_the_remote_status_and_round_trips` (other wire tests may also fail; report all). M10 `#[serde(deny_unknown_fields)]` added to `ConfineRequest` (`src/confine.rs`, above the struct at L92 region): `legacy_allow_containers_is_ignored_and_grants_default`. Report the failing tests on candidate and base for each; survivors named equivalent/unobservable/no seam/gap. What the spec does not say: that the helper checks both directions; a mutant that changes only deserialization (for example `#[serde(skip_deserializing)]` on `Accepted.owner_present`, `src/wire.rs:361`) must still fail `accepted_response_has_exact_json_with_and_without_owner_presence`, and one that changes only serialization must fail it too (M1).

## 5. Out of scope

Moving the four `Request`-only tests (the confine tests, the team-fields test) to `requests.rs` (backlog F94 records it; one file per spec). 
`tests/wire/main.rs`, `messaging.rs`, `summaries.rs`, `frames.rs`, `requests.rs` (adopting `assert_exact_json` there), the two untouched tests of this file, a `NewSession` builder (two 16-field literals at L358 and L420), any `src/` change.

## 6. Acceptance

- `git diff --check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (judge: architect, fresh).
- `cargo test --test wire -- --list` lists the base names minus the four replaced ones plus the thirteen new names of section 2 (judge: tester; base names from `git show HEAD:tests/wire/visibility.rs` `fn` lines); `rg -c "#\[test\]" tests/wire/visibility.rs` is 15 (judge: architect).
- `rg -c "fn assert_exact_json<|fn confine_request\(\)" tests/wire/visibility.rs` is 2; `rg -c "assert_exact_json\(" tests/wire/visibility.rs` is 4 (the four calls; the generic definition has `<` after the name).
- `cargo test --test wire` passes twice; a full `cargo test --no-fail-fast` passes except a named known flake rerun alone.
- CodeScene staged compare against `target/scratch/base-3j106`: the four Large Methods of the file cleared, no row added (judge: architect).
- Mutation check by the developer: M1, M4, M6 in a scratch copy, failing test named, restored; the tester runs section 4.

## 7. Order of side effects

Test-only. No filesystem, process or network effect.

## Amendment 1 (developer BLOCKED m_14108, verified)

`cargo clippy --all-targets -- -D warnings` fails on the helper's two `unwrap()` calls (`clippy::unwrap_used`, `Cargo.toml:34` deny; `clippy.toml:1` exempts only test functions); the first draft's claim that the helper's unwraps were allowed was wrong (claims-table row recalled, not probed; the consultant's "tests/common helpers unwrap" read missed the crate-level `#![allow]`). Resolution: `#[allow(clippy::unwrap_used)]` on `assert_exact_json` only, matching the repo's convention in `tests/confine/main.rs` and `tests/common/mod.rs`; no other file and no crate-level allow. No other section changes.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 1 (Amendment 1). Fix requests after the implementation: 0.

Result: `tests/wire/visibility.rs` 489 to 523 lines (helper, fixture and 13 headers cost lines; the four Large Methods are gone), 6 tests became 15, one helper `assert_exact_json<T>` (4 calls) and one fixture `confine_request()` (3 callers). CodeScene 448 to 444: the four Large Methods cleared, nothing added, `cs check` on the file 10.00.

Time: developer about 25 min (about 21 min after the amendment); tester did not capture its round time: the mutation matrix took about 6 min 21 s, plus two discarded setup attempts, a pause for a session-token exposure (the owner called it not a blocker) and a reset and re-assignment.

Mutants: developer M1, M4, M6 killed. Tester M1 to M11, M5b and its own M12c, all isolated, run on the candidate and the base: all killed on the candidate except M5b (killed by `requests::request_json_uses_exact_tagged_shapes`, as the spec predicted) and M7 (equivalent: an `Option` field defaults to `None` without `#[serde(default)]`). M4 survived on the base, killed on the candidate by the deliberate input change. No lost pin. Architect 1: `ConfineInfo.no_default_hides` loses `skip_serializing_if` (`src/wire.rs:492`), killed by `confine_info_round_trips_and_omits_default_fields`; file restored by sha256. Architect full run: rc 0, 75 suites.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: both acceptance `rg -c` patterns wrong (`fn confine_request` also matches the new test's name; `assert_exact_json\(` misses the generic definition) | patterns respelled, counts 2 and 4 |
| Draft review | consultant | HIGH: M4 survives on the base because the oversized input (spaces) is invalid JSON, so the base test never saw the size check | the one deliberate byte change (valid body padded past the limit) |
| Draft review | consultant | MEDIUM: M5 mislabelled (skip mutant is killed by `requests.rs`); M7 equivalent; M3 fails three tests; confine split tests lacked opening lines; use-lines and imports unassigned; line anchors off by one | M5/M5b/M7/M11 restated, openings and imports written out |
| Implementation | developer | BLOCKED: `clippy::unwrap_used` fails in the helper (`clippy.toml` exempts only `#[test]` functions); the spec claim "unwraps allowed in tests" was recalled, not probed, and the consultant's read missed the crate-level `#![allow]` convention | Amendment 1 (`e61e807`): item-level `#[allow(clippy::unwrap_used)]` on the helper |
| Tester pass | tester | printed its own session token during setup | owner dispositioned: not a blocker; tester reset and re-assigned |

Change tags: the split by wire shape, `assert_exact_json` (the same assertion pair four times) and `confine_request()` (three callers) are `engineering`; the byte change is a test fix, not a CodeScene move. The file grew by 34 lines because each test now carries its own header.
