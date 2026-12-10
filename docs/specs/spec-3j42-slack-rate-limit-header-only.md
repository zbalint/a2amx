# Spec 3j42: a Slack 429 waits for the header, never a body value

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j42-2026-12-10`. Location: main checkout, branch `develop`, from the
commit that holds this spec (e43c49e or later).

Scope (edit): `tests/slack/rest.rs` (one new test). Does not touch: `src/`, `tests/discord/`, `tests/common/`, any
other test, `Cargo.toml`, `docs/` except the review record and the ledger row the architect removes. Test-only; no
production change. Public seam: `cargo test --test slack`.

## 1. Why

Spec 3j41 left mutant M6 alive: building Slack with Discord's `retry_after_body_hint` instead of `|_| None`
(`src/slack.rs`, the `Transport::new` call in `Slack::new`) survives every test, because every Slack 429 fixture has an
empty body, so a body hint is never read. Slack's rate limit is communicated only by the `Retry-After` header; a body
hint would make the gateway wait for whatever number a Slack-shaped response body carries, which is the Discord rule
applied to the wrong provider, on a delivery-timing path. The behaviour is correct today; this spec pins it. The
owner-approval rule (AGENTS.md verification standard) forbids leaving a gap on a delivery path open without the
owner, and Majel asked for the test-only closure (m_12318).

Alternatives rejected: (a) leave it ledgered with owner approval: Majel declined to approve on the owner's behalf;
(b) give `Transport` a provider enum instead of a hint pointer: a production change to pin a behaviour that already holds.

## 2. Claims about the existing code

| Claim | Where | Verified |
| --- | --- | --- |
| Slack builds its `Transport` with the hint `\|_\| None` | `src/slack.rs` (`Slack::new`) | read |
| Discord's hint reads `retry_after` from a JSON body | `src/discord.rs:287` | read |
| `retry_wait` prefers the body value over the header, caps both at `max_wait`, so under the mutant a body `0.05` beats a header `1` | `src/chat_http.rs`, `retry_wait`: `from_body.or(from_header)` | read |
| Every Slack 429 fixture has an empty body | `tests/slack/rest.rs:444-540` (four tests), `rg 'status: 429\|text\(429' tests/slack` | read |
| `HttpReply` takes `status`, `body`, `headers` (name, value pairs), `silent` as in the existing tests | `tests/common/fake_discord.rs:17-22` | read |
| The 200 reply `json!({"ok": true})` makes `slack.send` succeed | `rest.rs:444-466` | read |

## 3. `tests/slack/rest.rs`

Add this test directly after `rate_limit_wait_is_capped_by_max_retry_wait` (which ends at `rest.rs:490`), in the same
style:

```rust
#[tokio::test]
async fn rate_limit_429_ignores_a_retry_after_in_the_body() {
    let fake = http_fake(vec![
        HttpReply {
            status: 429,
            body: json!({"retry_after": 0.05}).to_string(),
            headers: vec![("Retry-After".into(), "2".into())],
            silent: false,
        },
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let mut config = SlackConfig::new(
        "test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = fake.base.clone();
    config.max_retry_wait = Duration::from_secs(3);
    let slack = Slack::new(config);
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(fake.requests.lock().unwrap().len(), 2);
}
```

The body value (0.05 s), the header (2 s) and the fallback (1 s) all differ and the first two are under the 3 s cap, so under M6 the
wait is 50 ms, with the header ignored it is the 1 s fallback, and either way the `>= 2 s` assertion fails; on the real code the wait is the header's 2 s (`std::thread::sleep` never returns early). The test deliberately copies `rate_limit_429_waits_the_retry_after_header_and_succeeds` except for the body, header value and cap; a duplication flag from CodeScene or Sonar on it is expected and is not to be "fixed" here (section 4). No other change: imports
(`json`, `Duration`, `Instant`, `HttpReply`, `SlackConfig`, `Slack`) are already used by the neighbouring tests.

## 4. Out of scope

M1b (the `.min(self.max_wait)` fallback): separately tracked in `docs/verification-debt.md`, not waived and not closed
here; a Discord test of the same rule; any change to `src/`; refactoring the repeated `SlackConfig::new` setup of the
rate-limit tests (the assertion-literal and setup spec decides that).

## 5. Acceptance

1. `cargo test --test slack` passes with one more test than the fresh baseline (the 3j41 reports measured 91, so 92; the architect runs the baseline first); the new test is a contract test: it passes on the
   current code (no red phase). Judge: the architect's fresh run, and `cargo test --test slack -- --list` shows the new
   name once.
2. Mutation (tester, scratch snapshot): M6 (Slack built with `retry_after_body_hint`, a scratch-local copy of the Discord fn
   or a `pub(crate)` path) makes the new test fail and only it; own mutants, each failing the new test: Slack built with the constant hint
   `|_| Some(0.05)`; and `retry_wait` ignoring the `Retry-After` header (`from_header` forced to `None`), a mutant that
   survived the whole suite before (every existing finite header equals the 1 s fallback or its capped value).
3. `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --stat` shows one file.
4. After acceptance the architect removes the M6 row from `docs/verification-debt.md`.

## 6. Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | The draft claimed the header-ignored mutant is caught by existing header tests; it survived the whole suite (every finite header equals the 1 s fallback or its capped value) | test changed to header 2 s with a 3 s cap; the header-ignored mutant is now killed too | engineering |
| Draft review | consultant | Test count off by one (90, not 91, before the 3j41 reports; the fresh baseline is 91) and anchor line 507 wrong (the named test ends at 490) | spec wording and anchor corrected | engineering |
| Draft review | consultant | Test name clunky; near-duplicate of `rate_limit_429_waits_the_retry_after_header_and_succeeds` | renamed `rate_limit_429_ignores_a_retry_after_in_the_body`; the expected duplication flag stated in section 3 | engineering |
| Tester pass | tester | Mutant E (cap threshold `>= self.max_wait.as_secs_f64()` replaced by `>= 1.0`) survives: no test has an upper bound on a header wait | gap on the delivery-timing path; ledger row, owner approval pending (an upper bound needs a load margin the owner should weigh) | engineering |
| Architect review | architect | The 3j41 ledger row for M6 said the closing test asserts "the short wait" (backwards) | row removed; new row written for E | engineering |

Mutants: M6, the constant hint `|_| Some(0.05)` and the header-ignored mutant are killed by the new test (the constant hint also fails two existing header tests); M1b (fallback `.min`) and E (cap threshold) survive and are ledgered. Developer: baseline 91 tests, 92 after; cs `tests/slack/rest.rs` 6.69 to 6.49 (the expected duplication finding, one test copying its neighbour's setup, deliberately not refactored here). Architect fresh checks under the memory guard: `cargo test --test slack` 92 passed, clippy and `cargo fmt --check` clean, `git diff --check` clean. Tag: the added test is `engineering`; no `cs-driven` change.
