//! What a name, host, interval or message body may contain.

use anyhow::bail;
use std::time::Duration;

use super::{
    HEARTBEAT_MAX, MAX_MESSAGE_BYTES, MAX_SUBJECT_BYTES, MessageError, SYSTEM_SENDER, code,
    valid_dns_label,
};

pub fn validate_role(role: &str) -> anyhow::Result<()> {
    if role.is_empty() {
        bail!("role must not be empty");
    }
    if role.chars().count() > 64 {
        bail!("role must be at most 64 characters");
    }
    if role.chars().any(char::is_control) {
        bail!("role must not contain control characters");
    }
    if role.trim() != role {
        bail!("role must not have leading or trailing whitespace");
    }
    Ok(())
}

pub fn validate_name(name: &str) -> anyhow::Result<()> {
    if !valid_dns_label(name) {
        bail!("invalid name {name:?}: expected [a-z0-9][a-z0-9-]{{0,62}}");
    }
    let reserved_session_id = name.starts_with('s')
        && name.len() > 1
        && name.as_bytes()[1..].iter().all(u8::is_ascii_digit);
    if name == SYSTEM_SENDER {
        bail!("invalid name {name:?}: reserved for the daemon");
    }
    if reserved_session_id {
        bail!("invalid name {name:?}: reserved for session ids (s[0-9]+)");
    }
    Ok(())
}

pub fn validate_reset_steps(steps: &[String]) -> anyhow::Result<()> {
    if steps.len() > 8 {
        bail!("reset sequence has at most 8 steps");
    }
    for (index, step) in steps.iter().enumerate() {
        if !step.starts_with('/') {
            bail!("reset step {} must start with '/'", index + 1);
        }
        if step.len() > 200 {
            bail!("reset step {} is at most 200 bytes", index + 1);
        }
        if step.chars().any(char::is_control) {
            bail!(
                "reset step {} must not contain control characters",
                index + 1
            );
        }
    }
    Ok(())
}

pub fn validate_host(host: &str) -> anyhow::Result<()> {
    if !valid_dns_label(host) {
        bail!("invalid host {host:?}: expected [a-z0-9][a-z0-9-]{{0,62}}");
    }
    Ok(())
}

fn interval_error(label: &str, value: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "invalid {label} {value:?}: expected a number followed by s, m or h, from 1s to 24h"
    )
}

pub fn parse_interval(value: &str, label: &str) -> anyhow::Result<Duration> {
    const UNITS: [(&str, u64); 3] = [("s", 1), ("m", 60), ("h", 60 * 60)];
    let invalid = || interval_error(label, value);
    let (number, multiplier) = UNITS
        .iter()
        .find_map(|&(suffix, mult)| value.strip_suffix(suffix).map(|n| (n, mult)))
        .ok_or_else(invalid)?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    let number = number.parse::<u64>().map_err(|_| invalid())?;
    let seconds = number.checked_mul(multiplier).ok_or_else(invalid)?;
    if !(1..=HEARTBEAT_MAX.as_secs()).contains(&seconds) {
        return Err(invalid());
    }
    Ok(Duration::from_secs(seconds))
}

/// The range check of `parse_interval` for a value already in seconds; the error text is the one `parse_interval` gives for `"{seconds}s"`.
pub fn interval_from_seconds(seconds: u64, label: &str) -> anyhow::Result<Duration> {
    if (1..=HEARTBEAT_MAX.as_secs()).contains(&seconds) {
        Ok(Duration::from_secs(seconds))
    } else {
        Err(interval_error(label, &format!("{seconds}s")))
    }
}

fn invalid(code: &'static str, message: impl Into<String>) -> MessageError {
    MessageError::new(code, message)
}

fn is_disallowed_control(character: char) -> bool {
    character.is_control() && !matches!(character, '\n' | '\t')
}

fn validate_body_content(message: &str) -> std::result::Result<(), MessageError> {
    if message.chars().any(is_disallowed_control) {
        return Err(invalid(
            code::INVALID_CONTENT,
            "message contains a disallowed control character",
        ));
    }
    if message.contains("</a2amx-message>") {
        return Err(invalid(
            code::INVALID_CONTENT,
            "message contains the envelope terminator",
        ));
    }
    const OPENING_TAG: &[u8] = b"<a2amx-message";
    if message
        .as_bytes()
        .windows(OPENING_TAG.len())
        .any(|window| window.eq_ignore_ascii_case(OPENING_TAG))
    {
        return Err(invalid(
            code::INVALID_CONTENT,
            "message contains an envelope opening tag (write it without the leading <)",
        ));
    }
    Ok(())
}

pub fn validate_message(subject: &str, message: &str) -> std::result::Result<(), MessageError> {
    if subject.is_empty() {
        return Err(invalid(code::INVALID_CONTENT, "subject must not be empty"));
    }
    if message.is_empty() {
        return Err(invalid(code::INVALID_CONTENT, "message must not be empty"));
    }
    if subject.len() > MAX_SUBJECT_BYTES {
        return Err(invalid(code::TOO_LARGE, "subject exceeds the byte limit"));
    }
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(invalid(code::TOO_LARGE, "message exceeds the byte limit"));
    }
    if subject.chars().any(char::is_control) {
        return Err(invalid(
            code::INVALID_CONTENT,
            "subject contains a control character",
        ));
    }
    validate_body_content(message)
}

/// Drop control characters other than newlines and tabs, without truncating.
pub fn sanitize_draft(text: &str) -> String {
    text.chars()
        .filter(|character| !is_disallowed_control(*character))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messaging::HUMAN_SESSION;

    #[test]
    fn heartbeat_interval_accepts_units_and_rejects_invalid_ranges() {
        for (value, seconds) in [("90s", 90), ("30m", 1800), ("2h", 7200), ("24h", 86400)] {
            assert_eq!(
                parse_interval(value, "heartbeat").unwrap(),
                Duration::from_secs(seconds)
            );
        }
        for value in [
            "0s",
            "25h",
            "30",
            "m",
            "1d",
            "-5m",
            "+1s",
            "1.5s",
            " 1s",
            "18446744073709551615h",
            "18446744073709551616s",
            "1é",
        ] {
            assert_eq!(
                parse_interval(value, "heartbeat").unwrap_err().to_string(),
                format!(
                    "invalid heartbeat {value:?}: expected a number followed by s, m or h, from 1s to 24h"
                )
            );
        }
    }

    #[test]
    fn activity_interval_errors_include_direction_label() {
        assert_eq!(
            parse_interval("25h", "activity working_after")
                .unwrap_err()
                .to_string(),
            "invalid activity working_after \"25h\": expected a number followed by s, m or h, from 1s to 24h"
        );
    }

    #[test]
    fn human_session_name_is_not_a_valid_agent_name() {
        assert!(validate_name(HUMAN_SESSION).is_err());
    }
}
