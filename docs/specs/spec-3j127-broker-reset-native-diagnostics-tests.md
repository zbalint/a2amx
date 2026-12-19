# Spec 3j127: the broker native-reset pins share one type and three helpers and the long timing test is split

## 0. Status

LOCKED. Context `a2amx-broker-reset-native-3j127-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `d3d748a` (spec 3j126).

Scope (may edit): `tests/broker/main.rs` (add one type and three helpers, change `omp_reset_target` to use one of them, one new import), `tests/broker/reset_in_flight.rs`, `tests/broker/reset_diagnostics.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/common/`, `tests/broker/reset_stale_draft.rs` and `agy.rs` (they hold the same attach and `BridgeUp::State` shapes; adopting the helpers there is a later spec), the argument-count rows of `main.rs` (`session` at 57, `reset_rejection` at 305: a later spec), every other file.

Public test seams, unchanged: the real daemon, its bridge link (`BridgeUp`, `BridgeDown`), attach and `Request::Reset`. Behavior-preserving test refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j126/findings.tsv` (362 findings), eight rows in the two files:

- `reset_in_flight.rs`: Large Method at 4 (72 lines, `reset_real_omp_draft_hold_survives_margin_then_clears`) and at 78 (107 lines, `reset_rejects_an_in_flight_native_delivery_as_busy`).
- `reset_diagnostics.rs`: Large Method at 155 (142 lines, `reset_diagnostic_native_timing_survives_reconnect`), Code Duplication at 330, 382, 447, 477 and Low Cohesion at the file (not promised, see section 5).

Shared causes, all in the test code and not in the behavior:

1. The second `reset_in_flight` test hand-rolls what `omp_reset_target` in `main.rs` already does (a controller agent, an OMP session that writes its token and address to a file, a bridge, Hello and Ready). The probe in the claims table shows the test passes on `omp_reset_target`.
2. A six-field `BridgeUp::State { .. }` literal followed by `.send(..).await.unwrap()` is written 16 times in `tests/broker` (11 in `reset_diagnostics.rs`, 3 in `reset_in_flight.rs`, 2 in `reset_stale_draft.rs`), each 10 lines for what is three flags.
3. The attach-and-type block (connect, `attach(.., Size { cols: 40, rows: 10 }, AttachMode::Plain)`, send one `ClientFrame::Input`) is written 4 times in `reset_diagnostics.rs` and once in `reset_in_flight.rs` with 5 different byte strings; these are the four duplication rows.
4. The 142-line test pins two things with one setup: how `idle_for` follows the idle flag, and that the timing survives a bridge reconnect.

Target: the shared helpers below, the two `reset_in_flight` tests rewritten over them, the timing test split: its idle-flag half joins the existing busy-flags test over the same state sequence, its reconnect half keeps its name.

