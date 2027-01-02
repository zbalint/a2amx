//! Consent prompts and escape notices for grants.

use crate::wire::GrantReason;

use super::table::Grant;

/// Render the project-specific consent question.
pub fn consent_question(project: &std::path::Path) -> String {
    format!(
        "Accept these for auto mode in this project ({})? [y/N] ",
        project.display()
    )
}

/// Render the refusal shown when auto grants are not accepted.
pub fn consent_refusal(new: &[GrantReason]) -> String {
    let names = new
        .iter()
        .map(|entry| entry.grant.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "auto confinement would open: {names}; run a2amx team up on a terminal to accept them, or pass --yes for this run"
    )
}

/// Render the grant reasons and exposure text shown before auto-grant consent.
pub fn consent_lines(new: &[GrantReason], rows: &[Grant]) -> String {
    let mut output = String::new();
    for entry in new {
        output.push_str(&entry.grant);
        output.push_str(": ");
        output.push_str(&entry.reason);
        if let Some(row) = rows.iter().find(|row| row.name == entry.grant) {
            output.push_str(" (");
            output.push_str(row.exposes);
            output.push(')');
            if let Some(escape) = row.escape {
                output.push_str("\n  can escape: ");
                output.push_str(escape);
            }
        }
        output.push('\n');
    }
    output
}

/// Render escape warnings for grants that are already present in a session plan.
pub fn escape_notice(session: &str, grants: &[String], rows: &[Grant]) -> Vec<String> {
    grants
        .iter()
        .filter_map(|name| {
            rows.iter()
                .find(|row| row.name == name && row.escape.is_some())
                .and_then(|row| {
                    row.escape.map(|escape| {
                        format!("session {session}: grant {name} can escape: {escape}")
                    })
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_refusal_names_grants_in_order_and_hints_yes() {
        let new = vec![
            GrantReason {
                grant: "cache".to_owned(),
                reason: "cache files".to_owned(),
            },
            GrantReason {
                grant: "cargo".to_owned(),
                reason: "Cargo files".to_owned(),
            },
        ];

        assert_eq!(
            consent_refusal(&new),
            "auto confinement would open: cache, cargo; run a2amx team up on a terminal to accept them, or pass --yes for this run"
        );
    }
}
