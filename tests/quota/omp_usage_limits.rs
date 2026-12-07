use super::*;

/// The quota parsed from one provider report that holds exactly these limits.
fn parse_limits(limits: &str) -> Option<QuotaInfo> {
    let json =
        format!(r#"{{"reports":[{{"provider":"fictional-provider","limits":[{limits}]}}]}}"#);
    quota::parse_omp_usage(&json)?.remove("fictional-provider")
}

fn left(five_hour_left: Option<u8>, weekly_left: Option<u8>) -> Option<QuotaInfo> {
    Some(QuotaInfo {
        five_hour_left,
        weekly_left,
        ..Default::default()
    })
}

#[test]
fn a_limit_missing_a_field_is_skipped_and_the_others_are_kept() {
    let weekly = r#"{"window":{"id":"7d"},"amount":{"remainingFraction":0.5}}"#;
    for broken in [
        r#"{"amount":{"remainingFraction":0.2}}"#,
        r#"{"window":{"id":"5h"}}"#,
        r#"{"window":{},"amount":{"remainingFraction":0.2}}"#,
        r#"{"window":{"id":"5h"},"amount":{}}"#,
    ] {
        assert_eq!(
            parse_limits(&format!("{broken},{weekly}")),
            left(None, Some(50)),
            "{broken}"
        );
    }
}

#[test]
fn only_the_5h_and_7d_ids_name_a_window() {
    let five_hour = r#"{"window":{"id":"5h"},"amount":{"remainingFraction":0.3}}"#;
    for id in ["weekly", "5H", "1h"] {
        // Lower than the 5h value: an accepted id would win the lowest-percent merge and show.
        let other = format!(r#"{{"window":{{"id":"{id}"}},"amount":{{"remainingFraction":0.1}}}}"#);
        assert_eq!(
            parse_limits(&format!("{five_hour},{other}")),
            left(Some(30), None),
            "{id}"
        );
    }
}

#[test]
fn the_lowest_percent_of_a_window_wins_in_either_order() {
    for (first, second) in [("0.4", "0.85"), ("0.85", "0.4")] {
        let limits = |id: &str| {
            format!(
                r#"{{"window":{{"id":"{id}"}},"amount":{{"remainingFraction":{first}}}}},
                {{"window":{{"id":"{id}"}},"amount":{{"remainingFraction":{second}}}}}"#
            )
        };
        assert_eq!(parse_limits(&limits("5h")), left(Some(40), None));
        assert_eq!(parse_limits(&limits("7d")), left(None, Some(40)));
    }
}