Alternatives rejected: a separate new test for the idle-flag half (it repeats the state sequence of `reset_diagnostic_busy_names_native_flags` at `reset_diagnostics.rs:42-87`, two near-identical 30-line functions that CodeScene would pair; the consultant's finding); a fixture struct replacing the five-tuple of `omp_reset_target` and the five-argument `reset_rejection` (clears the two argument rows of `main.rs` too, but touches 25 call sites in four files, including `reset_stale_draft.rs`; it is the next spec, once these helpers exist); a table-driven `send_native_state` over a slice of states (the order of states and the rejections between them is the behavior).

## 2. Target shape

### 2.1 `tests/broker/main.rs`: one type, three helpers

```rust
/// The three flags of a native `State` report that the reset gate reads.
#[derive(Clone, Copy, Default)]
struct NativeFlags { idle: bool, pending: bool, draft: bool }

/// Sends one native `State` report with `flags`: no extension queue, no host pending, no provider.
async fn send_native_state(bridge: &mut BridgeLink, flags: NativeFlags)

/// Sends the protocol-1 `Hello` of OMP 18.4.5 and asserts the daemon answers `Ready`.
async fn bridge_hello(bridge: &mut BridgeLink)

/// Attaches to `target` (not forced, 40x10, plain) and types `input`; keep the
/// returned attachment alive for as long as the typed state must hold.
async fn attach_and_type(dir: &Path, target: &str, input: &[u8]) -> Attachment
```

- Calls read `send_native_state(&mut bridge, NativeFlags { idle: true, draft: true, ..NativeFlags::default() })`: the flags are named at every call (the `pending` flag is rendered as `in_flight` in the rejection text, so a positional bool trio could not be checked against it). `Default` is all false.
- `send_native_state` builds `BridgeUp::State { idle, pending, draft, queue: None, host_pending: None, provider: None }` and unwraps the send; the one state that carries `queue` or `host_pending` (the JSON table in `reset_diagnostic_extension_queue_tracks_state_and_reconnect`) stays as it is.
- `bridge_hello` is the existing `Hello { protocol: 1, omp_version: "18.4.5", missing: [] }` send and the Ready assertion that `omp_reset_target` (`main.rs:285`) writes inline, keeping the failure text `assert!(matches!(..), "{ready:?}")` of the old `reset_in_flight.rs:141` assert; `omp_reset_target` calls it. `unwrap` is used as the neighbouring helpers do (test crate).
- `attach_and_type` is `Client::connect(dir).await.unwrap().attach(target, false, Size { cols: 40, rows: 10 }, AttachMode::Plain).await.unwrap()` then `let mut attachment`, `attachment.send(ClientFrame::Input(input.to_vec())).await.unwrap()`, returning the attachment (`Attachment::send` takes `&mut self`). `main.rs` imports `Attachment` (`use a2amx::client::{AttachMode, Attachment, BridgeLink, Client};`). Every caller binds it `let _attachment = ..`, never `let _ = ..` (that drops it at once, the human-draft hold never forms and the next rejection waits out `eventually` instead of failing cleanly).

### 2.2 `tests/broker/reset_in_flight.rs`

1. `reset_real_omp_draft_hold_survives_margin_then_clears` keeps its name and flow; the two state literals become `send_native_state` with `NativeFlags { idle: true, draft: true, .. }` and `NativeFlags { idle: true, .. }`, the attach block becomes `let _attachment = attach_and_type(dir.path(), &target, b"x").await;`.
2. `reset_rejects_an_in_flight_native_delivery_as_busy` keeps its name and flow; its setup (controller agent, `NewSession` literal, credentials file, bridge connect, Hello, Ready) becomes `omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0])`, whose address and token are the controller's, used for the sender and the resetter as before. The old target script ends in `sleep 30`, `omp_reset_target`'s in `cat`; the probe shows the test passes unchanged in outcome (claim 3). Then `send_native_state(&mut bridge, NativeFlags { idle: true, ..Default::default() })`, the send, the `Deliver` assertion, the reset, the `busy` assertion, the Nack and shutdown as before.

### 2.3 `tests/broker/reset_diagnostics.rs`

1. The four attach-and-type sites (`reset_diagnostic_hold_names_human_draft`, `reset_stale_omp_draft_hold_clears_after_margin`, `reset_stale_claude_draft_hold_clears_after_margin`, `reset_nonempty_claude_composer_stays_held_after_margin`) call `attach_and_type` (bytes `b"x"`, `[0x1b]`, `b"x"`, `b"x"`), each keeping the attachment in a `let _attachment` binding for the rest of the test; every `BridgeUp::State` literal with `queue: None` becomes `send_native_state`.
2. The 142-line timing test is split in two, with no assertion dropped:

| Part | Where it goes | Flow (from the old test) |
| --- | --- | --- |
| first half | merged into the existing `reset_diagnostic_busy_names_native_flags` (`reset_diagnostics.rs:42-87`, renamed `reset_diagnostic_busy_names_native_flags_and_idle_for`), which already sends state (idle false) then state (idle true, pending true) with the same two busy rejections | after the first state add the 2100 ms sleep before its rejection, assert on that rejection's message `idle_for=` and `reported=` present and `timing_seconds(idle_for) >= 1`; after the second rejection assert `timing_seconds(idle_for) <= 1` |
| second half | the old test keeps its name `reset_diagnostic_native_timing_survives_reconnect` | `omp_reset_target`; state (idle false, pending true); busy rejection `idle=false in_flight=true waiting=false` (the sync point); sleep 1100 ms; `drop(bridge)`; `not_ready` rejection `native bridge not connected`; reconnect inline (`common::eventually` over `Client::connect_addr(daemon.addrs()[0], &target_token)...bridge()`, the old loop, then `bridge_hello`); state (idle false, pending true, draft true); `draft_present` rejection `native draft=true`; `timing_seconds(idle_for) >= 1` and `timing_seconds(reported) <= 1`; state (idle true, pending true); busy rejection `idle=true in_flight=true waiting=false` without `ext_` |

   The reconnect is inline in the test: it has one caller, and the reconnect address is `daemon.addrs()[0]`, not the controller's `address` that the same test uses for rejections. The second half's non-idle period (state, sync rejection, 1100 ms) replaces the state the old test carried over from its first half. The mutant "idle_for resets when the idle flag does not change" (`native_state`, `src/session/native.rs:56-62`) is now killed by the merged flags test only; the mutants "Drop clears idle_since" (`NativeGuard::drop`, `native.rs:163-172`) and "native_accept resets idle_since" are killed by the reconnect test.
3. Test count unchanged at 81: one old test merged into another, the other kept.

Imports: nothing new beyond `Attachment` in `main.rs`; the sub-modules reach it through `use super::*`. A helper named in 2.1 and left unused in a module is a warning: check `cargo clippy --all-targets`.

## 3. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the eight findings above exist at those lines | `target/scratch/cand-3j126/findings.tsv` | read |
| 2 | 16 `BridgeUp::State` literals in `tests/broker` (11 diagnostics, 3 in-flight, 2 stale-draft); 8 `.attach(` sites (agy 1, stale-draft 2, diagnostics 4, in-flight 1) | `rg -n "BridgeUp::State" tests/broker`, `rg -n "\.attach\(" tests/broker` | probed |
| 3 | the second `reset_in_flight` test passes with its setup replaced by `omp_reset_target` (`cargo test --test broker reset_rejects_an_in_flight_native_delivery_as_busy`: 1 passed; checkout restored by checksum, tree clean) | `main.rs:277` | probed |
| 4 | `omp_reset_target` returns `(target, bridge, controller_address, controller_token, target_token)`; the controller is named `controller`, Generic, Hold, and the target lists it in `control_from` | `main.rs:215-300` | read |
| 5 | `BridgeUp::Hello` with protocol 1 is written inline in `main.rs:285`, `reset_in_flight.rs:133`, `reset_diagnostics.rs:245` and `514`; the last (`protocol: 2`, refused) is not an instance of `bridge_hello` and stays | `rg -n "BridgeUp::Hello" tests/broker` | probed |
| 6 | `src/session/native.rs:150-158` renders `idle_for` and `reported`; `native_state` (`native.rs:56-62`) resets `idle_since` only when it is unset or the flag changes and `NativeGuard::drop` (`:163-172`) never clears it; `src/session/reset.rs:42-65` renders `native bridge refused`, `native bridge not connected`, `ext_queue`, `ext_pending`, `in_flight` | `src/session/native.rs`, `src/session/reset.rs` | read |
| 7 | the old names `reset_diagnostic_native_timing_survives_reconnect` and the others kept appear in older specs only as history | `rg -n` over `docs` and `tests` | probed |
| 8 | `tests/broker` lists 81 tests (80 `#[tokio::test]` in `tests/broker`, one in `tests/common/fake_discord.rs`); the change keeps 81 | `cargo test --test broker -- --list` | probed (81) |
| 9 | the old timing test passes today alone and in the suite | `cargo test --test broker reset_diagnostic_native_timing` | to be run by the developer before editing |

## 4. Out of scope

`reset_stale_draft.rs`, `agy.rs` and other `tests/broker` files; the argument rows of `main.rs` (57, 305); a fixture struct for `omp_reset_target`; the `Low Cohesion` row of `reset_diagnostics.rs` if it remains (the file mixes OMP bridge pins and Claude composer pins; whether to split the file is a later decision); behavior or timing changes (the 2100 ms and 1100 ms sleeps stay, they pin `idle_for >= 1`).

## 5. Acceptance

- `cargo test --test broker` passes twice (81 tests by `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "BridgeUp::State" tests/broker/reset_diagnostics.rs tests/broker/reset_in_flight.rs` finds nothing (the JSON table uses `serde_json::from_str`); `rg -n "\.attach\(" tests/broker/reset_diagnostics.rs tests/broker/reset_in_flight.rs` finds nothing.
- `rg -n "^async fn (reset_diagnostic_busy_names_native_flags_and_idle_for|reset_diagnostic_native_timing_survives_reconnect)" tests/broker/reset_diagnostics.rs` finds two lines; `rg -n "fn reset_diagnostic_busy_names_native_flags\b" tests` finds nothing.
- `rg -n "#\[allow|NOSONAR|nosemgrep" tests/broker` adds nothing.
- Whole-tree scan against `target/scratch/cand-3j126`: the five promised rows cleared (Large Method twice in `reset_in_flight.rs`, Large Method at 155 and Code Duplication at 447 and 477 in `reset_diagnostics.rs`), nothing added in `main.rs` or elsewhere. Expected to remain unless the scan says otherwise: Code Duplication at 330 and 382 (two tests share about 23 lines: setup, the `native draft=true` rejection, the attach and the `hold human_draft` rejection, differing in the typed bytes and the tail) and `Low Cohesion`; they are read and recorded, and no helper is added only to clear them.
- Tester pass in a scratch snapshot, hand mutants in `src/` only (none touching `foreground`, `--foreground` or `current_exe`), name the test that fails: `src/session/native.rs:150-158` (`idle_for` always 0; `reported` dropped), `native_state` `native.rs:56-62` (`idle_since` reset without a flag change), `NativeGuard::drop` `native.rs:163-172` (clears `idle_since`) and `native_accept` (resets `idle_since`), `src/session/reset.rs:42-47` (the not-connected and refused texts), `reset.rs:59` (`ext_queue`/`ext_pending` suffix dropped or always printed), the draft flag in the gate, the in-flight-delivery `busy` rejection (`reset_gate_decision`), and the human-draft hold. Run the same mutants against the old files.
- Each new or rewritten test passes alone twice; a timing flake is rerun once and recorded.

## Amendment 1 (architect, after the developer's report and my whole-tree scan)

Cause: the scan at the developer's tree cleared 3 of the 5 promised rows (362 to 359: `reset_in_flight.rs` Large Method twice, `Low Cohesion` once). `reset_diagnostic_native_timing_survives_reconnect` is still a Large Method (81 lines) and the four duplication rows moved to 259, 295, 341, 357. My estimate in 2.3 was wrong: rustfmt expands each `NativeFlags { .. }` literal argument to 8 lines (it does not fit one line), so the struct-literal call sites I chose in 2.1 cost about 4 lines each over the one-line positional call, and each five-argument `reset_rejection(..)` stays 7 lines. This is my error, not the developer's; the code matches the spec as written.

A1 (replaces the call-site form in 2.1). `NativeFlags` keeps its three fields and drops `Default`. It gets associated constants named for the state they describe, each used by at least one call; a constant no caller uses is not defined (it would be dead code):

```rust
impl NativeFlags {
    const BUSY: Self = Self { idle: false, pending: false, draft: false };
    const IDLE: Self = Self { idle: true, ..Self::BUSY };
    const IN_FLIGHT: Self = Self { pending: true, ..Self::BUSY };
    const IDLE_IN_FLIGHT: Self = Self { idle: true, pending: true, ..Self::BUSY };
    const IDLE_DRAFT: Self = Self { idle: true, draft: true, ..Self::BUSY };
    const IN_FLIGHT_DRAFT: Self = Self { pending: true, draft: true, ..Self::BUSY };
}
```

Every call is then one line, `send_native_state(&mut bridge, NativeFlags::IDLE_DRAFT).await;`. Mapping from the flags the calls send today: (idle false, pending false, draft false) is `BUSY`; (pending) is `IN_FLIGHT`; (idle, pending) is `IDLE_IN_FLIGHT`; (idle, draft) is `IDLE_DRAFT`; (pending, draft) is `IN_FLIGHT_DRAFT`; (idle) is `IDLE`. The spec text above that names `NativeFlags { .. }` literals is superseded by these constants.

A2 (new, in `reset_diagnostics.rs`). The two Claude tests `reset_stale_claude_draft_hold_clears_after_margin` and `reset_nonempty_claude_composer_stays_held_after_margin` repeat 12 lines (daemon, admin, `claude_reset_target`, `wait_claude_ready`, `attach_and_type(.., b"x")`, `wait_claude_hold`, the `hold human_draft` rejection, the 2200 ms sleep) and differ in the composer text and the last assertion. They share one private fixture:

```rust
/// A Claude session with `composer` in its composer and a human draft typed on top,
/// held and then past the stale-draft margin.
struct HeldClaudeDraft { daemon: Daemon, dir: TempDir, target: String, _attachment: Attachment }
async fn claude_draft_held_past_margin(composer: &str) -> HeldClaudeDraft
```

Field order `daemon` first (the daemon drops before the state directory; the lesson of spec 3j121). The fixture does what the 12 lines do, including the `hold human_draft` rejection before the sleep. Each test then reads: build the fixture, one assertion (`reset_success_admin(..) == 1` for the stale case, `reset_rejection_admin(.., "draft_present", "hold human_draft")` for the non-empty case), `held.daemon.shutdown().await.unwrap()`. Imports for the struct fields come through `use super::*` (`Daemon` is imported in `main.rs`; if not, add `use a2amx::daemon::Daemon;` and `use tempfile::TempDir;` in `reset_diagnostics.rs`, the compiler tells).

A3 (acceptance). The promised rows stay the five of section 5 (Large Method twice in `reset_in_flight.rs` is already met; Large Method at 155 now at 148, and the two duplications of the Claude pair at 341 and 357). Expected to remain, as section 5 says: the OMP pair at 259 and 295 and `Low Cohesion` (already cleared by the scan, a bonus). If the reconnect test is still a Large Method after A1, the developer reports the line count and stops; the architect decides (the next step would be the fixture struct for `omp_reset_target` and `reset_rejection`, a later spec).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0 BLOCKED, 1 amendment (architect-initiated, after the developer's report).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F2: splitting the timing test would add a near-duplicate of `reset_diagnostic_busy_names_native_flags` (same state sequence) | the idle-flag half is merged into that test, renamed `..._and_idle_for`; no new test, count stays 81 |
| draft review | consultant | F4: the spec's claim "a struct is longer than the literal it replaces" was false; a positional bool trio is a boolean trap | a named-field `NativeFlags` (later changed again, see below) |
| draft review | consultant | F5: a single-caller `reconnect_bridge` helper breaks the AGENTS.md rule | inlined in the reconnect test |
| draft review | consultant | F1, F3, F7, F8, F10: mutant anchors on render lines instead of `NativeGuard::drop`/`native_state`; the duplication promise contradicted itself; `let _ =` hazard; contradictory grep wording; the Ready assert lost its message | all fixed before lock |
| architect review | architect (Sonnet 5.5) | my estimate in 2.3 was wrong: rustfmt expands each `NativeFlags { .. }` argument to 8 lines, so the reconnect test stayed a Large Method (81 lines) and the Claude duplication pair stayed; only 3 of 5 promised rows cleared. Found by the whole-tree scan, not by review of the diff, which matched the spec | Amendment 1: associated consts on `NativeFlags` (one-line calls) and a `HeldClaudeDraft` fixture for the two Claude tests; the scan then cleared 6 rows |
| tester pass | tester | a scratch probe changing one `let _attachment =` caller to `let _ =` did not fail `reset_diagnostic_hold_names_human_draft` (the typed draft hold forms with or without the attachment alive) | recorded; the spec's warning about `let _ =` is a defensive rule, not a pinned behavior; no code change |

Times: not measured for this spec.

Mutants: 11 hand mutants in `src/session/native.rs` and `reset.rs` and the gate (13 variants including split ones), all killed by the new tests; the same mutants against the old files also all killed; no survivors. The idle_for carry-over mutants (`NativeGuard::drop`, `native_accept`, `native_state`) are killed by the reconnect and idle_for tests.

CodeScene: 362 to 356 (`reset_in_flight.rs` Large Method x2, `reset_diagnostics.rs` Large Method at 155, Low Cohesion, two of four Code Duplication rows cleared; the OMP pair at 249 and 277 remains, as the spec predicted; the two `main.rs` argument rows only moved lines). Tags: `engineering` (16 hand-written state literals and 5 attach blocks replaced by named helpers; `omp_reset_target` reused where the test hand-rolled it; two Claude tests over a named fixture), the `NativeFlags` constants were `engineering` (readability at the call) and also shortened lines. Follow-ups: adopt the helpers in `reset_stale_draft.rs` and `agy.rs`; the fixture struct for `omp_reset_target` and `reset_rejection` (five arguments, `main.rs:57`/`:383` rows) is the next spec.

## Claims table note

Line numbers in this spec are anchors at `d3d748a`; the consultant checks them.
