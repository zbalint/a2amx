# Spec 3j44: `attach::run` and `open_attachment` take an `AttachRequest`

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j44-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (225b29c or later).

Scope (edit): `src/attach.rs`, `src/attach/state.rs`, `src/commands/sessions.rs`, `src/commands/launch.rs`,
`src/commands/team.rs`, `docs/` (only the review record). Does not touch: `src/client.rs` (`Client::attach` keeps its
shape, about 100 test call sites use it), `src/attach/model.rs`, `src/terminal.rs`, any test, `AGENTS.md` (the `attach`
module row does not change). Behaviour-preserving refactor. `pub mod attach` is exported by `src/lib.rs`, but a module's items are not the public
interface under AGENTS.md Versioning (CLI, config, protocol, schema, MCP tools), so no interface change; `AttachRequest`
must be `pub` (a private type in a `pub fn` signature trips `private_interfaces` under `-D warnings`). Public seam: the whole suite (`cargo test`).

## 1. Why

CodeScene flags `attach::run` (7 arguments, `src/attach.rs:27`) and `open_attachment` (6, `src/attach.rs:91`). Both
take the same facts about what to attach to: the session, whether to force the attach, whether to attach as a viewer, and the terminal size;
`run` also receives `cols` and `rows` as two loose numbers that every caller gets as one tuple from
`terminal_size_with_default()`. The caller-side noise is real: `commands/team.rs` renames them `attach_cols` and
`attach_rows` to keep them straight. `AttachRequest` names the concept (what the client asks the daemon to attach, and
for which viewport), so each function reads as "attach this request" and the caller says what it means.

Rejected: a parameter object for `home` and `client` together (they are a connection, but `Client` does not own the
home path and adding it would widen `Client`); changing `Client::attach` (shared by about 100 test call sites, and its
fifth argument is `self`); an `AttachOptions` field for session and force (options are per-process settings, the
session and force differ per call).

## 2. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `run` has 7 arguments and `open_attachment` 6 | `src/attach.rs:27-35`, `91-98`; cs output at lock | read, probed (`cs check src/attach.rs`) |
| `run` is called from three places, each with `cols` and `rows` from `terminal_size_with_default()` (team: renamed `attach_cols` and `attach_rows`) | `src/commands/sessions.rs:277-278`, `src/commands/launch.rs:192,234`, `src/commands/team.rs:752-766` | read |
| `open_attachment` has two callers: `run` and `AttachmentState::attach_session` (`force` false, `viewer` from the model, viewport from the model) | `src/attach.rs:44-55`, `src/attach/state.rs:86-96` | read; `rg open_attachment src tests` |
| `Viewport { cols, rows, status_visible }` lives in `attach::model` (`pub`), and `run` always uses `status_visible: true` | `src/attach/model.rs:22-26`, `src/attach.rs:51-55` | read |
| `cols` and `rows` in the three callers are used for nothing else near the call (launch passes them into a plan too, unchanged) | `src/commands/launch.rs:192-220,234` | read |
| No test names `attach::run` or `open_attachment` | `rg 'attach::run\|open_attachment' tests` finds none | probed |

## 3. Change

In `src/attach.rs` add, next to `AttachOptions`:

```rust
/// What a client asks the daemon to attach: the session, whether to take it over from another client, whether to
/// attach as a read-only viewer, and the viewport. It mirrors the `Client::attach` call it ends in.
pub struct AttachRequest {
    session: String,
    force: bool,
    viewer: bool,
    viewport: Viewport,
}

impl AttachRequest {
    pub fn new(session: String, force: bool, cols: u16, rows: u16) -> Self {
        Self {
            session,
            force,
            // run never attaches as a viewer; a switch from the picker carries the model's mode.
            viewer: false,
            viewport: Viewport {
                cols,
                rows,
                status_visible: true,
            },
        }
    }
}
```

`pub async fn run(client: Client, home: &Path, attach_options: AttachOptions, request: AttachRequest)` first calls
`open_attachment(client, home, &request).await?` and only then destructures `let AttachRequest { session, viewport, .. }
= request;` (destructuring first moves the request and `&request` fails with E0382); `AttachmentConfig { cols, rows, .. }`
is built from `viewport.cols` and `viewport.rows` as today (`Viewport` is `Copy`). `open_attachment(client: Client, home:
&Path, request: &AttachRequest)` reads `request.session`, `request.force`, `request.viewer` and `request.viewport` where it
read the old parameters. The fields stay private: `attach::state` is a child module of `attach`, so it can build the struct
literal itself. `AttachmentState::attach_session` builds `AttachRequest { session: session.to_owned(), force: false,
viewer: self.model.is_viewer(), viewport: self.model.viewport() }` and passes `&request`. Callers use
`AttachRequest::new(session, force, cols, rows)`: `sessions.rs` (its `force`), `launch.rs` (`false`) and `team.rs`
(`false`; the `attach_cols` and `attach_rows` names stay, they distinguish the remote-resize branch).

