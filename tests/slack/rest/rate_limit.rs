use super::*;

fn slack_with_max_retry_wait(fake: &HttpFake, wait: Duration) -> Slack {
    let mut config = slack_config(fake);
    config.max_retry_wait = wait;
    Slack::new(config)
}

async fn elapsed_sending_after(limited: HttpReply, cap: Duration) -> Duration {
    let fake = http_fake(vec![limited, HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_with_max_retry_wait(&fake, cap);
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    let elapsed = started.elapsed();
    assert_eq!(fake.requests.lock().unwrap().len(), 2);
    elapsed
}

#[tokio::test]
async fn rate_limit_429_waits_the_retry_after_header_and_succeeds() {
    let elapsed = elapsed_sending_after(rate_limited(Some("1")), Duration::from_secs(2)).await;
    assert!(elapsed >= Duration::from_secs(1));
}

#[tokio::test]
async fn rate_limit_wait_is_capped_by_max_retry_wait() {
    let elapsed = elapsed_sending_after(rate_limited(Some("10")), Duration::from_millis(20)).await;
    assert!(elapsed < Duration::from_millis(500));
}

#[tokio::test]
async fn rate_limit_429_ignores_a_retry_after_in_the_body() {
    let limited = HttpReply {
        status: 429,
        body: json!({"retry_after": 0.05}).to_string(),
        headers: vec![("Retry-After".into(), "2".into())],
        silent: false,
    };
    let elapsed = elapsed_sending_after(limited, Duration::from_secs(3)).await;
    assert!(elapsed >= Duration::from_secs(2));
}

#[tokio::test]
async fn rate_limit_429_waits_the_header_value_and_not_the_cap() {
    let elapsed = elapsed_sending_after(rate_limited(Some("1")), Duration::from_secs(5)).await;
    assert!(elapsed >= Duration::from_secs(1));
    assert!(elapsed < Duration::from_secs(4));
}

#[tokio::test]
async fn rate_limit_429_without_a_hint_waits_at_most_the_cap() {
    let elapsed = elapsed_sending_after(rate_limited(None), Duration::from_millis(20)).await;
    assert!(elapsed < Duration::from_millis(500));
}

#[tokio::test]
async fn rate_limit_gives_up_after_three_retries() {
    let fake = http_fake(vec![
        rate_limited(None),
        rate_limited(None),
        rate_limited(None),
        rate_limited(None),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_millis(10));
    assert_eq!(
        slack.send("C12345678", "hi").await,
        Err(SlackError::Status(429))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn rate_limit_infinite_retry_after_falls_back_to_one_second() {
    let elapsed = elapsed_sending_after(rate_limited(Some("inf")), Duration::from_secs(3)).await;
    assert!(elapsed >= Duration::from_secs(1));
    assert!(elapsed < Duration::from_secs(2));
}
