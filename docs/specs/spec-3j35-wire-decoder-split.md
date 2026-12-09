# Spec 3j35: `wire.rs` splits the frame decoder's two stages and the client frame body checks

## 0. Status

LOCKED (consultant review absorbed, section 8). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-refactor-3j35-2026-12-08`. Tag for every change: engineering. Not a public-interface change: the wire format, the error texts and the public items are unchanged.

**Scope (may be edited):** `src/wire.rs` (`FrameDecoder::push` and two private methods next to it, `ClientFrame::decode` and two private free functions) and `tests/wire/frames.rs` (two new tests, section 4).
**Does not touch:** any other file, any other function in `wire.rs`, any error text, `MAX_FRAME_LEN`, any existing test, `docs/`.

## 1. Why

CodeScene scores `src/wire.rs` 9.39 with two Complex Methods (cc 11 each). `FrameDecoder::push` mixes two stages of one state machine in a single loop: collecting the four length bytes (and rejecting a length above `MAX_FRAME_LEN`) and collecting the payload; it also carries a dead `let Some(expected) = self.expected else { continue }` that would spin if it were ever reached. `ClientFrame::decode` repeats the same body-shape check five times (empty body three times, exactly one byte twice) with identical wording apart from the frame name. A senior would name the two stages and write the check once, with or without the tool.

A probe in the tree (then reverted; copy at `target/scratch/3j35-probe/wire.rs`): `wire.rs` 10.00, `cargo clippy --all-targets -- -D warnings` clean, `cargo test --test wire --test prop_wire` 11 + 39 passed.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| In `push`, with `expected == None` the loop fills `header` from `bytes`, breaks if fewer than four bytes are present, parses the big-endian length, resets `header` and `header_len`, and on a length above `MAX_FRAME_LEN` clears `buf` and bails (leaving `expected` `None` and no pending state; the stream itself is no longer aligned, and the one production caller, `src/client.rs`, drops the connection on the error); a zero length pushes an empty payload and continues; otherwise it sets `expected` and clears `buf`. With `expected == Some(n)` it breaks when no bytes remain, takes `min(n - buf.len(), remaining)` bytes, and pushes `mem::take(buf)` and clears `expected` once `buf.len() == n`. | `src/wire.rs:53-107` | read |
| The `let Some(expected) = self.expected else { continue }` branch is unreachable: the block above it either leaves `expected` `Some`, or `continue`s, or `break`s. | `wire.rs:77-79` | read |
| After a partial payload the next iteration breaks on `available == 0`, so returning `None` from the payload stage and breaking is equivalent to the old fall-through. | `wire.rs:80-92` | read |
| `ClientFrame::decode` tags 0x03, 0x04, 0x06 bail with `client {detach,redraw,release} frame body must be empty`; tags 0x05 and 0x07 bail with `client {scroll,mode} frame body must be one byte`; tag 0x02 bails with `client resize frame body must be 4 bytes` (not shared: a different shape). | `wire.rs:783-845` | read |
| No test asserts the client body-shape texts; the frame-length error text is only partly pinned (`tests/wire/frames.rs:35-38` accepts a message containing "maximum" or "large"). The decoder is pinned through behaviour: chunk boundaries (`frames.rs:16-24`, `prop_wire.rs:126-147`), a frame of exactly the limit (`prop_wire.rs:209-227`, `frames.rs:47-64`), malformed client frames (`prop_wire.rs:75-94`). `ClientFrame::decode`'s only production caller is `src/daemon/attach.rs:290`. | grep, read | read |
| Invariant: `buf` is empty whenever `expected` is `None` (its only writers are `clear` in the header stage, `extend` reached only with `expected` `Some`, and `mem::take`), and `header` is fully overwritten by the next four bytes after `header_len` is reset. So the `buf.clear()` calls and `self.header = [0; 4]` are defensive, and a mutant that drops one is equivalent. | `wire.rs:43-107` | read |
| No named test sends a zero-length frame; only the uniform proptest payload range (0..=2048) can, about once per run. In the old loop the `length == 0` branch is needed because the `available == 0` break comes before the completion check. | `tests/wire`, `tests/prop_wire.rs:9`, `wire.rs:74-92` | read |

The architect re-checks every row at lock time and repeats the probe.

## 3. Target shape

In `impl FrameDecoder`:
1. `fn read_header(&mut self, bytes: &[u8], cursor: &mut usize) -> Result<Option<usize>>`: the header collection; `Ok(None)` while fewer than four bytes are available; otherwise resets `header_len` and `header`, and on `length > MAX_FRAME_LEN` clears `buf` and bails with the existing text, else `Ok(Some(length))`.
2. `fn read_payload(&mut self, bytes: &[u8], cursor: &mut usize) -> Option<Vec<u8>>`: `let expected = self.expected?;` takes `min(expected - buf.len(), bytes.len() - *cursor)` bytes; `None` while `buf.len() < expected`; otherwise clears `expected` and returns `mem::take(&mut self.buf)`. It has no early return on zero available bytes, so `expected == Some(0)` completes at once and returns an empty frame.
3. `push` keeps its doc comment and signature; its loop: `if self.expected.is_none() { let Some(length) = self.read_header(..)? else { break }; self.expected = Some(length); self.buf.clear(); }` then `let Some(frame) = self.read_payload(..) else { break }; frames.push(frame);`. The `length == 0` branch is gone (a zero-length frame now takes the same path as any frame and completes in `read_payload`), and so is the dead `else continue`; the redundant `self.expected = None` assignments are dropped (it is already `None` there). The `buf.clear()` calls and `header = [0; 4]` stay as defensive resets.

Free functions after `ClientFrame`'s impl, private:
4. `fn require_empty_body(body: &[u8], frame: &str) -> Result<()>` bailing `client {frame} frame body must be empty`.
5. `fn single_byte_body(body: &[u8], frame: &str) -> Result<u8>` returning the byte of a one-byte body, else bailing `client {frame} frame body must be one byte`.
6. `ClientFrame::decode` uses them for tags 0x03/0x04/0x06 (`require_empty_body(body, "detach")?` and so on) and 0x05/0x07 (`byte_to_scroll(single_byte_body(body, "scroll")?)?`; `match single_byte_body(body, "mode")? { 0 => .., 1 => .., value => bail!(..) }`); tags 0x01, 0x02 and the unknown-tag arm are unchanged.

Order of effects (unchanged): for a header the bytes are consumed into `header` first, the length is validated before any payload byte is buffered, an over-length frame clears `buf` and leaves no pending length, and frames completed earlier in the same call are dropped with the error exactly as now. No `pub`. The error texts are byte-identical.

## 4. Pins

Two new tests in `tests/wire/frames.rs`, written first and shown passing on the old code (they pin the zero-length edge the refactor touches): `a_zero_length_frame_ending_a_chunk_is_delivered_in_that_push` (`push` of `[0, 0, 0, 0]` returns exactly one empty frame) and `a_zero_length_frame_before_another_frame_keeps_order` (`push` of `[0, 0, 0, 0, 0, 0, 0, 2, 7, 8]` returns the empty frame then `[7, 8]`). Differential: per-function body comparison of every other function in `wire.rs` (byte-identical); the moved header and payload statements against the old loop body; every `bail!` string in the old `push` and `decode` against the new code (character for character); the only deletions are the dropped `self.expected = None` assignments (in the over-length error path and in the zero-length branch), the removed `length == 0` branch, the dead `let Some(expected) = self.expected else { continue }` (replaced by the `?` in `read_payload`) and the old payload step's `if available == 0 { break }` guard (its work is done by `read_payload` returning `None` while the buffer is short); they are named in the report.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j35-tester/` with its OWN `CARGO_TARGET_DIR`, bounded runs per AGENTS.md; `wire.rs` does not re-exec the binary (isolated). Per mutant a `timeout` (a hang counts as caught by it) and `cargo test --test wire --test prop_wire --test daemon --test attach_cli` (the daemon attach stream tests reach `ClientFrame::decode` from its one production caller). Mutants: `read_header` `>` to `>=` on `MAX_FRAME_LEN` (expected killed by `decoder_accepts_a_frame_of_exactly_the_limit`); `read_header` does not clear `buf` on the over-length error, `push` does not clear `buf` when setting `expected`, `read_header` forgets `self.header = [0; 4]` (all three expected equivalent by the invariant in section 2); `read_header` forgets to reset `header_len`; `read_payload` takes `max` instead of `min`; `read_payload` does not clear `expected` on completion; `read_payload` returns `None` for a zero expected length (expected killed by the new zero-length tests); `require_empty_body` inverted; `single_byte_body` accepts two bytes; the frame-length `bail!` text loses "maximum" (killed) or changes otherwise (expected gap); a client body-shape `bail!` text changed (expected gap: no test asserts it). Also ask what the spec does not say: an over-length header split across two `push` calls, and the decoder reused after the error.