`cols` and `rows` are not replaced by `emulator::Size`: `terminal_size_with_default()` returns a tuple, launch.rs also
passes `cols` and `rows` into `NewOptions`, and `Viewport` is already the domain type here. The viewer flag is a field
so the request carries every input of the `Client::attach` call it stands for; a request that left the mode out would
make the parameter count look right while the call still needed a loose boolean.

Behaviour is unchanged: same argument values reach `session_in_team`, `Client::attach` and the model, in the same
order; `status_visible` stays `true` for `run` and comes from the model for a switch.

## 4. Out of scope

`Client::attach` (5 arguments counting `self`); `client.rs:155` stays a CodeScene finding, recorded for the false
positive candidates list (the argument is the same one in about 100 test call sites). The other `attach.rs` and
`commands` argument findings (`commands/grants.rs:77`, `commands/sessions.rs:118,161`, `commands/team/dry_run.rs:67`,
`daemon/admission.rs:61,271`) get their own specs. Any change to `AttachOptions`.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass, under the memory guard; the
   architect runs the full suite fresh (the attach path is covered by the PTY tests `tests/attach_cli`, `tests/attach_model`, `tests/confine/real_bwrap.rs`).
2. `CS_DISABLE_VERSION_CHECK=1 cs check src/attach.rs src/attach/state.rs`: the `Excess Number of Function Arguments`
   findings at the old `run` and `open_attachment` lines are gone and no new finding appears in the two files; the
   architect reads the result.
3. `rg -n 'attach::run\(' src` shows three calls (the team call spans lines, so the architect reads it: four
   arguments); `rg 'open_attachment\(' src` shows the definition and two calls, the architect reads each for three.
4. Mutation (tester, scratch snapshot, bounded): the behaviours the refactor could break: `force` passed as `false`
   in `sessions.rs` (pinned by `attach_force_takes_the_session_over_from_another_attachment`, `tests/attach_cli/attach_session.rs:494`),
   the switch using `force: true`, the `viewer` field forced to `false` or to `true` in the switch literal or in `new`,
   `attach_session` passing the current session instead of the selected one, `status_visible` set to `false`, `cols`
   and `rows` swapped in `AttachRequest::new` (the default 80x24 is not square); the tester names the test that
   fails on each or classifies the survivor (a tester finding that no test pins `attach --force` is a ledger row, not
   a block).
5. `git diff --stat` lists only the five source files in section 0 and the spec.

## 6. Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The draft's wording destructured the request before `open_attachment(&request)`, which moves it (E0382) | spec states the order: open first, then destructure | engineering |
| Draft review | consultant | Section 0 called `attach::run` crate-internal; `pub mod attach` is exported by `lib.rs`, so `AttachRequest` must be `pub` (`private_interfaces` under `-D warnings`) | wording corrected | engineering |
| Draft review | consultant | The first shape left `viewer` outside the request, so `open_attachment` kept a loose bool and the field set looked chosen to fit the argument threshold | `viewer` became a field; the request mirrors `Client::attach` | engineering |
| Draft review | consultant | Acceptance grep for `open_attachment(` also matches the definition; the mutation list missed a switch passing the current session | wording and mutant list corrected | engineering |
| Developer | developer | Compile error E0425: the refused-top-rows resize in `open_attachment` still read the removed `viewport` parameter | read through `request.viewport` | engineering |
| Architect review | architect | The new type and `run` sat against the neighbouring items with no blank line | two blank lines added in `attach.rs` | engineering |
| Tester pass | tester | The first mutant driver had an inverted diff gate and a wrong guard path; nothing ran | fixed, scratch verified byte-identical before the rerun | process |

Mutants: all ten killed (M1 and M9 `force` only by `attach_force_takes_the_session_over_from_another_attachment`; M2 switch `force: true` only by `picker_switches_sessions_and_exit_status_is_reported`, since the fake daemon ignores `force`, a known blind spot; M3 to M10 by the viewer, picker, status and resize tests). No survivors. cs: `src/attach.rs` 9.68 to 10.00 (the 7- and 6-argument findings gone), the other four files unchanged (`commands/sessions.rs` keeps its two 5-argument findings, specs to come). The change reads as an `engineering` change: the request names what a client asks the daemon to attach. `Client::attach` (5 counting the receiver) is recorded as false-positive candidate 14. Architect fresh checks under the memory guard: `cargo test` 2012 passed, 0 failed, 74 suites; clippy and `cargo fmt --check` clean.
