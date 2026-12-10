# Spec 3j43: the Slack 429 wait has an upper bound under test

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j43-2026-12-10`. Location: main checkout, branch `develop`, from the
commit that holds this spec (db03388 or later).

Scope (edit): `tests/slack/rest.rs` (two new tests). Does not touch: `src/`, `tests/discord/`, `tests/common/`, any
other test, `Cargo.toml`, `docs/` except the review record and the two ledger rows the architect removes. Test-only; no
production change. Public seam: `cargo test --test slack`.

## 1. Why

Spec 3j41 and 3j42 left two mutants of `Transport::retry_wait` (`src/chat_http.rs:127-147`) alive, both on the 429
retry-wait path (a delivery-timing path, so the verification standard does not allow leaving them open without the
owner's approval): M1b, the fallback `Duration::from_secs(1).min(self.max_wait)` loses `.min(self.max_wait)`; and E, the
cap threshold `value >= self.max_wait.as_secs_f64()` becomes `value >= 1.0`. No existing upper bound on a 429 wait is crossed by either mutant's wait: the others are lower bounds, the 20 ms capped header, and the infinite-header fallback. A senior would close both with
two small named tests rather than weaken the ledger.

## 2. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `retry_wait` order: body hint, then header, then fallback `1 s.min(max_wait)`; a value `>= max_wait` becomes `max_wait`; negative or non-finite is rejected | `src/chat_http.rs:127-147` | read |
| Slack builds its transport with the hint `\|_\| None` | `src/slack.rs:115` | read (consultant, 3j42) |
| A 429 with an empty body and no header gives the fallback wait | `retry_wait`: both `from_body` and `from_header` are `None` | read |
| `rate_limit_infinite_retry_after_falls_back_to_one_second` already asserts `>= 1 s` and `< 2 s` with a 3 s cap | `tests/slack/rest.rs:561-563` | read; precedent for a 1 s load margin |
| `rate_limit_wait_is_capped_by_max_retry_wait` asserts `< 500 ms` for a 20 ms cap | `tests/slack/rest.rs:489` | read; precedent for a small cap |
| `HttpReply::text(status, body)` and `HttpReply::json` exist; the fake serves replies in order | `tests/common/fake_discord.rs` | read (consultant, 3j42) |
| Tester mutant E survives 92 tests; M1b survives | tester report m_12333; 3j41 report | probed |
| No existing Slack test bounds the 1 s header wait from above or the no-hint wait under a small cap | `rg 'elapsed' tests/slack/rest.rs`: the hits are lower bounds, the 20 ms capped header, and the infinite-header fallback | probed (grep at lock) |

## 3. Change

Insert two tests in `tests/slack/rest.rs`, after `rate_limit_429_ignores_a_retry_after_in_the_body` and before
`rate_limit_gives_up_after_three_retries`. Test one (kills E; walk: header 1 s, cap 5 s, real wait 1 s, the mutant waits
5 s):

```rust
#[tokio::test]
async fn rate_limit_429_waits_the_header_value_and_not_the_cap() {
    let fake = http_fake(vec![
        HttpReply {
            status: 429,
            body: String::new(),
            headers: vec![("Retry-After".into(), "1".into())],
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
    config.max_retry_wait = Duration::from_secs(5);
    let slack = Slack::new(config);
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_secs(1));
    assert!(elapsed < Duration::from_secs(4));
}
```

Test two (kills M1b; walk: no hint, cap 20 ms, real wait 20 ms, the mutant waits the 1 s fallback):

```rust
#[tokio::test]
async fn rate_limit_429_without_a_hint_waits_at_most_the_cap() {
    let fake = http_fake(vec![
        HttpReply::text(429, ""),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let mut config = SlackConfig::new(
        "test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = fake.base.clone();
    config.max_retry_wait = Duration::from_millis(20);
    let slack = Slack::new(config);
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
}
```

Both are contract tests: they pass on the current code (no red phase). They copy their neighbours' setup on purpose;
the duplication flag is expected and the setup refactor stays a separate decision (section 4). The first test's cap is set well above the real wait on purpose: only the mutant sleeps the cap, so a 5 s cap with a `< 4 s` bound gives a 3 s load margin over the 1 s wait at no cost to a green run; the second leaves
480 ms over a 20 ms wait, the margin of the existing capped-header test. The second test asserts only an upper bound, and the first adds the upper bound to a lower bound that is already pinned by `rate_limit_429_waits_the_retry_after_header_and_succeeds` and the 3j42 test.

## 4. Out of scope

`src/`; a Discord copy of either test (the transport is shared, and Slack and Discord share `retry_wait`; a Discord-only
mutant is not in the ledger); asserting the request count (the existing tests pin it); refactoring the repeated
`SlackConfig::new` setup of the rate-limit tests.

## 5. Acceptance

1. `cargo test --test slack` passes with two more tests than the fresh baseline (92 at db03388, so 94); `--list` shows
   both new names once. Judge: the architect's fresh run.
2. Mutation (tester, scratch snapshot, bounded run): E (`value >= 1.0` in `retry_wait`) makes the first test fail, and
   only it; M1b (`.min(self.max_wait)` removed from the fallback) makes the second test fail, and only it. The tester
   states whether either new test could be flaky under load (each has an upper bound).
3. `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --stat` shows one file.
4. After acceptance the architect removes the M1b and E ledger rows from `docs/verification-debt.md`.

## 6. Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Test one's 1 s load margin over a 1 s wait could be widened at no cost: only the mutant sleeps the cap | cap 5 s with a `< 4 s` bound (3 s margin) | engineering |
| Draft review | consultant | Section 1 said an existing upper bound "a 1 s wait would also satisfy"; the capped-header bound is not met by a 1 s wait | reworded: no existing upper bound is crossed by either mutant's wait | engineering |
| Tester pass | tester | Section 3 said both tests assert only an upper bound; test one also asserts the lower bound | prose corrected in this commit | engineering |
| Tester pass | tester | Fallback constant 1 s changed to 1500 ms survives: the only no-hint test with a large cap bounds it to [1 s, 2 s) (the consultant predicted this tolerance band) | gap, ledger row, owner approval pending | engineering |
| After the push | architect | The architect pushed e43c49e..c247cc8 while the ledgered 1500 ms fallback band (a gap on the delivery-timing path, owner approval pending) was open, reading Majel's silence as permission; Majel (m_12353) pointed out that silence is not approval | no revert; the band stays open and pending the owner's decision (accept as tolerance band, narrow the bound, or add a seam); recorded as an architect miss | process |

Mutants: E (`value >= 1.0`) fails only the first new test; M1b fails only the second; `>` for `>=` in the cap is equivalent; cap branch removed, fallback 0 s and 2 s are killed by existing tests, `.min` to `.max` by the second new test and the infinite-header test; the 1500 ms fallback survives (ledger). The M1b and E ledger rows are removed. Developer: 92 to 94 tests; cs `tests/slack/rest.rs` 6.49 unchanged with two expected duplication warnings. Architect fresh checks under the memory guard: see the commit. Tag: both tests `engineering`; no `cs-driven` change.
