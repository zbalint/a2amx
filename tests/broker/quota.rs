use super::*;

async fn quota_for(admin: &mut Client, id: &str) -> Option<a2amx::wire::QuotaInfo> {
    match admin.request(Request::List).await.unwrap() {
        Response::Sessions { sessions } => sessions
            .into_iter()
            .find(|session| session.id == id)
            .and_then(|session| session.quota),
        other => panic!("unexpected list response: {other:?}"),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn window(left: u8, resets_at: u64) -> Option<QuotaWindow> {
    Some(QuotaWindow { left, resets_at })
}

async fn report(
    client: &mut Client,
    five_hour: Option<QuotaWindow>,
    weekly: Option<QuotaWindow>,
) -> Response {
    client
        .request(Request::ReportQuota { five_hour, weekly })
        .await
        .unwrap()
}

async fn claude_session_reporting_quota(
    admin: &mut Client,
    dir: &Path,
    first_reset: u64,
) -> (String, Client) {
    let (id, _token, mut client) = session(admin, dir, Some("agent-claude"), Harness::Claude).await;
    assert_eq!(
        report(
            &mut client,
            window(77, first_reset),
            window(59, first_reset),
        )
        .await,
        Response::Ok
    );
    (id, client)
}

#[tokio::test]
async fn a_session_quota_report_is_stored_and_overrides_the_screen_quota() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let first_reset = unix_now() + 3600;
    let (claude_id, _claude) =
        claude_session_reporting_quota(&mut admin, dir.path(), first_reset).await;
    let quota = quota_for(&mut admin, &claude_id)
        .await
        .expect("stored quota");
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(59));

    let (screen_id, mut screen) = screen_session(&mut admin, dir.path()).await;
    assert_eq!(
        report(
            &mut screen,
            window(66, first_reset),
            window(44, first_reset),
        )
        .await,
        Response::Ok
    );
    let screen_quota = quota_for(&mut admin, &screen_id)
        .await
        .expect("screen quota");
    assert_eq!(screen_quota.five_hour_left, Some(66));
    assert_eq!(screen_quota.weekly_left, Some(44));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn malformed_quota_reports_are_rejected_and_leave_the_stored_quota_alone() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let now = unix_now();
    let first_reset = now + 3600;
    let (claude_id, mut claude) =
        claude_session_reporting_quota(&mut admin, dir.path(), first_reset).await;

    assert!(matches!(
        report(&mut admin, None, None).await,
        Response::Error { .. }
    ));
    assert!(matches!(
        report(&mut claude, window(101, first_reset), None).await,
        Response::Error { .. }
    ));
    assert!(matches!(
        report(&mut claude, window(40, now + 691200 + 120), None).await,
        Response::Error { .. }
    ));

    let quota = quota_for(&mut admin, &claude_id)
        .await
        .expect("stored quota");
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(59));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_partial_quota_report_merges_and_an_expired_window_is_dropped() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let now = unix_now();
    let first_reset = now + 3600;
    let second_reset = now + 3601;
    let (claude_id, mut claude) =
        claude_session_reporting_quota(&mut admin, dir.path(), first_reset).await;

    assert_eq!(
        report(&mut claude, None, window(55, second_reset)).await,
        Response::Ok
    );
    let quota = quota_for(&mut admin, &claude_id)
        .await
        .expect("stored quota");
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(55));

    assert_eq!(
        report(&mut claude, window(77, now - 1), window(59, second_reset)).await,
        Response::Ok
    );
    let quota = quota_for(&mut admin, &claude_id)
        .await
        .expect("weekly quota");
    assert_eq!(quota.five_hour_left, None);
    assert_eq!(quota.weekly_left, Some(59));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_omp_quota_report_is_accepted_but_never_listed() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let first_reset = unix_now() + 3600;
    let (omp_id, _omp_token, mut omp) =
        session(&mut admin, dir.path(), Some("agent-omp"), Harness::Omp).await;

    assert_eq!(
        report(&mut omp, window(20, first_reset), window(30, first_reset)).await,
        Response::Ok
    );
    assert_eq!(quota_for(&mut admin, &omp_id).await, None);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn quota_window_errors_name_the_rule_and_keep_check_order() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let soon = unix_now() + 3600;
    let far = u64::MAX;
    let (_, _, mut claude) = session(
        &mut admin,
        dir.path(),
        Some("agent-claude"),
        Harness::Claude,
    )
    .await;

    assert_eq!(
        report(&mut claude, window(101, far), None).await,
        Response::Error {
            message: "quota left must be at most 100".into(),
        }
    );
    assert_eq!(
        report(&mut claude, window(40, far), window(101, soon)).await,
        Response::Error {
            message: "quota reset is too far in the future".into(),
        }
    );
    assert_eq!(
        report(&mut claude, None, window(101, soon)).await,
        Response::Error {
            message: "quota left must be at most 100".into(),
        }
    );
    assert_eq!(
        report(&mut claude, None, window(40, far)).await,
        Response::Error {
            message: "quota reset is too far in the future".into(),
        }
    );
    assert_eq!(
        report(&mut admin, window(101, soon), None).await,
        Response::Error {
            message: "report_quota needs a session token".into(),
        }
    );
    daemon.shutdown().await.unwrap();
}

#[test]
fn quota_window_bounds_are_inclusive() {
    let now = 1_000_000;
    assert_eq!(
        a2amx::daemon::validate_quota_windows(
            [window(100, now + 691_200), window(100, now + 691_200)],
            now,
        ),
        Ok(())
    );
    assert_eq!(
        a2amx::daemon::validate_quota_windows([window(101, now), None], now),
        Err("quota left must be at most 100")
    );
    assert_eq!(
        a2amx::daemon::validate_quota_windows([window(40, now + 691_201), None], now),
        Err("quota reset is too far in the future")
    );
    assert_eq!(
        a2amx::daemon::validate_quota_windows([None, window(40, now + 691_201)], now),
        Err("quota reset is too far in the future")
    );
    assert_eq!(
        a2amx::daemon::validate_quota_windows([window(40, u64::MAX), None], u64::MAX - 1),
        Ok(())
    );
}

#[tokio::test]
async fn quota_report_at_the_reset_limit_is_accepted() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut claude) = session(
        &mut admin,
        dir.path(),
        Some("agent-claude"),
        Harness::Claude,
    )
    .await;
    let at_limit = unix_now() + 691_200;
    assert_eq!(
        report(&mut claude, window(100, at_limit), window(100, at_limit)).await,
        Response::Ok
    );
    daemon.shutdown().await.unwrap();
}