How each mutant runs (amendment A2): build once with `cargo test --no-run` under the memory guard, then run each test binary directly, one at a time, in a subshell with `ulimit -v 3145728` (a 3 GiB address-space limit that the daemons the tests spawn inherit) under `setsid timeout -k 5 120`, so the timeout ends the whole process group and a runaway allocation fails instead of thrashing. Order: `wire` and `prop_wire` first; a failure in either kills the mutant and the daemon targets are not run. The mutants that can loop without consuming input (`read_header` forgets to reset `header_len`; `read_payload` does not clear `expected` on completion) run only `wire` and `prop_wire`; if one survives there, the tester reports it as a survivor without running `daemon` or `attach_cli`. Every other mutant also runs `daemon` and `attach_cli` after the two unit targets pass them. Under that rule a binary the timeout or the limit stops counts as the mutant caught by a hang only if the same binary passes unmutated in the baseline.

## 6. Order of work and acceptance

Move first, no other edit. Then `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`, `CS_DISABLE_VERSION_CHECK=1 cs check src/wire.rs` (expected 10.00), `git status --short` shows only `src/wire.rs` and `tests/wire/frames.rs`.

## 7. Out of scope

`encode_frame`, the server frame decoder, the length limits, any new test other than the two in section 4, other findings in other files.

