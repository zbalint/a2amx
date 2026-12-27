# Spec 3j217: the fake server's accept loop states its stop rule in the loop condition

## 0. Status

LOCKED. Base `00512c0`, branch `develop`, main checkout. Context
`a2amx-codescene-triage-2026-12-22`. Public test seam: the fake chat servers in
`tests/common/fake_discord/`.

Scope: `tests/common/fake_discord/http.rs`, function `serve_until_stopped` only. Does not touch
`src/`, `guild.rs`, any test, `docs/`, `CHANGELOG.md` or `AGENTS.md` (which carries an
uncommitted change of the owner's). The ledger row and review record are the architect's, at
acceptance.

## 1. Why

`serve_until_stopped` is a `loop` that breaks on a stop signal, then binds a stream out of a
`match` whose other arms `continue` or `break`, then serves it. The stop rule reads better as the
loop condition, and each `accept` outcome can then act in its own arm, with no `continue`.

Rejected: leaving it (the ledger's earlier judgement, "one short accept loop"; the flatter form
is shorter and as direct); a helper for the accept step (a single-caller wrapper).

## 2. `tests/common/fake_discord/http.rs`

Before, the body of `serve_until_stopped` (line 72 on):

```rust
    loop {
        if stop.try_recv().is_ok() {
            break;
        }
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(_) => break,
        };
        serve(stream);
    }
```

After:

```rust
    while stop.try_recv().is_err() {
        match listener.accept() {
            Ok((stream, _)) => serve(stream),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(_) => break,
        }
    }
```

The signature, the 2 ms wait and what ends the loop stay as they are. `try_recv` returns `Err`
both when nothing was sent and when the sender is dropped; today both keep the loop running, and
they still do.

## 3. Claims

| claim | file:line or test | verified how |
| --- | --- | --- |
| `serve_until_stopped` has two callers | `tests/common/fake_discord/http.rs:118` (`http_fake`), `guild.rs:448` (`serve_guild_http`, started by `FakeDiscord`) | read (`rg`) |
| the fakes are used by the `discord`, `slack`, `relay` and `gateway_background` test targets | `rg fake_discord tests` | read |
| `discord` and `slack` reach the loop through `http_fake`; `relay` and `gateway_background` through `FakeDiscord` | `tests/discord/rest.rs:36`, `tests/slack/rest/send.rs:5`, `tests/relay/sync_and_members.rs:30`, `tests/gateway_background/launch.rs:79` | read |
| those four targets pass on the base: 49, 97, 89 and 22 tests | `cargo test --test discord --test slack --test relay --test gateway_background` | run |
| `cs check` on the base scores the file 9.84, one finding: Bumpy Road Ahead at line 67 | `cs check tests/common/fake_discord/http.rs` | run |
| `HttpFake`'s `Drop` sends the stop signal, then attempts a connection, then joins; the listener is nonblocking, so the loop sees the signal at its next check | `http.rs` `Drop for HttpFake` | read |
| no committed test fails by assertion when the stop check is disabled; it hangs | `docs/verification-debt.md`, "Fake HTTP server details" | read, not re-run |

## 4. Out of scope

`write_reply`, `http_fake`, `guild.rs` (including its other loops and findings), the debt row
for the fake server, and every other CodeScene finding.

## 5. Acceptance

- The diff is exactly §2 in that one file.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass; the
  test count is unchanged (2390 passed, 0 failed, 3 ignored). Known flaky tests are listed in
  `docs/verification-debt.md`; on such a failure rerun that target once and report both runs.
- `cs check tests/common/fake_discord/http.rs` scores 10.00 with no warning.
- Contract tests (already pass on the base): the four targets of §3.
- Mutants, in a scratch snapshot only, bounded as AGENTS.md requires (soft process limit,
  `timeout`, exact-name count guard), each report stating the limit and the counts before, peak
  and after. All four are isolated (a local fake, no re-exec path). One bounded invocation per
  mutant and per target (`--test discord`, `--test slack`), so a failure or hang in one target
  does not stand in for the other. These two targets reach the shared loop through `http_fake`,
  which is enough for this diff; the guild caller is covered by the unmutated tests.

| mutant | expected |
| --- | --- |
| `is_err()` becomes `is_ok()` | HTTP tests fail (the loop never runs) |
| `serve(stream)` becomes `drop(stream)` | HTTP tests fail (no reply) |
| the `WouldBlock` arm removed | HTTP tests fail; timing-dependent, since a queued accept can succeed before the first idle poll. The two-request test at `tests/discord/rest.rs:35` is the likely witness |
| the loop condition becomes `true` | the run hangs joining the fake on `Drop` and `timeout` ends it; show that a test had started (known debt, not new) |

  Mutant copies may warn about an unused binding or a constant condition; the no-warning rule is
  for the real tree. Behavior no test pins, to be named in the report: a dropped sender keeping
  the loop running, and the 2 ms wait.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash
(OMP). BLOCKED cycles: 0. CodeScene 99 to 98, no new finding (E61). The change is engineering,
as the consultant judged it. Final run by the tester: 2390 passed, 0 failed, 3 ignored.
Architect mutants (bounded, `--test discord`): the `WouldBlock` guard inverted and the accepted
stream dropped, both killed. Surviving tester mutants: the three in `docs/verification-debt.md`
(no seam, unobservable).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | "connects so the loop wakes" overclaimed: the listener is nonblocking | claim reworded |
| draft review | consultant | one test run over both targets would stop at the first failure or hang | one bounded run per mutant and target |
| draft review | consultant | the removed-arm mutant is timing-dependent and the hang needs proof that a test started | both stated |
| tester pass | tester | three behaviours of the loop are unpinned, unchanged from before | debt row |
