# Spec 3j28: `codex.rs` splits into rpc and launch submodules

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j28-2026-12-08`. Developer plan file: `target/scratch/3j28/plan.md`. Developer: senior.

**Scope (may be edited):** `src/codex.rs` (items removed, two `mod` lines added), new `src/codex/rpc.rs` and `src/codex/launch.rs`, the `codex` row of `AGENTS.md`.
**Does not touch:** any test file, any caller, any signature of a `pub` or `pub(crate)` item, any message text, `Cargo.toml`, `CHANGELOG.md`. Every moved item keeps its name, body and comments; only the visibility changes of section 3 are allowed.
Test seams: `tests/codex/*` and `tests/codex_exe.rs`, plus the external callers of `codex::{Link, AppServerLaunch, NO_AUTHORIZE_ENV, ROLE_ENV, executable_error, run, server_config, session_dir, start, wire_argv}`.

## 1. Why

Owner goal (standing): the best design, zero CodeScene findings only as a consequence. `src/codex.rs` (803 lines, 8.67) is flagged Low Cohesion and Bumpy Road Ahead (bumps = 2) at line 284. It holds three jobs a reader looks for by name: the JSON-RPC client over a WebSocket on a Unix socket (`Rpc`, `CallError`, frame reading and writing, the pinned socket open), starting and confining the private app-server (executable check, config, argv, spawn, readiness, socket directory), and the link and poller that follow the session's thread (`Link`, `Observed`, `Poller`, `run`). The first two share almost nothing with the third.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `codex.rs` has 803 lines. Groups by line: constants 21-34; `Endpoint` 36-48, `session_dir` 50, `socket_dir` 54, `guest_socket` 58; `CallError` 67-83, `Rpc` 86, `pinned_socket` 92, `impl Rpc` 137-331; `LinkState`, `Awaiting`, `Link` 333-410; launch 411-613 (`executable_error`, `server_config`, `wire_argv`, `AppServerLaunch`, `start`, `spawn_unconfined`, `spawn_confined`, `wait_until_ready`, `reset_socket_dir`); poller 614-803 (`Observed`, `observe`, `find_message`, `Poller`, `run`). | `src/codex.rs` | read |
| A scan of the three groups (every top-level item) finds these cross-group uses: `CALL_TIMEOUT`, `MAX_FRAME`, `WS_KEY`, `WS_MASK` (core constants used only by the rpc group, at lines 146, 166, 228, 306, 315, 173, 260, 265); `CallError` and `Rpc` (rpc, used by core and launch); `Endpoint` (used by core, rpc, launch); `Link` (core, used by launch through `Link::started`); `guest_socket` (used only at line 533, launch); `session_dir` and `socket_dir` (used by launch only inside this file, and `codex::session_dir` externally); `start` (launch, called only by `src/daemon/launch.rs:360`; core calls nothing in launch). The direction is launch to core (`Endpoint`, `Link::started`, `session_dir`, `socket_dir`, `guest_url`), launch to rpc (`Rpc::connect_endpoint`), core to rpc (`connect_endpoint`, `call`, `CallError`). | python scan plus grep | probed |
| `guest_url` (line 42, a private method of `Endpoint`) is used at line 460 (`wire_argv`, launch). | grep | read |
| The architect's cs probe (copies in scratch, nothing in the tree) scores the core 10.00, `launch.rs` 10.00 and `rpc.rs` 9.84; `rpc.rs` keeps Bumpy Road Ahead (bumps = 2) in `receive` (the WebSocket frame reader). | cs probe | probed |
| A child module reads its parent's private items; a sibling reads only what is `pub(super)`. | Rust privacy | recalled, confirmed by the compile |

The architect re-checks every row at lock time.

## 3. Target shape

`src/codex.rs` keeps, in order: the module docs, its `use` lines still needed, the two `pub const` markers, `POLL`, `RECEIPT_GIVE_UP` (with its `shortcut:` comment), `ITEMS_PAGE`, `Endpoint` with its impl, `session_dir`, `socket_dir`, `LinkState`, `Awaiting`, `Link` with its impl, `Observed`, `observe`, `find_message`, `Poller` with its impl, `run`. After the constants it declares `mod launch; mod rpc;` and the re-exports that keep every current path: `pub(crate) use launch::{AppServerLaunch, server_config, start, wire_argv}; pub use launch::executable_error; pub(crate) use rpc::{CallError, Rpc};` (exact set: `src/daemon/launch.rs` uses `start`, `AppServerLaunch`, `server_config`, `wire_argv`, `executable_error`; `src/delivery.rs` uses `CallError`, `Link`, `Rpc`; `tests/codex_exe.rs` uses `executable_error`, so it stays `pub use`; nothing is `pub` that was `pub(crate)`).
`src/codex/rpc.rs` (doc: the JSON-RPC client over the app-server's WebSocket): `CALL_TIMEOUT`, `MAX_FRAME`, `WS_KEY` (with its doc comment), `WS_MASK` (with its `shortcut:` comment), `CallError` with its impls, `Rpc`, `pinned_socket`, `impl Rpc`.
`src/codex/launch.rs` (doc: starting, wiring and confining the private app-server): `guest_socket`, `executable_error`, `server_config`, `wire_argv`, `AppServerLaunch`, `start`, `spawn_unconfined`, `spawn_confined`, `wait_until_ready`, `reset_socket_dir`.
Expected visibility changes: none. A child reads its parent's private items (`Endpoint::guest_url`, `Link::started`), core and launch use only the `pub(crate)` `Rpc` methods `connect_endpoint` and `call` and the `pub(crate)` `CallError` variants, and no `Rpc` field is used outside `impl Rpc`. Any `pub(super)` the compiler demands is reported with its error text; a `pub` or `pub(crate)` addition is a BLOCKED, not a decision. No new type, parameter object, wrapper or rename. Module docs carry no intra-doc links to the private modules. `AGENTS.md`: the `codex` row names `codex/rpc.rs` and `codex/launch.rs`. `docs/architecture.md:543-544` names `src/codex.rs`, which stays true (the module root); it is not edited. Note for the design read: `launch.rs` writes the guest socket as `unix:///tmp/codex-daemon-<uid>/app.sock` and `rpc.rs`'s `pinned_socket` parses it back; the coupling existed inside one file and is now across two, so neither side changes alone.

## 4. Pins

None added: the moved code is covered through `tests/codex/*` and the callers. The tester proves nothing else changed mechanically (section 5).

## 5. Mutation plan (tester)

A move: a differential check plus mutants. (1) Per-item differential of `git show HEAD:src/codex.rs` against the three files (attributes, doc and plain comments, bodies, inner items) with a right-stripped exact match, the only differences being `use`, `mod` and re-export lines; the expected list of visibility changes is empty. (2) Public-path check: `codex::*` items before and after identical; a throwaway probe names each. (3) Mutants in a scratch snapshot (`target/scratch/3j28-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`, AGENTS.md bounded-run rules: `ulimit -u` current+300, `timeout`, stop if `pgrep -c -x a2amx` passes start+40; mark each mutant isolated or not; no mutant touches a path that re-executes the binary): drop a re-export (the build fails); one body per child: the `MAX_FRAME` bound check in `receive`, the `WS_MASK` use in `write_frame`, `wait_until_ready` or `reset_socket_dir` in launch, one `Poller` step; kill them with filtered tests from `tests/codex/*` (these start daemons: filter by name). Set `A2AMX_REQUIRE_BWRAP=1` on every launch.rs mutant run: the `confined_socket.rs` tests return early without bubblewrap, and a skip is not-run, never a kill or a survivor. Name the killing test per mutant (candidates: `an_app_server_that_exits_at_startup_refuses_the_codex_session` for `wait_until_ready`, `confined_codex_guest_cannot_replace_socket_directory` and `confined_codex_rejects_host_substituted_socket_dir` for `reset_socket_dir`). A `wait_until_ready` mutant that never breaks waits for the 30 s deadline, so size `timeout` for it. All planned mutants are isolated (none touches `current_exe` or `foreground`). A mutant no test kills is a gap for `docs/verification-debt.md` with the file. (4) `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps` clean.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test codex --test codex_exe` and `cargo test --lib`, then the move.
2. `A2AMX_REQUIRE_BWRAP=1 cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps`.
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/codex.rs src/codex/rpc.rs src/codex/launch.rs`: `codex.rs` and `launch.rs` no finding; `rpc.rs` only Bumpy Road Ahead in `receive`; nothing new.
4. `git status --short` shows only the three source files and `AGENTS.md`; scratch deleted.

## 7. Out of scope

The `receive` Bumpy Road (a design question for its own spec: it is a frame parser; splitting only to clear the finding is not done here), `Endpoint` moving, the `crate::confine` interplay, any test file, any message text, `docs/architecture.md` (its one mention of `src/codex.rs` stays true).

## 8. Pre-lock review record

Consultant review (one round) found: `start`'s caller was misstated (it is `src/daemon/launch.rs`, not core); expected visibility changes are none, not a list; the re-export set is exact and stated; `docs/architecture.md` does name `src/codex.rs` (still true); the launch mutants need `A2AMX_REQUIRE_BWRAP=1` because the confined tests skip silently, with named killing tests and a timeout for the readiness mutant; the guest-socket string coupling across rpc and launch is noted for the design read. All absorbed above.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed this session; pre-lock review only); developer (senior, agy) Antigravity CLI, Gemini 4 Hydrogen (Medium) as reported; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Claims row said core calls `start`; only `src/daemon/launch.rs` does | spec text | engineering |
| Draft review | consultant | The spec listed `Endpoint::guest_url` as a likely `pub(super)`; a child reads its parent's private items, so the expected set is empty | spec text; the diff has no visibility change | engineering |
| Draft review | consultant | `docs/architecture.md` was said to name no file of the module; it names `src/codex.rs` (still true) | spec text | engineering |
| Draft review | consultant | Launch mutants would skip silently without `A2AMX_REQUIRE_BWRAP=1` | spec text; killing tests named | engineering |
| Tester pass | tester | M2 survived: the `receive` frame-length bound (`length > MAX_FRAME`) has no pin; it predates the split and sits on a trust boundary | `docs/verification-debt.md` row (gap); needs the owner's approval to stay open, reported to the owner | engineering |

Tester pass: 42 item blocks matched, public paths identical, five mutants (four killed, M2 survived). Architect: the line multiset of the old file against the three new files differs only by `use`, `mod`, re-export and module-doc lines; suite 1982 passed. Result: cs `codex.rs` 8.67 to 10.00, `launch.rs` 10.00, `rpc.rs` 9.84 with Bumpy Road Ahead in `receive` (left for its own spec).
