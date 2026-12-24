# Spec 3j190: name the parts of a rendered envelope

## 0. Status

LOCKED. Scope: `src/messaging/envelope.rs`, the export line in `src/messaging.rs`,
`src/store.rs` (`Message::envelope` and its import), `tests/messaging/limits_and_envelopes.rs`,
`tests/messaging/main.rs`, `tests/broker/message_status.rs`, `tests/prop_messaging.rs`. Does not
touch other files or `AGENTS.md`. Location: main checkout, branch `develop`. Context:
`a2amx-envelope-struct-3j190-2026-12-24`.

## 1. Why

`render_envelope(id, from, subject, body, origin)` takes four adjacent `&str` values. `from` and
`subject` are attribute-escaped and `body` is not, so a swapped pair compiles and breaks the
envelope's escaping. Named fields make each call say which is which. This changes no behaviour.

## 2. `src/messaging/envelope.rs`

Replace the free function with:

```rust
/// The parts of one message as its recipient reads them.
pub struct Envelope<'a> {
    pub id: &'a str,
    pub from: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    pub origin: Origin,
}

impl Envelope<'_> {
    pub fn render(&self) -> String { /* today's body of render_envelope */ }
}
```

The rendering statements stay as they are, reading the fields. No other function, constructor,
builder, `Default` or derive is added. `render_envelope` is removed, not kept as a wrapper.

## 3. Callers

- Imports of the old name change with it, `tests/messaging/main.rs` and `tests/prop_messaging.rs`
  included.
- `src/messaging.rs` exports `Envelope` in place of `render_envelope`.
- `src/store.rs` `Message::envelope` builds the struct and calls `render`; the id string is bound
  to a local first. `origin` stays `origin_of(&self.sender_session)`, which is not `from`
  (`sender_address`).
- Tests (including the unit test in `envelope.rs`): each call becomes a struct literal with every
  field written out, followed by `.render()`. No helper constructor. Expected strings,
  assertions, inputs, test names and counts are unchanged.

## 4. Out of scope

`origin_of`, the other functions of the module, the wording of any envelope, escaping behaviour.

## 5. Acceptance

1. `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
   `cargo test --test messaging --test prop_messaging --test broker`, and, as a separate command
   (a name filter applies to every selected target), `cargo test --lib messaging` pass. Full
   `cargo test` passes (architect).
2. `rg -n 'render_envelope' src tests` matches nothing.
3. Every existing byte-exact envelope expectation is unchanged in the diff.
4. CodeScene: `envelope.rs` loses Excess Number of Function Arguments and String Heavy Function
   Arguments, and no finding is added anywhere (probed on a scratch copy of the module; the
   architect confirms on the tree).

## Claims

| Claim | Where | How verified |
| --- | --- | --- |
| one production caller | `src/store.rs:57`; `rg -n render_envelope src tests` | probed |
| callers outside the module: `limits_and_envelopes.rs` (4), `broker/message_status.rs` (1), `prop_messaging.rs` (7), unit test (2) | same `rg` | probed |
| `origin` cannot be derived from `from` | `store.rs:57-64`; `prop_messaging.rs:269-270` renders one sender as Agent and System | read |
| the struct shape clears both findings | `cs check` on a scratch copy of `envelope.rs`: 9.38 to 10.00 | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the combined test command read `messaging` as a name filter for every target and skipped cases | split into two commands before lock |
| draft review | consultant | the `store.rs` import and two test imports were not named in scope | added before lock |

Checks: tester 11 of 11 mutants killed, no survivors; architect mutants (origin from the address, id off by one, bot prefix kept) killed; CodeScene 196 to 194, none added (both `envelope.rs` findings, one of them exception E129); `cargo test` 2376 passed, 0 failed, 3 ignored.

Change tag: engineering (named fields keep the escaped and unescaped strings from being swapped).
