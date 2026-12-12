# Spec 3j60: Slack watch test fixtures, one config, one acking server, one event wait

## 0. Status

LOCKED. Context id `a2amx-slack-watch-3j60-2026-12-12`. Base: `develop` at the commit that holds this spec. Branch: `develop` (no new
branch). Scope (edit): `tests/slack/watch.rs` (the fixtures live here, as `slack_for_watch`, `auth_ok` and `open_ok` do today),
`tests/slack/bots.rs`, `tests/slack/watch_envelopes.rs` (imports only), and a `docs/verification-debt.md` row if the tester classes
a survivor no seam. Does not touch `src/`, `tests/slack/main.rs`, `rest.rs`, `provider.rs`, `tests/common`, `AGENTS.md`, `Cargo.toml`.
Test-only change: no test is added, removed, renamed or loosened and no assertion changes meaning. Not a public-interface change.
Second spec chosen by the owner's rule "group findings by file or type, several per spec" (`watch.rs` 12 findings, `bots.rs` 6, one
design: the watch tests' fixtures).

## 1. Why

`target/scratch/base-3j60/findings.tsv` lists in `tests/slack/watch.rs` 9 Code Duplication, 2 Large Method (lines 644, 1131), 1 Low
Cohesion, 1 Excess Number of Function Arguments (`message_envelope`, 5), and in `bots.rs` 5 Code Duplication and 1 Excess Number of
Function Arguments (`message_envelope`, 6). `watch.rs` is 1515 lines, above the 1,000-line goal. Reading the files, the repetition has
three roots:

- `bots.rs` carries a byte-for-byte copy of `slack_for_watch`'s config block (`slack_with_bots`, lines 11-24) and of `auth_ok` and
  `open_ok` (lines 26-33), which `watch.rs` already exports `pub(super)`.
- Ten `watch.rs` tests (lines 74, 111, 134, 192, 262, 310, 339, 1269, 1321, 1364) run one script: send `hello`; for each of a list of
  envelopes send it and read the next JSON frame (the ack; `111` and `310` read it and drop it, the other eight record it in a
  shared `acks` vector); sleep 50 ms. Each spells out the `Arc<Mutex<Vec>>`, the `ack_slot` clone, the `move` closure and the
  `async move` block (about 25 lines) around what differs, the envelope list. Two other tests with `ack_slot` do not run this script
  and stay: `watch_applies_backpressure...` (644: sends all three envelopes before reading any, drains with `while let`, records
  `String` ids, and builds its own config with a queue of 1) and `watch_requires_hello_first` (719: two connections, an envelope before
  `hello`, a 1 s wait).
- About 29 tests in `watch.rs` and `bots.rs` spell out `timeout(Duration::from_secs(2), watch.recv()).await.unwrap().unwrap()` (the
  grep counts 28 and 7, of which 6 are followed by `unwrap_err`, an error wait, not an event wait).

Alternatives rejected: a helper over the three lines `http_fake(vec![auth_ok(), open_ok(url)])`, `slack_for_watch`, `slack.watch()`
(by construction a three-line wrapper, and the inline lines show which HTTP replies a test serves; those sites keep them); a builder for the raw envelope JSON of the 16 inline `json!({...})` envelopes (they differ in the very fields
the tests pin, a builder would take most of the fields as parameters); folding `bots.rs`'s six-argument `message_envelope` into
`watch.rs`'s five-argument one (a seventh parameter; the two stay, the bot_id variant is the only caller of the extra argument);
splitting `watch.rs` into files (not asked for here, and the findings are not about size); a parameter object for `message_envelope`
(a struct to move five strings around is the contortion `AGENTS.md` names).

## 2. Target shape

All in `tests/slack/watch.rs`, `pub(super)` where `bots.rs` or `watch_envelopes.rs` use them:

