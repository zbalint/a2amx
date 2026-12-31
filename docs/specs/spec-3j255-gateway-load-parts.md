# Spec 3j255: the parts of the gateway load

## 0. Status

LOCKED

Scope: may edit `src/relay_files.rs` and `tests/relay/config_loading.rs` (one new test). Does not touch other
sources or tests, docs or `AGENTS.md`. Main
checkout, `develop`; context `a2amx-i33-e139`. Test seam: `relay_files::load` (the `relay` test binary,
`tests/relay/config_loading.rs`).

## 1. Why

`relay_files::load` checks the state directory, loads the config, reads the tokens, requires the workspace id
and reads the optional pairing file in one body; the last two token and pairing blocks are each a job of their
own with their own error rules. Ledger row E139 (file-level Overall Code Complexity).

## 2. Shape

Two private functions, moved code, no behaviour change:

```rust
/// The provider's tokens, each read from its own file with its prefix rule (bot before app).
fn load_credentials(layout: &Layout, provider: Provider) -> anyhow::Result<Credentials>

/// The pairing record, or `None` when there is no pairing file.
fn load_pairing(layout: &Layout, provider: Provider, workspace_id: &str) -> anyhow::Result<Option<Pairing>>
```

`load` keeps the state-directory check, `config::load_gateway`, the workspace id requirement and the `Loaded`
literal, and calls them in the present order: config, tokens, workspace id, pairing. In `load_pairing` the
present rules stay: a `symlink_metadata` error of kind `NotFound` is `None`; any other is an error with the
context `cannot inspect <path>`; otherwise `read_secure`, parse (`invalid pairing file <path>`),
`validate_pairing`. Error texts are unchanged.

## 3. Out of scope

`write_token`, `write_pairing`, `validate_pairing`, `read_token_file`, `token_files`, new types, new tests
beyond §4's pin; no change to the `relay` fixtures.

## 4. Acceptance

0. Before the extraction, a named contract test in `tests/relay/config_loading.rs` (passes on the old code):
   with a `valid_gateway` home, set `state/gateway` to mode 0400, take the result of `load`, restore 0700, then
   assert the error contains `cannot inspect` and the pairing file's path, and its cause is `PermissionDenied`.
   (Tests run as an ordinary user.)
1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass, with no existing test changed.
2. `scripts/codescene-count.sh`, `origin/develop` against `--index` (then unstage): the "Overall Code
   Complexity" finding of `src/relay_files.rs` is gone and no finding is added.
3. Tester mutants, isolated to the `relay` test binary, each killed by a named test: a `NotFound` pairing file
   is an error; an inspect error of another kind is `None`; `validate_pairing` is not called; the app file is
   read before the bot file. A survivor is reported with its classification.

## 5. Claims

| claim | file:line or test | how |
| --- | --- | --- |
| `load` body and order | `src/relay_files.rs:81-139` | read |
| pairing error texts | `src/relay_files.rs:111-133` | read |
| the split clears the file's only finding | scratch copy, `cs check` | probed |
| bot-before-app order is pinned | `tests/relay/config_loading.rs:528-550` | read (consultant) |
| no test induces a non-`NotFound` inspect error; the symlink tests fail later | `config_loading.rs:179-209` | read (consultant) |

## Amendment 1 (2026-12-31): where the pin lives

In `tests/relay/config_loading.rs` the §4.0 test adds a "Low Cohesion" finding, which §4.2 forbids. The test
pins a gateway startup that fails, so it goes in `tests/relay/startup_failures.rs` (probed: no finding there).
§0 and §4.0 name that file instead of `config_loading.rs`, which this spec then leaves unchanged. The test
itself and its assertions are as §4.0 says.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | no test induced a non-`NotFound` inspect error, so one required mutant had no killer | pin added as §4.0 (engineering) |
| Implementation | developer | the pin added "Low Cohesion" to the named test file, which §4.2 forbids; neither architect nor consultant had run CodeScene with the test in place | Amendment 1 moved it to `startup_failures.rs` |

Tester pass and architect review: no problem found. Four mutants killed, no survivor. The split is engineering.
CodeScene from `origin/develop`: no added finding (90 to 89).
