# Spec 3j32: split the escape-sequence encoding out of `emulator.rs`

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record, section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j32-2026-12-08`. Developer plan file: `target/scratch/3j32/plan.md`. Developer: senior (a 256-line move with visibility changes and a semgrep rule change). Owner decision (2026-12-08, direct): split `emulator.rs` and widen the semgrep exclude and the `AGENTS.md` sentence for the new file only, not for a directory.

**Scope (may be edited):** `src/emulator.rs`, new `src/emulator/encode.rs`, `.semgrep/rules/terminal-types-outside-emulator.yml`, `AGENTS.md` (the three places naming `src/emulator.rs` and the `emulator` module row), `docs/architecture.md` is not edited (it names no moved item).
**Does not touch:** any other `src/` file, any test, `CHANGELOG.md` (not user-visible), any `pub` item or signature, any behaviour.

## 1. Why

`src/emulator.rs` (872 lines, CodeScene 8.81, Low Cohesion) holds two responsibilities: the screen model (`Screen`, `Emulator`, the reply listener, damage tracking, the render methods that walk the grid, and the translation of alacritty cells and colors into the public model: `CELL_ATTR_FLAGS`, `public_cell`, `public_color`) and the encoding layer that turns a cell, the cursor and mode changes into escape-sequence bytes (the SGR, color, cursor, keypad, mouse and private-mode functions and the cell predicates they depend on). The encoding layer is a leaf of pure functions the core calls from its render methods. The consultant's review rejected a pure line cut at 579 because it would have put the model translation (`public_cell`, `public_color`) in a file named for serialization; the cut is therefore at `is_skipped_cell` (line 617). A probe on a scratch copy (core = lines 1-616, encoding = lines 617-872) scored 10.00 and 10.00. The owner's rule that alacritty types are named only in `src/emulator.rs` is kept in spirit by naming the one new file, and only it, in the rule's exclude list.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| Lines 617-872 are exactly: `is_skipped_cell`, `has_default_colors`, `is_default_blank`, `is_default_color`, `CellStyle` (+ `Default`, `from_cell`), `append_cell_glyph`, the const `STYLE_SGR_PARAMS`, `write_sgr_params`, `append_cell_style`, `append_color_params`, `push_param`, `append_cursor`, `append_cursor_position`, `append_keypad_mode`, `append_mouse_mode`, `append_mode_changes`, `mouse_mode_number`, `append_private_mode`, `push_decimal`. Lines 1-616 keep `CELL_ATTR_FLAGS`, `public_cell`, `public_color`, `window_size`, `RenderLineTarget`, the damage helpers and every `Emulator` method. The list is checked by the line-multiset differential (section 4), not by itself. | `src/emulator.rs` | read |
| The core calls into the encoding range through exactly these items: `is_skipped_cell` (488, 501), `is_default_blank` (488), `CellStyle` (`default` 498, `from_cell` 510 and `!=` 511), `append_cell_glyph` (515), `append_cell_style` (512), `append_cursor` (337, 479), `append_cursor_position` (473, 508, 526), `append_mode_changes` (338, 480). `CellStyle::from_cell` is an inherent private method. None of `public_color`, `public_cell`, `CELL_ATTR_FLAGS` or `Attrs` is named in 617-872; the moved code reads `Cursor`, `Modes`, `MouseMode` and `Color` only through their `pub` definitions in the parent. `CellStyle`'s fields are read only inside the moved code. | grep over both ranges (consultant and architect) | read |
| `vte` is not a crate dependency: the parent's `use alacritty_terminal::{event, grid, index, term, vte};` makes `vte` a name; the moved code names `AlacrittyColor` and `NamedColor` (parent line 11) and `AlacrittyCell`, `Flags` (parent line 10). The core keeps using all four (`public_color`, `Flags` in the render loop and tests of cell flags). | `Cargo.toml:11`, `src/emulator.rs:10-12` | read |
| Semgrep: `prepush-fast.sh:25-26` runs the rules from the repo root over `src`; the rule `terminal-types-outside-emulator` has `paths.exclude: ["src/emulator.rs"]`, so the same root-relative form `src/emulator/encode.rs` matches the new file. Only `AGENTS.md:50`, `AGENTS.md:123` (and the historical `docs/backlog.md:206`) name `src/emulator.rs`; the fixture tests the pattern, not the path. | rule, script, grep | read |
| Tests of the encoding pin exact bytes through the public API: `tests/emulator_render.rs` (SGR, 8/256/true color, private modes, keypad, row origin) and `tests/emulator_roundtrip.rs`. | grep | read |

The architect re-checks every row at lock time and repeats the cs probe.

## 3. Target shape

`src/emulator.rs` keeps lines 1-616 and gains `mod encode;` and `use encode::{...}` of the eight items the core calls (`is_skipped_cell`, `is_default_blank`, `CellStyle`, `append_cell_glyph`, `append_cell_style`, `append_cursor`, `append_cursor_position`, `append_mode_changes`); its module doc gains one sentence: ``Escape-sequence encoding lives in the `encode` submodule.`` (a plain code span, never an intra-doc link: `encode` is private and a link fails `-D warnings` through `rustdoc::private_intra_doc_links`). `src/emulator/encode.rs` holds the moved lines 617-872 in their current order with the module doc "Encodes cells, the cursor and mode changes as escape-sequence bytes for the snapshot serializer. Names alacritty's cell and color types, which the semgrep rule allows in this file by name." (American spelling) and its own `use` lines: `use alacritty_terminal::term::cell::{Cell as AlacrittyCell, Flags};`, `use alacritty_terminal::vte::ansi::{Color as AlacrittyColor, NamedColor};` (the same text as parent lines 10-11, so those two lines appear in both files) and the parent's public types through `super::{Cursor, Modes, MouseMode}` as the moved code needs them. Visibility: the eight items the core calls become `pub(super)`, and so does `CellStyle::from_cell` (nine qualifiers; `Default` and `!=` are trait impls and need none); `CellStyle`'s fields and every other moved item stay private. No `pub`, no behaviour change, no reordering, no edit to a moved function body. The parent keeps `vte` in its import line only if it still names it; otherwise the unused name is dropped (clippy decides).

`.semgrep/rules/terminal-types-outside-emulator.yml`: `exclude: ["src/emulator.rs", "src/emulator/encode.rs"]`; the message names both files. The fixture is unchanged. `AGENTS.md`: the conventions line (50) and the Semgrep paragraph (123) name `src/emulator.rs` and `src/emulator/encode.rs`; the `emulator` module row says the module holds the screen model and query replies and that `emulator/encode.rs` holds the escape-sequence encoding (the second alacritty user). `docs/architecture.md` names no moved item and is not edited.

Order of work: move first (no behaviour edit), then the semgrep rule and `AGENTS.md`, in the same change; the semgrep run in acceptance must pass with the new exclude and report the file without it.

## 4. Pins and differential

No new test: `tests/emulator_render.rs` and `tests/emulator_roundtrip.rs` pin the serializer through the public API. Differential (tester): the right-stripped line multiset of `src/emulator.rs` before equals the union of the new `src/emulator.rs` and `src/emulator/encode.rs` except the added `mod`, `use` and module-doc lines (lines 10 and 11 of the old file appear in both files) and the nine `pub(super)` qualifiers; per-item comparison of every moved function body.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j32-tester/` with its OWN `CARGO_TARGET_DIR` (a shared one can leave a mutant's binary behind), bounded runs per AGENTS.md; `src/emulator/encode.rs` never re-execs the binary (isolated). Mutants in the encoding file, each run with `cargo test --test emulator_render --test emulator_roundtrip`: one flag-to-parameter pair in `STYLE_SGR_PARAMS`; the `CellStyle::from_cell` attribute mask (drop `STRIKEOUT`); `mouse_mode_number` the Drag or Motion arm (the `Off` arm is equivalent: every caller guards `!= MouseMode::Off`); `append_private_mode` set/reset swapped; `push_decimal` off by one; `append_cursor_position` row/column origin; `is_default_blank` condition inverted; `append_color_params` background/foreground switch; `write_sgr_params` separator. The `push_param` bound is unobservable (at most 17 of 20 parameters): not planned as a kill. Name each survivor and classify it (equivalent, unobservable, no seam, gap); record gaps in `docs/verification-debt.md` at acceptance. A survivor on a message-delivery path needs the owner's approval to stay open (the serializer redraws the human's terminal, it is not delivery).

## 6. Order of work and acceptance

1. Baseline: `cargo test --test emulator_render --test emulator_roundtrip` and `cargo test --lib`.
2. The move, the rule, `AGENTS.md`.
3. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`.
4. `semgrep` with the repo's rules (as `scripts/prepush-fast.sh` runs it) is clean; with the new file removed from the exclude the rule reports it (show once, restore).
5. `CS_DISABLE_VERSION_CHECK=1 cs check src/emulator.rs src/emulator/encode.rs`: no finding in either.
6. `git status --short` shows only the scoped files; scratch deleted.

## 7. Out of scope

Any change to the serializer or the model, moving `window_size` or the damage helpers, the other `src/` files that name emulator types through the public API, a directory-wide exclude.

## 8. Pre-lock review record

Consultant (Claude, pre-lock): 9 findings, all absorbed: (1) ten qualifiers needed because `CellStyle::from_cell` is an inherent private method (E0624), now nine with the eight call items; (2) `STYLE_SGR_PARAMS` missing from the item list; (3) `vte` is not a dependency, the child imports `alacritty_terminal::vte::ansi`; (4) design: a cut at line 579 mixed model translation with encoding; the cut moved to `is_skipped_cell` and the child is named `encode` (cs probe 10.00 / 10.00, architect decision, tag engineering); (5) rustdoc plain code span and "color" spelling; (6) boundary and call edges confirmed; (7) semgrep path form confirmed, only AGENTS.md names the file; (8) mutation plan: `Off` arm equivalent, `push_param` bound unobservable, `from_cell` mask added; (9) `docs/architecture.md` untouched.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed, pre-lock only); developer (senior, agy) Gemini 4 Hydrogen Medium as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The line cut at 579 put the model translation (`public_cell`, `public_color`, `CELL_ATTR_FLAGS`) in a file named for serialization; ten qualifiers needed (`CellStyle::from_cell` is a private inherent method); `STYLE_SGR_PARAMS` missing from the item list; `vte` is not a dependency path; rustdoc private link and spelling; `Off` arm and `push_param` bound are not kills | cut moved to `is_skipped_cell`, child named `encode`, spec rewritten and re-probed (cs 10.00 / 10.00) | engineering |
| Tester pass | tester | The spec's differential exception omitted the rustfmt reflow of the `append_mode_changes` signature (the `pub(super)` qualifier pushes it past 100 columns); body identical | recorded here; no code change (reverting it breaks `cargo fmt --check`) | engineering |

Tester pass: ten mutants over the encoding file (SGR table, attribute mask, mouse arms, private-mode swap, decimal digit, cursor origin, blank predicate, color 38/48, separator), all killed, none surviving. Semgrep: clean with the new exclude, two findings without it, a neighbour file under `src/emulator/` still flagged (the exclude is file-specific), fixtures 4/4. Architect: suite 1986 passed, 3 ignored; clippy, fmt and `-D warnings` rustdoc clean; cs `emulator.rs` 8.81 to 10.00 and `encode.rs` 10.00.
