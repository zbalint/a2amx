# Spec 3j253: `Client::attach` takes named options

## 0. Status

LOCKED. Scope: `src/client.rs`, `src/attach.rs`, the test files that call `Client::attach`, and row E7 and its
rollup of `docs/cs-false-positive-candidates.md` (architect). Does not touch `src/daemon/`, `src/wire*`, the request
sent to the daemon, or any behavior. Main checkout, branch `develop`; context `a2amx-i33-3j253`.

## 1. Why

`Client::attach(session, force, size, mode)` has five arguments, and its call sites pass a bare `false` or
`true` whose meaning (take the session over from the attached client) is not readable there. The library
module is not part of the public interface (AGENTS.md, Versioning), so the signature may change.

Options name the takeover at each call site with the word the wire and the CLI already use, and hold the
whole attachment setting together, apart from the session it applies to. Rejected: folding `force` into
`AttachMode` (two independent choices); a two-variant `Takeover` argument (a second word for `force`, and
size and mode stay positional).

## 2. `src/client.rs`

Next to `AttachMode`:

```rust
/// How a client attaches to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachOptions {
    /// The size the session's PTY takes on attach; an interactive client has already subtracted the
    /// rows it reserves.
    pub size: Size,
    pub mode: AttachMode,
    /// Take the session over from a client that is already attached.
    pub force: bool,
}
```

`pub async fn attach(mut self, session: &str, options: AttachOptions) -> anyhow::Result<Attachment>`
(today `src/client.rs:155-190`). The body builds the same `Request::Attach` from the same values. No
`Default`, no builder, no second method.

## 3. Callers

`src/attach.rs` (the call at about line 122) and every test call pass an `AttachOptions` literal with all
three fields named (a qualified path is fine where a nested test module needs it). Every value stays what
it was, including `force: take_over` in `tests/presence/viewers.rs`. A test helper that only forwards
arguments to `attach` keeps its own signature. No test assertion changes. The size computation and the
later resize in `src/attach.rs` are unchanged.

## 4. Out of scope

`Request::Attach`, `AttachMode`, the daemon, renaming `force` on the wire or in the CLI, other findings.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. `rg -n 'fn attach\(' src/client.rs` shows the two-parameter signature (plus `self`).
3. `cs check src/client.rs` reports no finding; architect: `scripts/codescene-count.sh` compare from
   `origin/develop` shows E7 gone and nothing added.
4. Tester, scratch copy, mutants in `Client::attach`: send `force: false` always; send `viewer: false`
   always; swap `cols` and `rows`. Name the killing test or the survivor. Expected pins, run green before
   any edit: `a_second_attach_is_refused_and_a_forced_attach_takes_over_the_first`,
   `repeated_force_takeovers_close_each_previous_controller_before_registration`
   (`tests/daemon/attach_streams/takeover.rs`) and `viewer_attach_is_marked_in_session_and_agent_lists`
   (`tests/presence/viewers.rs`). The mutants are isolated: no path re-executes the binary.

## 6. Claims

| claim | file:line | verified how |
| --- | --- | --- |
| the signature and the request it builds | `src/client.rs:155-190` | read |
| production has one caller | `src/attach.rs:122`; `rg '\.attach\(' src` (`daemon` `attach` is another function) | probed |
| `src/daemon/serve.rs:96` and `src/daemon/attach.rs:379` are the daemon's own `attach` | those lines | read |
| the finding | `cs check src/client.rs` | probed |

## Amendment 1 (2026-12-31): a constructor for the ordinary attach

A three-field literal at every call site lengthens some sixty test calls and introduces nine CodeScene
findings (Large Method, Code Duplication) in tests, which §5.3 forbids. Almost every attach does not take
over, so the library says so once:

```rust
impl AttachOptions {
    /// An attach that leaves an already attached client in place.
    pub fn new(size: Size, mode: AttachMode) -> Self  // force: false
}
```

§2's "no second method" now reads: no `Default` and no builder; `new` is the only constructor. In §3, a call
that does not take over uses `AttachOptions::new(size, mode)`; a takeover writes
`AttachOptions { force: true, ..AttachOptions::new(size, mode) }` (`force: take_over` in
`tests/presence/viewers.rs`). `src/attach.rs` keeps the full literal, because its `force` comes from the
request. §5.3 applies to the whole tree, tests included.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 0 (one amendment after implementation).

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the size field's doc suggested the whole terminal; pins and isolation were unnamed; rejecting `Takeover` on argument count alone was cs-driven | wording and reason fixed |
| Implementation | architect | a three-field literal at every call lengthened tests into nine new findings; the draft had not counted the line growth | Amendment 1, `AttachOptions::new` (engineering: it states the ordinary attach once) |
| Architect review | bot:majel | the spec did not show why a `pub` signature may change | contract recorded: `publish = false`, no documented library use, AGENTS.md excludes internal modules from the public interface |

Tester pass and architect review: no other problem. Four mutants killed, every test call keeps its old values.
CodeScene from `origin/develop`: no added finding (92 to 91).
