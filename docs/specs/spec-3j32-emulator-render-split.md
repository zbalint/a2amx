# Spec 3j32: split the snapshot serializer out of `emulator.rs`

## 0. Status

DRAFT. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j32-2026-12-08`. Developer plan file: `target/scratch/3j32/plan.md`. Developer: senior (a 290-line move with visibility changes and a semgrep rule change). Owner decision (2026-12-08, direct): split `emulator.rs` and widen the semgrep exclude and the `AGENTS.md` sentence for the new file only, not for a directory.

**Scope (may be edited):** `src/emulator.rs`, new `src/emulator/render.rs`, `.semgrep/rules/terminal-types-outside-emulator.yml`, `AGENTS.md` (the three places naming `src/emulator.rs` and the `emulator` module row), `docs/architecture.md` only if it names a moved item.
**Does not touch:** any other `src/` file, any test, `CHANGELOG.md` (not user-visible), any `pub` item or signature, any behaviour.

## 1. Why

`src/emulator.rs` (872 lines, CodeScene 8.81, Low Cohesion) holds two responsibilities: the screen model and query replies (`Screen`, `Emulator`, the reply listener, damage tracking, `window_size`) and the snapshot serializer that turns cells, cursor and mode changes into escape-sequence bytes (the `public_cell`/`append_*`/SGR/`push_param` functions). The serializer is a pure function layer over cells; the core only calls it from its render methods. A probe on a scratch copy (core = lines 1-578, serializer = lines 579-872) scored 10.00 and 10.00. The owner's rule that alacritty types are named only in `src/emulator.rs` is kept in spirit by naming the new file, and only it, in the rule's exclude list.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| Lines 1-578 are the model, replies, damage tracking and `Emulator`'s render methods (`render_line_cells`, `render_line`, `last_visible_col`); line 544-578 hold `RenderLineTarget`, `has_pending_update`, `is_synthetic_cursor_damage`; `window_size` follows. Lines 579-872 start at `CELL_ATTR_FLAGS` and hold only free functions and `CellStyle`: `public_cell`, `public_color`, `is_skipped_cell`, `has_default_colors`, `is_default_blank`, `is_default_color`, `CellStyle` (+ `Default`, `from_cell`), `append_cell_glyph`, `write_sgr_params`, `append_cell_style`, `append_color_params`, `push_param`, `append_cursor`, `append_cursor_position`, `append_keypad_mode`, `append_mouse_mode`, `append_mode_changes`, `mouse_mode_number`, `append_private_mode`, `push_decimal`. | `src/emulator.rs` | read (the exact boundary is re-read at lock) |
| The core calls into the serializer through exactly these items: `public_cell`, `is_skipped_cell`, `is_default_blank`, `CellStyle` (`default`, `from_cell`, equality), `append_cell_glyph`, `append_cell_style`, `append_cursor`, `append_cursor_position`, `append_mode_changes`. The serializer does not call anything in the core except the public model types (`Cell`, `Color`, `Attrs`, `Cursor`, `Modes`, `MouseMode`) and alacritty items it imports itself. | grep over both ranges | read (name counts per range) |
| Semgrep rule `terminal-types-outside-emulator` has `paths.exclude: ["src/emulator.rs"]` and a regex on `alacritty_terminal` (not `::tty`); its fixture `.semgrep/tests/terminal-types-outside-emulator.rs` has `ruleid:` and `ok:` samples and tests the pattern, not the path. | rule and fixture | read |
| `AGENTS.md` names `src/emulator.rs` at the Rust conventions line (terminal-emulation types) and in the Semgrep paragraph (`tty` imports), and the module table row `emulator`. | `AGENTS.md:50,123,192` | read |
| Tests of the emulator are `tests/emulator_render.rs` and `tests/emulator_roundtrip.rs` plus `src/` unit tests elsewhere through the public `Emulator`/`Screen` API; none names a moved private item. | grep | read |

The architect re-checks every row at lock time and repeats the cs probe on the final file split.

## 3. Target shape

`src/emulator.rs` keeps everything outside the serializer and gains `mod render;` plus the `use render::{...}` of the nine items the core calls (module doc: one sentence naming `render` as the serializer). `src/emulator/render.rs` holds the moved items, in their current order, with a module doc ("Snapshot serializer: turns cells, the cursor and mode changes into escape-sequence bytes; names alacritty's cell and colour types, which the semgrep rule allows here by name"), and its own `use` lines for what the moved code names (`alacritty_terminal::term::cell::{Cell as AlacrittyCell, Flags}`, `vte::ansi::{Color as AlacrittyColor, NamedColor}`, the parent's public model types through `super::`). Visibility: the nine items the core calls become `pub(super)` (a parent calling a child's private item needs it); every other moved item stays private; `CellStyle`'s fields stay private (the core only compares and passes the value). No other visibility change, no `pub`, no behaviour change, no reordering inside the moved block, no edit to a moved function body.

`.semgrep/rules/terminal-types-outside-emulator.yml`: `exclude: ["src/emulator.rs", "src/emulator/render.rs"]`; the message names both files. The fixture is unchanged (it tests the pattern). `AGENTS.md`: the conventions line and the Semgrep paragraph name `src/emulator.rs` and `src/emulator/render.rs`; the `emulator` module row says it holds the screen model and query replies and that `emulator/render.rs` holds the snapshot serializer (the alacritty users).

Order of work: move first (no behaviour edit), then the semgrep rule and `AGENTS.md`, in the same change; the semgrep run in acceptance must pass with the new exclude and fail if the new file is dropped from it.

## 4. Pins and differential

No new test: `tests/emulator_render.rs` and `tests/emulator_roundtrip.rs` pin the serializer through the public API. Differential (tester): the right-stripped line multiset of `src/emulator.rs` before equals the union of the new `src/emulator.rs` and `src/emulator/render.rs` except the added `mod`, `use`, module-doc lines and the nine `pub(super)` qualifiers; per-item comparison of every moved function body.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j32-tester/` with its OWN `CARGO_TARGET_DIR` (a shared one can leave a mutant's binary behind), bounded runs per AGENTS.md; `src/emulator/render.rs` never re-execs the binary (isolated). Mutants in the serializer, each run with `cargo test --test emulator_render --test emulator_roundtrip`: a flag-to-attribute bit in `CELL_ATTR_FLAGS`; `mouse_mode_number` one arm; `append_private_mode` set/reset swapped; `push_decimal` off by one; `append_cursor_position` row/column origin; `is_default_blank` condition inverted; `append_color_params` background/foreground switch; `write_sgr_params` separator. Name each survivor and classify it (equivalent, unobservable, no seam, gap); record gaps in `docs/verification-debt.md` at acceptance. A survivor on a message-delivery path needs the owner's approval to stay open (the serializer redraws the human's terminal, it is not delivery).

## 6. Order of work and acceptance

1. Baseline: `cargo test --test emulator_render --test emulator_roundtrip` and `cargo test --lib`.
2. The move, the rule, `AGENTS.md`.
3. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`.
4. `semgrep` with the repo's rules (as `scripts/prepush-fast.sh` runs it) is clean; with the new file removed from the exclude the rule reports it (show once, restore).
5. `CS_DISABLE_VERSION_CHECK=1 cs check src/emulator.rs src/emulator/render.rs`: no finding in either.
6. `git status --short` shows only the scoped files; scratch deleted.

## 7. Out of scope

Any change to the serializer or the model, moving `window_size` or the damage helpers, the other `src/` files that name emulator types through the public API, a directory-wide exclude.
