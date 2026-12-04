# Spec 3iv: name the steps of `parse_prefix` and `PrefixMachine::feed_inner`

## 0. Status

LOCKED after consultant review m_10667 (applied: the `{key}` placeholder, the paste-marker rule and its pins, the introduced finding, the relaxed score gate, wording; no rule of the target shape changed). Context `a2amx-3iv-prefix-split`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop` (origin/develop at 4155a6f, CI success, Sonar develop gate OK).

Scope (may edit): `src/prefix.rs` (`parse_prefix`, `feed_inner` and the new private items of section 2); `tests/prefix.rs` and `tests/prop_prefix.rs` only to add a named pin of section 3 (no existing assertion changes); `docs/verification-debt.md` only by the architect.
Does not touch: `format_prefix`, `advance_paste_marker`, `flush_forward`, `feed`, `feed_until_command`, `PasteState`, the public items (`Command`, `Action`, `PrefixMachine::new`, `parse_prefix`, `format_prefix`), `src/cli.rs`, `src/attach/model.rs`, `src/config/client_file.rs`, every other test.

## 1. Why

`cs check src/prefix.rs` scores 8.59 with five findings: Overall Code Complexity, and in `parse_prefix` (line 34: Complex Method cc 11, Bumpy Road 2 bumps) and `feed_inner` (line 135: Complex Method cc 9, Bumpy Road 3 bumps). `parse_prefix` mixes four jobs in one nest (the `c-space` shortcut, the letter range with its reserved-letter table, the punctuation controls, the named rejections). `feed_inner` mixes batching (coalescing forwarded bytes, flush, stop on the first command) with classifying one byte (inside a paste, pending prefix, doubled prefix, command table). A reader cannot see the byte rules for the batching.

Rejected: a table-driven `parse_prefix` over a `const` array of `(name, byte)` (the letters are a range and the rejection texts differ per key, so the table would carry the texts and the behavior would read worse); making `PasteState` a trait (two states, one caller); splitting the file (218 lines, one responsibility).

## 2. Target shape

Behavior, every error text and every byte of output stay the same.

- `parse_prefix(spec: &str) -> Result<u8>`: same signature. Body, in order: lowercase, the `c-space` shortcut, `strip_prefix("c-")` with the existing expected-form error, the `[` (ESC) rejection, then `if let &[byte @ b'a'..=b'z'] = key.as_bytes()` which rejects `reserved_letter(byte)` (the message names the key with `{key}`, the one-letter lowercase `&str` already in hand, as the old text did through `key_char`; never format the `u8`; message `invalid prefix {spec:?}: C-{key} is {reason}, which is reserved and not accepted`) or returns `byte & 0x1f`; then the punctuation controls by the same slice pattern, `if let &[byte @ (b'\\' | b']' | b'^' | b'_')]`, returning `byte & 0x1f` (Ctrl clears bits 5 and 6: 0x5c to 0x1c ... 0x5f to 0x1f; amendment 1, replacing the position lookup of the first draft); the letter branch returns `byte & 0x1f` too (`a` 0x61 to 1), so both branches state one rule; then the `@` and `?` rejection and the final unsupported-key error, unchanged.
- `fn reserved_letter(byte: u8) -> Option<&'static str>` (engineering: names the table of letters that collide with Tab, LF and CR): `i` Tab, `j` LF, `m` CR, else `None`.
- `fn command_for(byte: u8) -> Option<Command>` (engineering: the one table of command keys, pure and nameable): the existing nine arms moved out of `feed_inner` unchanged.
- `enum Step { Forward, Swallow, Command(Command) }` (private, with a doc comment): what one input byte does.
- `PrefixMachine::step(&mut self, byte: u8) -> Step`: classifies one byte and advances the state. Inside a paste: `advance_paste_marker(byte, PASTE_END)`, `Forward`. Outside, no pending prefix: the prefix byte sets `pending_prefix` and is `Swallow`; any other byte is `advance_paste_marker(byte, PASTE_START)` and `Forward`. Outside, pending prefix: clear it; the prefix byte again is `advance_paste_marker(byte, PASTE_START)` and `Forward`; otherwise `command_for(byte)` is `Command(c)`, or `Swallow` for an unknown key.
- `feed_inner` keeps its signature. Body: the loop over `input.iter().enumerate()` matching `self.step(byte)`: `Forward` pushes the byte, `Swallow` does nothing, `Command(c)` flushes the forwarded bytes, pushes `Action::Command(c)` and returns `(index + 1, actions)` when `stop_on_command`; after the loop it flushes and returns `(input.len(), actions)`.

Probe (text only, `cs check` without compiling): the file scores 9.68 and introduces one finding that the base does not have, Primitive Obsession at file level (the new `u8` parameters of `reserved_letter`, `command_for` and `step` in a byte-level state machine); it is recorded as introduced and accepted, no wrapper type is added to clear it. Net: five findings cleared, one introduced (expected whole-tree count 774 to 770). The probe is `target/scratch/3iv-probe/prefix.rs` (removed after lock); it was not compiled.

## 3. Pins

The behavior is already pinned through the public interface by `tests/prefix.rs` (16 tests: the accepted set, rejections with named reasons, each command, split reads, paste protection, `feed_until_command`) and `tests/prop_prefix.rs` (chunking, paste, command table). The rule the machine keeps: the paste-marker tracker advances on exactly the forwarded bytes, so it tracks what the session receives; a doubled prefix resets a partial marker (the prefix byte is never a marker byte), and the dropped bytes (the swallowed prefix, an unknown key) leave it unchanged.

Characterization pins to write first (green on the base). Required, named by the consultant, with prefix `0x02` (`P`): (a) `ESC [ 2 P P 0 0 ~ P d` gives `[Forward(ESC [ 2 P 0 0 ~), Command(Detach)]` (kills a doubled-prefix branch that skips `advance_paste_marker`: `00~` would then complete the marker and `P d` would be forwarded); (b) `ESC [ 2 P x 0 0 ~ P d` gives `[Forward(ESC [ 2 0 0 ~ P d)]` (the session really received `ESC[200~`; kills a swallow that advances or resets the marker). Both are named tests in `tests/prefix.rs`. Two more for the error texts the existing tests check only with `is_err` or `contains`: the whole message for `C-i`, `C-j`, `C-m` is exact (`invalid prefix "C-i": C-i is Tab, which is reserved and not accepted`), and `C-@`, `C-?` and an unsupported key such as `C-1` give their exact texts (kills the removed `@`/`?` branch and `{spec:?}` turned into `{spec}`). Other candidates the developer may check: the exact error text for `C-i`, `C-j`, `C-m` (`rejects_non_prefix_controls_with_named_reasons`), `C-@` and `C-?`, the unsupported-key text, `0x1c..0x1f` mapping, a doubled prefix inside no paste (forwarded once and advances the paste start marker), a doubled prefix forming a paste start across the boundary, a command byte inside a paste.

No seam / not pinned: none expected.

Mutation plan (tester, scratch snapshot, every mutant under a timeout): `reserved_letter` drops a letter or changes a reason; the letter offset (`byte - b'a' + 1`) off by one; punctuation offset base changed or order swapped (`]` and `\\`); the `[` rejection removed; `@`/`?` branch removed; `step` skips `advance_paste_marker` in each of the three places; swallows the prefix byte inside a paste; forwards the prefix instead of swallowing; clears `pending_prefix` late (after the command lookup); unknown key forwards instead of swallowing; `Command(c)` does not flush the forwarded bytes first; `stop_on_command` ignored or returns `index` instead of `index + 1`; the final flush removed. The tester also asks what the spec does not say (a prefix byte equal to a command key cannot happen: command keys are printable and prefixes are `0x00`-`0x1f`; a prefix of `[` is rejected).

## 4. Out of scope

`format_prefix` (its range match is a separate public table), a `Prefix` newtype, any behavior or text change, the Primitive Obsession finding.

## 5. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass (judge: the architect's fresh run; tester's final checks).
- `CS_DISABLE_VERSION_CHECK=1 cs check src/prefix.rs`: no Complex Method or Bumpy Road finding in `parse_prefix` or `feed_inner`; the score is reported and not more than 0.2 below the probe's 9.68; the section 2 shape is the contract, the number is not (judge: the architect).
- Whole-tree `warn:` count: clean `HEAD` baseline minus the findings cleared (the architect measures both on a clean `git archive` copy; expected 774 to 770).
- Every user-visible message literal of `parse_prefix` unchanged after normalizing placeholder names (`{name}` to `{}`): the architect diffs the message sets. Recognition literals (`"Tab"`, `"LF"`, `"CR"` moved into `reserved_letter`; `"\\"`, `"]"`, `"^"`, `"_"` replaced by the byte pattern of amendment 1) are excluded; amendment 2.
- `rg -n "unreachable!" src/prefix.rs` has no match.
- Surviving mutants named and classified in the tester's report; no-seam and gap rows go to `docs/verification-debt.md`.
- `git status` shows only the scoped files.

## 6. Claims

| Claim | Where | How |
| --- | --- | --- |
| `parse_prefix` has callers in `src/cli.rs` and `src/config/client_file.rs` only; `PrefixMachine` only in `src/attach/model.rs` | `rg -n "parse_prefix\|PrefixMachine\|format_prefix" src tests` | probed |
| the code is pinned by `tests/prefix.rs` (16 tests) and `tests/prop_prefix.rs` | `rg -n "^fn " tests/prefix.rs` | probed |
| the current score is 8.59 with the five findings of section 1 | `cs check src/prefix.rs` | probed |
| the probe scores 9.68 with one Primitive Obsession finding | `cs check target/scratch/3iv-probe/prefix.rs` | probed |
| `feed_inner` pushes a byte then advances the marker; the new `step` advances then returns `Forward`, the order is not observable (the marker state does not read `forwarded`) | `src/prefix.rs:141-177` | read |

## 7. Amendment 1 (after the consultant design read)

The design read found the position lookup of the first draft (`0x1c + position as u8` over an ordered array) not clearer than the old `match`: the array order had to match 0x1c to 0x1f and the cast needed an argument. Section 2 now states the real control-key rule (`byte & 0x1f`) for both branches. Also: a doc comment on `Step`, and an uppercase pin (`C-M` gives `C-m is CR`) in `reserved_letter_rejections_have_exact_messages`. Architect-made after the tester pass (tiny change; the tester re-confirms on the final snapshot). Mutants for it: the punctuation mask `0x1e` and the letter mask `0x0f` (killed by `parses_the_complete_accepted_prefix_set` and, for the letter mask, also by the formatting round trip).

## 8. Amendment 2 (after the tester's BLOCKED on the re-confirm)

The tester found that the literal acceptance of section 5 (every string literal of `parse_prefix` unchanged) contradicted section 2 and amendment 1, which move or replace the recognition literals. Section 5 now covers user-visible message literals only. Section 2 also still said the letter branch returns `byte - b'a' + 1`; it now says `byte & 0x1f`, as amendment 1 intended. No code change; behavior and every message text are unchanged. Architect miss: amendment 1 did not re-read the acceptance section against its change. The test `a_spec_without_the_control_notation_names_the_expected_forms` (exact expected-form text, previously pinned only with `is_err`) was added by the developer within section 3's error-text intent; accepted, and it kills the expected-form mutant that survived as a gap in the first pass.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (design read m_10681 and pre-lock review m_10667; model not confirmed); developer (senior) Gemini via agy (planning and working models not reported); tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 BLOCKED (acceptance literal vs section 2) and 2 amendments.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the `{key}` placeholder, the paste-marker rule and its pins, the introduced finding and the score gate were missing or wrong | applied before lock |
| tester pass 1 | tester | 3 survivors (letter-arithmetic, clear-late and inside/pending order) and the expected-form text gap | the three are equivalent; the gap closed by the exact-text pin |
| architect review | consultant (design read) | punctuation keys by `0x1c + position` over an ordered array read worse than the old `match`; `Step` lacked a doc comment; no uppercase pin | amendment 1: `byte & 0x1f` by slice pattern for both branches, doc comment, `C-M` pin (engineering) |
| re-confirm | tester | acceptance of section 5 (every string literal of `parse_prefix` unchanged) contradicted section 2; section 2 still named `byte - b'a' + 1` | amendment 2: acceptance scoped to user-visible message literals; stale sentence removed. Architect miss: amendment 1 did not re-read the acceptance section |
| architect review | architect | the tester reported a 21st test not named in amendment 1 | accepted as within section 3 (error text pin) |

Tester re-confirm on the final snapshot: 22 mutants, 18 killed, 4 equivalent (letter `byte - b'a' + 1`, punctuation `byte - 0x40`, clear `pending_prefix` late, inside/pending order), no gap or no-seam entry. Architect fresh checks: fmt, clippy, `cargo test` (1656 passed, 66 suites), 3 own mutants killed (drop `\\` from the punctuation pattern, `"Tab"` to `"TAB"`, `j` to `k`), whole-tree cs warn count 768 (HEAD 770, `tests/prefix.rs` drops 2 duplication warns), `src/prefix.rs` 8.59 to 9.68 with the one recorded Primitive Obsession finding. Changes tagged `engineering`; the Primitive Obsession finding is accepted as a false positive for a byte-level state machine.
