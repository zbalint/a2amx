# Spec 3j35: `wire.rs` splits the frame decoder's two stages and the client frame body checks

## 0. Status

LOCKED (consultant review absorbed, section 8). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j35-2026-12-08`. Tag for every change: engineering. Not a public-interface change: the wire format, the error texts and the public items are unchanged.

**Scope (may be edited):** `src/wire.rs` only: `FrameDecoder::push` and two private methods next to it, `ClientFrame::decode` and two private free functions.
**Does not touch:** any other file, any other function in `wire.rs`, any error text, `MAX_FRAME_LEN`, tests, `docs/`.

## 1. Why

CodeScene scores `src/wire.rs` 9.39 with two Complex Methods (cc 11 each). `FrameDecoder::push` mixes two stages of one state machine in a single loop: collecting the four length bytes (and rejecting a length above `MAX_FRAME_LEN`) and collecting the payload; it also carries a dead `let Some(expected) = self.expected else { continue }` that would spin if it were ever reached. `ClientFrame::decode` repeats the same body-shape check five times (empty body three times, exactly one byte twice) with identical wording apart from the frame name. A senior would name the two stages and write the check once, with or without the tool.

A probe in the tree (then reverted; copy at `target/scratch/3j35-probe/wire.rs`): `wire.rs` 10.00, `cargo clippy --all-targets -- -D warnings` clean, `cargo test --test wire --test prop_wire` 11 + 39 passed.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| In `push`, with `expected == None` the loop fills `header` from `bytes`, breaks if fewer than four bytes are present, parses the big-endian length, resets `header` and `header_len`, and on a length above `MAX_FRAME_LEN` clears `buf` and bails (leaving `expected` `None`, so the decoder is reusable); a zero length pushes an empty payload and continues; otherwise it sets `expected` and clears `buf`. With `expected == Some(n)` it breaks when no bytes remain, takes `min(n - buf.len(), remaining)` bytes, and pushes `mem::take(buf)` and clears `expected` once `buf.len() == n`. | `src/wire.rs:53-107` | read |
| The `let Some(expected) = self.expected else { continue }` branch is unreachable: the block above it either leaves `expected` `Some`, or `continue`s, or `break`s. | `wire.rs:77-79` | read |
| After a partial payload the next iteration breaks on `available == 0`, so returning `None` from the payload stage and breaking is equivalent to the old fall-through. | `wire.rs:80-92` | read |
| `ClientFrame::decode` tags 0x03, 0x04, 0x06 bail with `client {detach,redraw,release} frame body must be empty`; tags 0x05 and 0x07 bail with `client {scroll,mode} frame body must be one byte`; tag 0x02 bails with `client resize frame body must be 4 bytes` (not shared: a different shape). | `wire.rs:783-845` | read |
| No test asserts any of these error texts or the frame-length error text; the decoder and the frames are pinned by `tests/wire/frames.rs`, `tests/prop_wire.rs` and the stream tests through behaviour (`is_err`, round trips, chunk boundaries). | grep over `tests` | read (so a text mutant is a gap to classify) |

The architect re-checks every row at lock time and repeats the probe.

## 3. Target shape

In `impl FrameDecoder`:
1. `fn read_header(&mut self, bytes: &[u8], cursor: &mut usize) -> Result<Option<usize>>`: the header collection; `Ok(None)` while fewer than four bytes are available; otherwise resets `header_len` and `header`, and on `length > MAX_FRAME_LEN` clears `buf` and bails with the existing text, else `Ok(Some(length))`.
2. `fn read_payload(&mut self, bytes: &[u8], cursor: &mut usize) -> Option<Vec<u8>>`: `let expected = self.expected?;` takes `min(expected - buf.len(), bytes.len() - *cursor)` bytes; `None` while `buf.len() < expected`; otherwise clears `expected` and returns `mem::take(&mut self.buf)`.
3. `push` keeps its doc comment and signature; its loop: `if self.expected.is_none() { let Some(length) = self.read_header(..)? else { break }; if length == 0 { frames.push(Vec::new()); continue; } self.expected = Some(length); self.buf.clear(); }` then `let Some(frame) = self.read_payload(..) else { break }; frames.push(frame);`. The dead `else continue` is gone.

Free functions after `ClientFrame`'s impl, private:
4. `fn require_empty_body(body: &[u8], frame: &str) -> Result<()>` bailing `client {frame} frame body must be empty`.
5. `fn single_byte_body(body: &[u8], frame: &str) -> Result<u8>` returning the byte of a one-byte body, else bailing `client {frame} frame body must be one byte`.
6. `ClientFrame::decode` uses them for tags 0x03/0x04/0x06 (`require_empty_body(body, "detach")?` and so on) and 0x05/0x07 (`byte_to_scroll(single_byte_body(body, "scroll")?)?`; `match single_byte_body(body, "mode")? { 0 => .., 1 => .., value => bail!(..) }`); tags 0x01, 0x02 and the unknown-tag arm are unchanged.

Order of effects (unchanged): for a header the bytes are consumed into `header` first, the length is validated before any payload byte is buffered, an over-length frame clears `buf` and leaves no pending length, and frames completed earlier in the same call are dropped with the error exactly as now. No `pub`. The error texts are byte-identical.

## 4. Pins

No new test. Differential: per-function body comparison of every other function in `wire.rs` (byte-identical); the moved header and payload statements against the old loop body; every `bail!` string in the old `push` and `decode` against the new code (character for character).

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j35-tester/` with its OWN `CARGO_TARGET_DIR`, bounded runs per AGENTS.md; `wire.rs` does not re-exec the binary (isolated). Per mutant a `timeout` (a hang counts as caught by it) and `cargo test --test wire --test prop_wire --test attach_cli` (the attach and bridge tests exercise the decoder end to end). Mutants: `read_header` `>` to `>=` on `MAX_FRAME_LEN` (a frame of exactly the maximum must still decode: say whether a test sends it); `read_header` does not clear `buf` on the over-length error; `read_header` forgets to reset `header_len`; `read_payload` takes `min` the other way; `read_payload` does not clear `expected` on completion; `push` zero length does not `continue`; `push` does not clear `buf` when setting `expected`; `require_empty_body` inverted; `single_byte_body` accepts two bytes; the `mode` match arms swapped; a `bail!` text changed (expected gap: no test asserts texts). Also ask what the spec does not say: an over-length header split across two `push` calls, and the decoder reused after the error.

## 6. Order of work and acceptance

Move first, no other edit. Then `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`, `CS_DISABLE_VERSION_CHECK=1 cs check src/wire.rs` (expected 10.00), `git status --short` shows only `src/wire.rs`.

## 7. Out of scope

`encode_frame`, the server frame decoder, the length limits, any new test, other findings in other files.
