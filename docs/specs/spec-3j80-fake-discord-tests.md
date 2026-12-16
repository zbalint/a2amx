# Spec 3j80: fake Discord test server split by what it fakes, long fake-server functions split by step

## 0. Status

LOCKED. Context `a2amx-fake-discord-tests-3j80-2026-12-16`. Location `/home/zbalint/workspace/a2amx`, branch `develop`, base `be2eb91`. Test-support only; no test body changes.

Scope (may be edited): `tests/common/fake_discord.rs` (becomes the parent); new `tests/common/fake_discord/http.rs`, `tests/common/fake_discord/ws.rs`, `tests/common/fake_discord/guild.rs`.
Does not touch: `src/`, `tests/common/mod.rs`, every caller of `common::fake_discord` (10 files outside `tests/common`: `tests/relay/main.rs`, `tests/discord/main.rs`, `tests/discord/gateway_backlog.rs`, `tests/gateway_background.rs`, `tests/slack/{main,bots,provider,watch,watch_envelopes}.rs`, `tests/slack/watch/reconnect.rs`), other specs.

## 1. Why

`tests/common/fake_discord.rs` (719 lines) has 12 CodeScene findings at base `target/scratch/base-3j79` (595 total): Low Cohesion (file), Complex Method and Bumpy Road in `http_fake` (71), `read_http_request` (134), `FakeDiscord::new` (327, also Large Method, 126 lines), `start_fake_http` (593), `fake_http_route` (629); Complex Conditional (405). The file holds three things that do not share state: a scripted HTTP server (also used by the Slack tests), WebSocket fake helpers (also used by the Slack watch and relay tests), and `FakeDiscord`, the stateful fake guild with its REST routes and gateway.

The file holds `FakeDiscord` as a whole in what the third child will own (the stateful guild, its REST routes and its HTTP server, and its WebSocket gateway), so it is named `guild.rs`.

Two accept loops are the same loop written twice (`http_fake` lines 79-125, `start_fake_http` 601-625: stop check, nonblocking accept, 2 ms sleep on `WouldBlock`, break on error), and both write an HTTP/1.1 response by hand.

Alternatives rejected: leave the Complex Method findings and only split the file (the findings stay and the long functions stay hard to read); a trait or struct hierarchy for the two servers (one loop function and one reply writer are enough); touching the callers (a `pub use` in the parent keeps every `common::fake_discord::x` path).

## 2. Target shape

`tests/common/fake_discord.rs` is the parent: `mod http; mod ws; mod guild;` and `pub use` of every item the callers use today (`HttpReply`, `HttpRequest`, `HttpFake`, `http_fake`, `read_http_request`, `discord_for_http`, `WsFake`, `ws_fake`, `send_json`, `next_json`, `next_close_code`, `next_raw_frame`, `ws_config`, `discord_for_ws`, `hello`, `FakeDiscord`), plus the `#[cfg(test)] mod tests` it has today, unchanged. Imports move with the items (the parent keeps only what `tests` needs).

