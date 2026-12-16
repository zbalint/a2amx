use super::*;

mod calls;
mod channels;
mod identifiers;
mod rate_limit;
mod send;

#[test]
fn debug_output_redacts_the_token() {
    let config = SlackConfig::new(
        "xoxb-secret-token".into(),
        "xapp-secret-token".into(),
        "T12345678".into(),
    );
    let debug = format!("{config:?}");
    assert!(!debug.contains("xoxb-secret-token"));
    assert!(!debug.contains("xapp-secret-token"));
    assert_eq!(debug.matches("<redacted>").count(), 2);
}