## 8. Pre-lock review record

Consultant (Claude): 7 findings, all absorbed: (1) the frame-length text is partly pinned (claim corrected); (2) `buf` is always empty when `expected` is `None`, so its `clear` calls and `header = [0; 4]` are dead and their mutants equivalent (stated; the redundant `expected = None` dropped); (3) no named test sends a zero-length frame, so two named tests were added (scope grows by one test file); (4) with no early return in `read_payload` the `length == 0` branch is redundant and was removed; (5) "decoder is reusable" reworded (no pending state, stream misaligned); (6) mutant list corrected, `--test daemon` added; (7) no duplication of the helpers (a near-duplicate of the length check in `client.rs` and `bridge.rs` is noted for a later spec). Lesson: list the invariants of an incremental decoder first; they show which statements and mutants are dead.

Architect miss: the first lock commit (2b6e4d7) went out with the unamended draft because the amendment script failed on a string mismatch and the commit ran anyway; caught before any assignment and fixed in the next commit.

## 9. Amendments

A1 (tester BLOCKED, architect adjudicated, 2026-12-09): three sections disagreed after the consultant review was absorbed. Section 7 excluded any new test while sections 0 and 4 require two; section 6 required `git status --short` to show only `src/wire.rs` while section 0 scopes `tests/wire/frames.rs`; section 4 named two deletions as the only ones while section 3 and the diff also remove the dead `else continue` and the old `if available == 0 { break }` guard. Fixed in place in sections 7, 6 and 4. The target shape, the two pins, the mutation plan and the acceptance commands do not change. Architect miss: absorbing review finding 3 edited sections 0 and 4 but not the other sections that state the same scope, and the gate step that greps the old wording after a review-driven change was not re-run; the tester caught it before running any check.

A2 (tester REPORT m_12194, architect adjudicated, 2026-12-09): the guarded mutation pass stopped at the fifth mutant. `read_header` without `self.header_len = 0` makes `push` loop without advancing and append empty frames until memory ran out; the `daemon` and `attach_cli` targets run it inside real daemon processes, `timeout 900` ended only cargo, the run lasted 1091 s and the guard fired at 224 MB available with 3128 MB of swap in use (the VM survived). Measured before it: the baseline of the four targets takes 193 s with 5285 MB lowest available, and mutants one to four took 95 to 98 s each, so the four-target command itself is not the cost. This almost certainly caused both earlier VM freezes. Section 5 now states how each mutant runs: an address-space limit, a process-group timeout, unit targets first, and only the unit targets for the two mutants that can loop. The mutants and what they test do not change. No independent spec review (the amendment narrows how the tester runs commands). The memory watchdog alone could not prevent this, because its sampling loop starved for about 17 minutes.
