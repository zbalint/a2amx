# Spec 3j28: `codex.rs` splits into rpc and launch submodules

## 0. Status

DRAFT (awaiting consultant review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j28-2026-12-08`. Developer plan file: `target/scratch/3j28/plan.md`. Developer: senior.

**Scope (may be edited):** `src/codex.rs` (items removed, two `mod` lines added), new `src/codex/rpc.rs` and `src/codex/launch.rs`, the `codex` row of `AGENTS.md`.
**Does not touch:** any test file, any caller, any signature of a `pub` or `pub(crate)` item, any message text, `Cargo.toml`, `CHANGELOG.md`. Every moved item keeps its name, body and comments; only the visibility changes of section 3 are allowed.
Test seams: `tests/codex/*` and `tests/codex_exe.rs`, plus the external callers of `codex::{Link, AppServerLaunch, NO_AUTHORIZE_ENV, ROLE_ENV, executable_error, run, server_config, session_dir, start, wire_argv}`.

## 1. Why

Owner goal (standing): the best design, zero CodeScene findings only as a consequence. `src/codex.rs` (803 lines, 8.67) is flagged Low Cohesion and Bumpy Road Ahead (bumps = 2) at line 284. It holds three jobs a reader looks for by name: the JSON-RPC client over a WebSocket on a Unix socket (`Rpc`, `CallError`, frame reading and writing, the pinned socket open), starting and confining the private app-server (executable check, config, argv, spawn, readiness, socket directory), and the link and poller that follow the session's thread (`Link`, `Observed`, `Poller`, `run`). The first two share almost nothing with the third.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `codex.rs` has 803 lines. Groups by line: constants 21-34; `Endpoint` 36-48, `session_dir` 50, `socket_dir` 54, `guest_socket` 58; `CallError` 67-83, `Rpc` 86, `pinned_socket` 92, `impl Rpc` 137-331; `LinkState`, `Awaiting`, `Link` 333-410; launch 411-613 (`executable_error`, `server_config`, `wire_argv`, `AppServerLaunch`, `start`, `spawn_unconfined`, `spawn_confined`, `wait_until_ready`, `reset_socket_dir`); poller 614-803 (`Observed`, `observe`, `find_message`, `Poller`, `run`). | `src/codex.rs` | read |
| A scan of the three groups (every top-level item) finds these cross-group uses: `CALL_TIMEOUT`, `MAX_FRAME`, `WS_KEY`, `WS_MASK` (core constants used only by the rpc group, at lines 146, 166, 228, 306, 315, 173, 260, 265); `CallError` and `Rpc` (rpc, used by core and launch); `Endpoint` (used by core, rpc, launch); `Link` (core, used by launch through `Link::started`); `guest_socket` (used only at line 533, launch); `session_dir` and `socket_dir` (used by launch only inside this file, and `codex::session_dir` externally); `start` (launch, called by core's module-level code). | python scan plus grep | probed |
| `guest_url` (line 42, a private method of `Endpoint`) is used at line 460 (`wire_argv`, launch). | grep | read |
| The architect's cs probe (copies in scratch, nothing in the tree) scores the core 10.00, `launch.rs` 10.00 and `rpc.rs` 9.84; `rpc.rs` keeps Bumpy Road Ahead (bumps = 2) in `receive` (the WebSocket frame reader). | cs probe | probed |
| A child module reads its parent's private items; a sibling reads only what is `pub(super)`. | Rust privacy | recalled, confirmed by the compile |

The architect re-checks every row at lock time.

## 3. Target shape

`src/codex.rs` keeps, in order: the module docs, its `use` lines still needed, the two `pub const` markers, `POLL`, `RECEIPT_GIVE_UP` (with its `shortcut:` comment), `ITEMS_PAGE`, `Endpoint` with its impl, `session_dir`, `socket_dir`, `LinkState`, `Awaiting`, `Link` with its impl, `Observed`, `observe`, `find_message`, `Poller` with its impl, `run`. After the constants it declares `mod launch; mod rpc;` and the re-exports that keep every current path: `pub(crate) use launch::{AppServerLaunch, server_config, start, wire_argv}; pub use launch::executable_error; pub(crate) use rpc::{CallError, Rpc};` (the compiler decides which of these the callers need; a re-export no caller needs is not added, and none is `pub` where it was `pub(crate)` before).
`src/codex/rpc.rs` (doc: the JSON-RPC client over the app-server's WebSocket): `CALL_TIMEOUT`, `MAX_FRAME`, `WS_KEY` (with its doc comment), `WS_MASK` (with its `shortcut:` comment), `CallError` with its impls, `Rpc`, `pinned_socket`, `impl Rpc`.
`src/codex/launch.rs` (doc: starting, wiring and confining the private app-server): `guest_socket`, `executable_error`, `server_config`, `wire_argv`, `AppServerLaunch`, `start`, `spawn_unconfined`, `spawn_confined`, `wait_until_ready`, `reset_socket_dir`.
Visibility changes allowed, each only where the compiler requires it and each `pub(super)`: `Endpoint::guest_url`, the `Rpc` and `CallError` fields or methods that core or launch use and that are private today, `Link::started` and other private `Link` items launch uses (a child already reads its parent's private items, so none of these is expected for launch), and the moved private functions the core calls. The developer lists every change in the report; any `pub` or `pub(crate)` addition is a BLOCKED, not a decision. No new type, parameter object, wrapper or rename. Module docs carry no intra-doc links to the private modules. `AGENTS.md`: the `codex` row names `codex/rpc.rs` and `codex/launch.rs`.

## 4. Pins

None added: the moved code is covered through `tests/codex/*` and the callers. The tester proves nothing else changed mechanically (section 5).

## 5. Mutation plan (tester)

A move: a differential check plus mutants. (1) Per-item differential of `git show HEAD:src/codex.rs` against the three files (attributes, doc and plain comments, bodies, inner items) with a right-stripped exact match, the only differences being `use`, `mod`, re-export lines and the section 3 visibility changes (list each). (2) Public-path check: `codex::*` items before and after identical; a throwaway probe names each. (3) Mutants in a scratch snapshot (`target/scratch/3j28-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, AGENTS.md bounded-run rules: `ulimit -u` current+300, `timeout`, stop if `pgrep -c -x a2amx` passes start+40; mark each mutant isolated or not; no mutant touches a path that re-executes the binary): drop a re-export (the build fails); one body per child: the `MAX_FRAME` bound check in `receive`, the `WS_MASK` use in `write_frame`, `wait_until_ready` or `reset_socket_dir` in launch, one `Poller` step; kill them with filtered tests from `tests/codex/*` (these start daemons: filter by name). A mutant no test kills is a gap for `docs/verification-debt.md` with the file. (4) `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps` clean.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test codex --test codex_exe` and `cargo test --lib`, then the move.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/codex.rs src/codex/rpc.rs src/codex/launch.rs`: `codex.rs` and `launch.rs` no finding; `rpc.rs` only Bumpy Road Ahead in `receive`; nothing new.
4. `git status --short` shows only the three source files and `AGENTS.md`; scratch deleted.

## 7. Out of scope

The `receive` Bumpy Road (a design question for its own spec: it is a frame parser; splitting only to clear the finding is not done here), `Endpoint` moving, the `crate::confine` interplay, any test file, any message text, `docs/architecture.md` (names no file of this module; the architect confirms).