`http.rs` owns the scripted HTTP server and the request reader:
- `fn serve_until_stopped(listener: TcpListener, stop: std_mpsc::Receiver<()>, mut serve: impl FnMut(TcpStream))`: the one accept loop. Behavior as in both copies today: check `stop.try_recv().is_ok()` first, `accept`, `WouldBlock` sleeps 2 ms and continues, any other accept error ends the loop, otherwise `serve(stream)`.
- `fn write_reply(stream: &mut TcpStream, reply: &HttpReply)`: status line (`Too Many Requests` for 429, `OK` otherwise), `Content-Length`, `Connection: close`, the reply's headers, the body, shutdown. Callers: `http_fake` and `FakeDiscord`'s server (the second builds an `HttpReply::text(status, body)`; its bytes on the wire are the same as the hand-written format today: no extra headers, `OK` for every status but 429, and 429 is never returned by it).
- `serve_until_stopped` and `write_reply` are `pub(super)` and not re-exported; `guild.rs` reaches them as `super::http::...`. `write_reply` writes the status line, `Content-Length`, `Connection: close` and the extra headers, then the body in a second `write_all`, then shuts the stream down (the pattern of `http_fake` today; `start_fake_http` wrote one `write_all`, not observable).
- `http_fake` keeps its signature; its thread body is `serve_until_stopped` with a closure that reads the request, records it when it parsed, and then always takes the next scripted reply (default `200 null`) and writes it, so a `None` request still uses up a scripted reply (as today, lines 93-101); a `silent` reply sleeps 2 s and shuts the stream down without writing. The server of `FakeDiscord` differs on purpose: a `None` request gets no reply and the stream is dropped (as today, lines 614-616). The two rules stay as they are.
- `read_http_request` keeps its signature and contract (`None` on timeout, EOF, more than 64 KiB of head, bad UTF-8, a malformed header line or `Content-Length`, a body that is not UTF-8): three steps. `fn read_head(stream: &mut TcpStream) -> Option<(Vec<u8>, usize)>` returns the bytes read so far and the end of the head; it keeps the check order of lines 144-149 (the `\r\n\r\n` search first, the 64 KiB limit after, so a head completed by the chunk that passes 64 KiB still parses). `fn parse_head(head: &str) -> Option<RequestHead>` is pure, with `struct RequestHead { method: String, path: String, headers: HashMap<String, String>, content_length: usize }`, and keeps today's rules exactly: the request line needs a method and a path (fewer than two tokens is `None`); empty lines are skipped; a header line without `:` is `None`; the key is lowercased but not trimmed, the value is trimmed; `content-length` is matched on the untrimmed key with `eq_ignore_ascii_case`, a value that does not parse is `None` at once, and a later duplicate wins. `fn read_body(stream, bytes: Vec<u8>, head_end: usize, content_length: usize) -> Option<String>` reads until the declared length. `read_http_request` composes them and builds the `HttpRequest`.
- `HttpFake`, `HttpReply`, `HttpRequest`, `discord_for_http` move as they are.

`ws.rs`: `WsFake`, `ws_fake`, `send_json`, `next_json`, `next_close_code`, `next_raw_frame`, `ws_config`, `discord_for_ws`, `hello`, moved as they are.

`guild.rs` owns `FakeDiscord` and its private state:
- `start_fake_http` becomes `fn serve_guild_http(state: Arc<Mutex<FakeState>>) -> (String, std_mpsc::Sender<()>, thread::JoinHandle<()>)` in `guild.rs`, calling `serve_until_stopped` with a closure that reads the request, answers it through `fake_http_route` and `write_reply(&HttpReply::text(status, body))`.
- `FakeState` gets one method per REST route, each returning `(u16, String)`: `list_channels`, `member_count`, `create_channel(&mut self, body: &str)`, `post_message(&mut self, path: &str, body: &str)`; `fn fake_http_route(state, request)` becomes a `match` on the method with guards on the path (the guild paths are built from the guild id, so they are not literal patterns) that only dispatches. Route order and results are unchanged: guild channels GET, member count GET (increments `member_count_requests`), channel create POST (`500` when `fail_channel_creates`, `400` on bad JSON), channel message POST (`404` when `fail_posts`, `400` on bad JSON, channel id between `/channels/` and `/messages`), anything else `404 {}`.
- The gateway task body (126 lines) becomes `async fn serve_gateway(listener, slots)` for the accept loop, `async fn handshake(socket) -> Option<(sink, source)>` (hello, wait for identify, ready) and `async fn pump(sink, source, out_rx, close_rx)` (the `select!`). `serve_gateway` awaits `handshake` and `pump` inline, one connection at a time, with no `tokio::spawn` per connection: today the next connection is accepted only after the pump ends, `gateway_task.abort()` in `Drop` ends the live connection with the task, and `close_gateway` relies on one generation at a time. The generation increases only after a successful handshake (today line 384, after ready is sent); every failure exit of the handshake (a failed `accept_async`, a failed hello send, a first frame that is not text, a failed ready send) goes on to the next accept. The registration and the deregistration by generation are one small `GatewaySlots` type, with `register(generation, out_tx, close_tx)` and `release(generation)` carrying the generation guard of lines 425-439, holding the two separate `Arc<tokio::sync::Mutex<Option<..>>>` (`close_gateway` takes the close slot and then polls the tx slot, so they stay two locks); it replaces the loose pair `gateway_tx`/`gateway_close` in `FakeDiscord`. The heartbeat condition (line 405) is written inline as nested conditions in `pump`; no one-caller predicate helper.
- `FakeDiscord`'s public methods and fields are unchanged: `new`, `discord_config`, `set_member_count`, `member_count_requests`, `set_fail_posts`, `set_fail_channel_creates`, `channels`, `posts`, `push_message`, `close_gateway`, `api_base`, `gateway_url`, and the `Drop` order (abort gateway task, send stop, connect to wake the accept loop, join).