1. `watch_config(api_base: &str) -> SlackConfig`: the current `slack_for_watch` body without the `Slack::new`.
   `slack_for_watch(api_base)` becomes `Slack::new(watch_config(api_base))`.
   `bots.rs`'s `slack_with_bots(api_base, allowed_bots)` becomes `let mut config = watch_config(api_base); config.allowed_bots =
   allowed_bots; Slack::new(config)` (a behavior-carrying wrapper: it adds the allowlist). `bots.rs` deletes its `auth_ok` and
   `open_ok` and imports `super::watch::{auth_ok, open_ok, watch_config}`.
2. `AckingServer`, private to `watch.rs`: `async fn acking_server(envelopes: Vec<Value>) -> AckingServer` starts `ws_fake(1, ..)` whose
   handler sends `hello`, then for each envelope sends it and pushes the next JSON frame it reads (if any) into the shared `acks`,
   then sleeps 50 ms. It owns the `WsFake` and the `Arc<Mutex<Vec<Value>>>`. Methods: `ws_url(&self) -> &str`,
   `wait_for_acks(&self, count)` (the existing 2 s poll, which replaces the free `wait_for_acks`) and `acks(&self) -> Vec<Value>` (a
   snapshot). The test binds the server for its whole life (`let server = acking_server(..).await;`): `WsFake::drop` aborts the accept
   loop and a temporary would drop it before the watch connects. The ten tests of section 1 move to it, and only those.
   `watch_envelopes.rs` stays as it is (imports only): its ack tests do not fit the script (an envelope without an id is never acked;
   another sends six and reads six acks before a `Notify`).
3. `next_event(watch: &mut Watch) -> Event` (`a2amx::slack::Watch`, `a2amx::gateway::Event`): `timeout(Duration::from_secs(2),
   watch.recv()).await.unwrap().unwrap()`, `pub(super)`, used for event waits in `watch.rs` (644's three waits included) and
   `bots.rs`. A wait that expects a timeout or an `Err`, and 719's 1 s wait, keep their own `timeout` call; no timing value changes.
   `watch_envelopes.rs` keeps its own waits.

`bots.rs` also drops its `SlackConfig` import (unused after item 1).

## 3. Claims

| claim | where | how |
| --- | --- | --- |
| `bots.rs` `slack_with_bots` repeats the six config lines of `slack_for_watch` and adds `allowed_bots` | `tests/slack/bots.rs:12-26`, `watch.rs:18-31` | read |
| `bots.rs` `auth_ok`, `open_ok` are copies of `watch.rs:33-42`, which are `pub(super)` | `bots.rs:28-37` | read |
| `watch_envelopes.rs` imports `auth_ok, open_ok, slack_for_watch` from `watch` and has its own two-argument `message_envelope` | `watch_envelopes.rs:10,12-28` | read |
| `ack_slot = Arc::clone` occurs 20 times in `watch.rs` (10 tests: 74, 134, 192, 262, 339, 644, 719, 1269, 1321, 1364), 0 in `bots.rs`, 4 in `watch_envelopes.rs` (2 tests, neither fits) | `rg -c`, read (consultant) | probed |
| tests 111 and 310 run the script and discard the ack (`let _ = next_json`, `watch.rs:324`) | `watch.rs:111,310` | read (consultant) |
| 644 and 719 differ from the script (section 1) | `watch.rs:644-681,719-757` | read (consultant) |
| `http_fake(vec![auth_ok(), open_ok(&ws.url)])` 14 times in `watch.rs`, 6 in `bots.rs` under the name `fake_ws.url` (a grep keyed on `ws.url` misses them); `slack_for_watch(&http.base)` 25 times | `grep -c`, read (consultant) | probed |
| `WsFake::drop` aborts only the accept loop; `HttpFake::drop` stops and joins its thread | `tests/common/fake_discord.rs:59-69,195-199` | read (consultant) |
| `Watch` has an inherent `recv` and implements `ChatWatch`; `Slack::watch(&self)` clones the `Slack` | `src/slack/watch.rs:41,62-66`, `src/slack.rs:172-174` | read (consultant) |
| `timeout(Duration::from_secs(2), watch.recv()` or `ChatWatch::recv` 28 in `watch.rs`, 7 in `bots.rs`, 6 of them `unwrap_err` | `grep -c` | probed |
| the 7-envelope test (192) is exactly the script: six ignored envelopes then E7, each followed by an ack read, then a 50 ms sleep | `watch.rs:192-260` | read |
| `watch_requires_hello_first` uses 2 connections and an early frame before `hello` | `watch.rs:719-` | read |
| `tests/slack/watch.rs` is 1515 lines | `wc -l` | probed |
| `slack_for_watch` outside `tests/slack`: none | `grep -rn` over `tests` | probed |

## 4. Pins and mutation

No new tests. The existing `tests/slack` suite is the contract and must pass unchanged in meaning. The tester runs the same bounded
mutant set before and after and compares the kill sets, in `src/slack/watch.rs` (the ack send, the hello-first rule 190-205, the subtype and thread_ts drops 327-337, the bot_id allowlist 351-352, the mention rules 366-378, the entity unescape, the backoff state 118-140, the ping and silence timer 220-224), `src/chat_ws.rs` (`FRAME_LIMIT`, `backoff_duration`) and `src/slack.rs` (the socket-URL filter at 306). A skipped ack shows as a 2 s wait timeout, which counts as a kill. A mutant killed before and not after is a defect of the
refactor. Real-time pins (backoff, ping, 719's 1 s wait, the 50 ms-sleep tests) are rerun at least 3 times before a difference is called a defect. Mutation only in a scratch
snapshot, bounded as `AGENTS.md` says; none touches `exe`, `current_exe` or `foreground`.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only the files of section 0, this spec and, if needed, `docs/verification-debt.md`.
3. `cargo test --test slack -- --list` names the same tests before and after; each test keeps its `assert*` calls except where an
   assert moves into `AckingServer` (the developer lists any).
4. CodeScene compare against `target/scratch/base-3j60`: no finding in the three files rises, none is added anywhere, total at most
   the base. Hand estimate (not a scan): `bots.rs` loses 1-3 duplication findings and `watch.rs` 3-6; the Large Methods and near-twin
   tests stay and are named in the review record as accepted. No further helper is added to clear them. Scan form:
   `CS_DISABLE_VERSION_CHECK=1 scripts/codescene-count.sh scan --out DIR --index` after `git add` of the changed files, then
   `compare target/scratch/base-3j60 DIR`; the developer runs `git restore --staged .` afterwards and the architect repeats the scan.
5. Mutation pass as in section 4.
6. The a2amx binary of a working session is not rebuilt from this tree.

## 6. Out of scope

`src/`, `main.rs`, `rest.rs`, `provider.rs`, `tests/common`, a split of `watch.rs`, renaming or reordering tests, a change to any
timing value, a builder for envelope JSON, the Large Methods at `watch.rs:644` and `:1131` beyond what the shared script removes, the
`message_envelope` argument counts.

## Amendment 1 (architect, after the implementation scan; raised by the owner's assistant)

Acceptance item 4 said no finding in the three files rises. The architect's repeat of the developer's scan (`target/scratch/base-3j60`
against the candidate, 784 to 784) shows two rises: `tests/slack/bots.rs` Code Duplication 5 to 6, and a file-level String Heavy
Function Arguments finding in `tests/slack/watch.rs` (0 to 1). Cause, read from the diff and the scan: the duplication detector regroups
the near-twin test bodies that remain once the shared setup lines leave (the same bodies, one cluster more), and the string-argument
rule is a share of string-literal arguments in a file, which grows when 460 lines of non-string boilerplate are deleted. Neither
finding points at a function; the only ways to clear them are a new helper over near-twin tests or padding, both barred by
`AGENTS.md` ("do not add a wrapper only to clear a finding"). Resolution: item 4 is restated as "no finding rises, except the
two named above, which are accepted debt with the reason given here; none is added anywhere else; the total is at most the base".
Change tag stays `engineering` (the diff is clearer: a 55-line copy and ten 25-line scripts are gone). This amendment changes no code and
no other rule. A reader who disagrees can revert `2f461da`; the criterion is not marked as passed.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness. BLOCKED/amend cycles: 0. Change tag: `engineering` (bots.rs loses its 55-line copy of the watch config and two reply builders; ten tests lose a 25-line ack server script; `watch.rs` 1515 to 1338 lines, 460 lines deleted and 239 added). CodeScene 784 to 784: `watch.rs` Code Duplication 9 to 8 and Large Method 2 to 1, but `bots.rs` Code Duplication 5 to 6 and a new file-level `watch.rs` String Heavy Function Arguments. Both rises follow from the removed boilerplate (the duplication detector regroups the remaining near-twin bodies; the string-argument ratio is a file-level share that grows when the repeated non-string lines go). They are not a design problem and no helper was added to clear them; acceptance item 4 ("no finding in the three files rises") was not met as locked; Amendment 1 above restates it with the two rises named and accepted. The estimate of 4 to 8 findings gone was again too high (actual net 0).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the list of ten ack-script tests named 310 correctly only by accident and left out 719, and said three tests differ while the 7-envelope test at 192 is exactly the script | list rewritten: ten tests move (74, 111, 134, 192, 262, 310, 339, 1269, 1321, 1364); 644 and 719 stay |
| draft review | consultant | item 4 (a rig over the HTTP fake, client and watch lines) was left to the developer's judgment and is a wrapper by construction | item dropped, reason in section 1 |
| draft review | consultant | `watch_envelopes.rs` holds the same patterns but its ack tests do not fit the script | spec says it stays as it is, with the reason |
| draft review | consultant | `AckingServer` lifetime (a temporary drops the fake), `acks()` as a snapshot, `ack_ids()` unused | section 2 states each |
| draft review | consultant | claims anchors off (bots.rs 12-26, 28-37), a grep keyed on `ws.url` missed 6 sites in `bots.rs`, `SlackConfig` import would go unused, mutation plan omitted `src/chat_ws.rs` | claims and mutation plan corrected |
| architect review | architect | acceptance 4 assumed no finding rises; the scan shows two metric rises | recorded above as accepted, with reasons |

Tester: 16 mutants (ack dropped and doubled, hello-first, subtype, thread_ts, allowlist, mention, unescape, backoff state, ping timer, `FRAME_LIMIT`, `backoff_duration`, URL filter, own-user, `channel_type` im, missing `channel_type`) all killed before and after; backoff rerun 3 of 3 in each snapshot. No survivor. The tester's own aggregate `cargo test` timed out at 900 s under load (not a failure). Architect's checks on the final tree: CodeScene `--index` scan repeated (784 to 784, the same two rises), `cargo test` 2080 passed, 0 failed, 3 ignored, clippy, fmt and `git diff --check` clean. The architect ran no mutants of their own this spec; the tester's table covers the moved script.
