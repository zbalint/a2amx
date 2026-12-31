# Spec 3j257: cleanup intent in the root-refusal cases, one table for the two send windows

## 0. Status

LOCKED.

Scope: `tests/privilege.rs` and `tests/human_inbound/bot_reply.rs`. No file under `src/`, no other test.

Location: main checkout, branch `develop`. Test seams: the built binary under `unshare` and the daemon client
fixtures the tests already use. Context: `a2amx-i33-e118`.

## 1. Why

`check_root_refusal` (CodeScene ledger E118) decides whether to stop a leftover daemon by comparing the case's
display name with `"daemon start"`: renaming a case would silently drop the cleanup. Two tests (E167, E168) set up
the same fixture and the same three sends and differ only in which limit is small and which reason comes back.
Four helper shapes tried earlier left the duplication or raised a new finding; one table-driven test does not.
The owner's delegate directed both shapes. E118's "Bumpy Road Ahead" stays reported and is accepted.

## 2. `tests/privilege.rs`

```rust
struct RootRefusal {
    args: &'static [&'static str],
    home_stays_empty: bool,
    /// A daemon that was not refused is left running and has to be stopped.
    starts_daemon: bool,
}

fn check_root_refusal(case: &RootRefusal) -> Vec<String> {
```

`check_root_refusal(case: &RootRefusal) -> Vec<String>` derives `let name = case.args.join(" ");`, which equals
each former display name. It runs `case.args`; stops the daemon when `case.starts_daemon && output.status.success()`,
reporting `"{name} cleanup failed: ..."`; and checks the empty home when `case.home_stays_empty`. The other
checks and their messages stay. `root_commands_are_refused` builds five `RootRefusal` values, in the former
order and with the former flags (only `daemon start` has `starts_daemon: true`; `mcp` and `hook` have
`home_stays_empty: false`), and collects `cases.iter().flat_map(check_root_refusal)`.

## 3. `tests/human_inbound/bot_reply.rs`

Remove `bot_reply_counts_against_the_human_outbound_window` and
`bot_reply_shares_sender_rate_window_with_human_outbound`. Add at the end of the file:

```rust
struct SendWindow {
    team: &'static str,
    rate_per_minute: u32,
    human_outbound_per_minute: u32,
    reason: &'static str,
}

#[tokio::test]
async fn a_bot_reply_fills_the_same_send_windows_as_an_owner_message() {
    let cases = [
        SendWindow {
            team: "rate-bot-team",
            rate_per_minute: 5,
            human_outbound_per_minute: 2,
            reason: "human outbound rate limit reached",
        },
        SendWindow {
            team: "shared-rate-team",
            rate_per_minute: 2,
            human_outbound_per_minute: 10,
            reason: "sender rate limit reached",
        },
    ];
    for case in cases {
        let limits = Limits {
            rate_per_minute: case.rate_per_minute,
            human_outbound_per_minute: case.human_outbound_per_minute,
            ..Limits::default()
        };
        let Some(mut fx) = RemoteFixture::start(limits, case.team).await else {
            continue;
        };
        let (_sender_id, mut sender) = fx.sender("rate-sender", RemoteMode::Both).await;
        let _gateway = fx.pair().await;

        accepted_id(send_to_owner(&mut sender, "ok", "within limit").await);
        accepted_id(send_to(&mut sender, "bot:majel", "ok", "within limit").await);
        assert_refused(
            send_to(&mut sender, "bot:majel", "over", "over limit").await,
            code::RATE_LIMITED,
            case.reason,
        );
        fx.shutdown().await;
    }
}
```

The session name and message texts become the same for both cases; no assertion reads them.

## 4. Out of scope

`src/`, every other test, the other findings.

## 5. Acceptance

These are contract tests: they pass on the current code.

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass. The privilege cases run
   (`A2AMX_REQUIRE_USERNS=1 cargo test --test privilege`); where `unshare -Ur` is not available, say so.
2. `scripts/codescene-count.sh` compare of `origin/develop` against the index: nothing under `added`; both
   duplication rows for `bot_reply.rs` are gone.
3. Mutation check by the tester in a scratch copy, test binaries `privilege` and `human_inbound`. No mutant may
   let `daemon start` run as root or otherwise reach a path that re-executes the binary, so the cleanup branch
   is checked by reading only. All four mutants are isolated, run one at a time, and count only as a failure of the named test with user namespaces and confinement available (a skip is not a kill). Mutants: the root refusal skipped for `mcp` only, and a file written in the
   `--home` directory before the `list` refusal (both kill `root_commands_are_refused`); a bot reply not counted
   against the human outbound window (first case fails); a bot reply not counted against the sender window
   (second case fails).

## Claims about existing code

| claim | where | verified how |
| --- | --- | --- |
| The refusal is one call before `commands::run`, for every command | `src/main.rs:38-41` | read |
| A bot reply is admitted against the sender window and the human outbound window | `src/daemon/admission.rs:100-108` | read |
| `Limits::rate_per_minute` and `human_outbound_per_minute` are `u32` | `src/messaging.rs:157-159` | read |
| The §2 shape keeps one Bumpy Road and adds nothing; the §3 shape leaves the file at 10.00 | `cs check` on copies under a `tests/` path | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the draft declared the two limits as `usize`; `Limits` holds `u32`, so the code would not compile | fixed before lock |
| Draft review | consultant | a skipped fixture would have ended the whole table with `return` | `continue` |

Developer, tester and architect review: no problem found. Tester: four mutants killed. Architect: three more
killed (refusal skipped for `hook`, sender window one higher, outbound window one higher). Both changes are
engineering. CodeScene: two findings cleared, none added (88 to 86).