No behavior changes: ports, timings (2 ms accept sleep, 1 s request read timeout, 2 s silent reply, 50 ms heartbeat interval, 5 ms retry in `push_message`, 10 s and 2 s deadlines), response bytes and the order of side effects stay as they are.

## 3. Out of scope and expected stays

`src/`; the callers; renaming a public item; changing a timing; the `#![allow(...)]` line (kept in the parent and repeated in each child, as `tests/common/mod.rs` does).

CodeScene findings the architect expects may stay, recorded as accepted if the design is the honest one: Complex Method on `pump` (a `select!` of three arms with a four-arm inner match and conditions: the protocol loop, not code that gets clearer when split further), the Complex Conditional of the heartbeat check, and Low Cohesion in `ws.rs` (free helpers that share no state) or `guild.rs`. The developer reports every finding left per file and adds no helper to clear one.

## 4. Acceptance

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`: no output.
2. `cargo test --test discord --test relay --test slack --test gateway_background` pass; the in-file test (`common::fake_discord::tests::push_message_survives_gateway_reconnect`, compiled into every binary with `mod common;`, 36 of them) passes, for example `cargo test --test relay -- push_message_survives`. Before the full run the developer checks that the re-exports do not warn in a binary that uses none of them: `cargo clippy --test omp_smoke -- -D warnings`. If it warns (`unused_imports`), the parent's `#![allow(...)]` line gains `unused_imports` and the report says so; nothing else is reshaped. Full `cargo test --no-fail-fast`: pass, log saved.
3. `git diff --stat` lists only the four scoped files; no caller changed; `rg -n "fake_discord" tests --glob '!tests/common/fake_discord*'` output equals base (the same lines).
4. The `--list` of `discord`, `relay`, `slack`, `gateway_background` equals base (same names, same count).
5. `wc -l` of every new file under 1,000; the parent small.
6. The developer runs `CS_DISABLE_VERSION_CHECK=1 cs check --file-name <path> < <path>` on the parent and each new file and reports every finding left. The architect stages everything (new files included), runs `scripts/codescene-count.sh scan --out target/scratch/cand-3j80 --index` and `compare` against `target/scratch/base-3j79`: the 12 findings of `tests/common/fake_discord.rs` cleared except §3, none added elsewhere. The developer leaves changes unstaged.
7. Tester mutation pass in a scratch snapshot (AGENTS.md bounds, no ulimit command): the fakes' observable behavior through the callers: reply order and the default `200 null` reply, `silent` reply, 429 status text and headers, request recording (method, path, header lowercase, body), 64 KiB head limit, content-length body read, route table, `500`/`404` failure switches, channel id numbering from 100, member count and its request counter, post storage per channel, gateway hello and ready, heartbeat ack, close frame, generation guard on reconnect, `push_message` retry and deadline, `close_gateway` result, Drop joining. A survivor is classified; a survivor present in the base is a gap entry, not a failure of the split.

## 5. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| the file has 719 lines and 12 findings | `target/scratch/base-3j79/findings.tsv` | read |
| the two accept loops are the same loop | `tests/common/fake_discord.rs:79-125, 601-625` | read |
| `start_fake_http` writes `HTTP/1.1 {status} OK` for every status | line 619 | read |
| `http_fake` writes `Too Many Requests` only for 429 | lines 110-114 | read |
| the fake route never returns 429 | `fake_http_route` | read |
| callers reach the module only through `common::fake_discord::`; 10 caller files outside `tests/common`; no `#[path]` or `include!` names the file directly | `rg fake_discord tests` | probed (consultant and architect) |
| the items used by callers | `rg` of the use lines | developer lists each before editing |
| the in-file test is compiled into the 36 binaries that have `mod common;` | `tests/common/mod.rs:7`, `rg "mod common;"` and `#[path = "../common/mod.rs"]` | probed (consultant) |
| `tests/omp_smoke.rs` does not use `fake_discord` (only `mod common;`), so it is the binary that checks unused re-exports | `rg -n "common|discord" tests/omp_smoke.rs` | probed (consultant) |
| `http_fake` takes a scripted reply for a `None` request, the guild server writes none | `tests/common/fake_discord.rs:93-101, 614-616` | read |
| the pump runs inside the one gateway task; the generation increases after ready | lines 348-440, 384 | read |

## 6. Order of operations

Test support only; no file system or authorization effect beyond loopback sockets in the tests. The developer creates `tests/common/fake_discord/` and edits the parent in one step; changes stay unstaged and uncommitted.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5` (a2amx-consultant, harness `claude`); developer harness `agy`, planning, working and advisor Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0.

Result: `tests/common/fake_discord.rs` 719 lines to a 43-line parent plus `fake_discord/http.rs` (228), `ws.rs` (108) and `guild.rs` (467); no caller changed. Full suite 2133 passed, 0 failed, 3 ignored; the test lists of `discord`, `relay`, `slack`, `gateway_background` equal base. CodeScene 595 to 586: the 12 findings of the file cleared, 3 remain in the new files and are accepted: Bumpy Road in `pump` (`guild.rs:371`, the gateway `select!` protocol loop), Complex Conditional in `pump` (`guild.rs:391`, the heartbeat check written inline as the spec decided) and Bumpy Road in `serve_until_stopped` (`http.rs:67`, the stop check plus the nonblocking accept match). `unused_imports` was added to the parent's allow line, as spec §4.2 provides.

Time: developer round about 26 min; tester round about 2 h by its own report (25 independent mutants, with a first runner and a contaminated batch discarded).

Mutants: tester 25 independent, 10 killed, 14 survivors that survive identically on the base (entered in `docs/verification-debt.md` as no seam), 1 timeout (stop check, no assertion, also on the base). Developer reported two mutants as killed that the tester and the architect found to survive: the `429` reason phrase (the clients ignore it) and the generation guard of `GatewaySlots::release` (no test races a reconnect); the architect reran both on the final tree and both pass the suites, so the developer's "killed" was wrong (probably another failure of its mutant run) and is recorded as a developer miss. Both are base behavior, so no split loss. `src/` untouched; the sources were restored by checksum after the architect's mutants.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the scan with `--index` and "the developer leaves changes unstaged" contradicted each other (architect miss) | architect stages and scans, as in 3j79 |
| Draft review | consultant | the closure for `http_fake` could be folded with the guild server's `None` rule, shifting scripted replies (architect miss: failure paths of the two loops not listed) | both rules stated |
| Draft review | consultant | the gateway pump could be spawned per connection, changing `Drop` and generation behavior (architect miss) | inline, one connection at a time, generation after ready stated |
| Draft review | consultant | claims table: `omp_smoke` does not use the fake, 10 caller files not about 25, 36 binaries compile the in-file test (architect miss: from recall) | rows corrected, `omp_smoke` named as the unused re-export check |
| Draft review | consultant | possible `unused_imports` on the re-exports; file named `gateway.rs` holds the whole guild; visibility of the shared helpers; `read_head` check order and `parse_head` rules; `write_reply` write pattern; one-caller `is_heartbeat` helper and `GatewaySlots` without methods | `guild.rs`, `pub(super)`, rules spelled out, helper dropped, `register`/`release` required |
| Implementation | developer | `cargo clippy --test omp_smoke` warned `unused_imports` on the re-exports | `unused_imports` added to the parent's allow, as §4.2 provides |
| Tester pass | developer | two mutants reported killed that survive (above) | recorded; not a split loss |
| Tester pass | tester | 14 survivors and 1 timeout present on the base | `docs/verification-debt.md` |

Change tags: the three-way split, `serve_until_stopped`, `write_reply`, `read_head`/`parse_head`/`read_body`, `handshake`/`pump`/`serve_gateway`, `GatewaySlots` and the per-route `FakeState` methods: `engineering`. No `cs-driven` change.
