use super::*;

fn assert_id_cases(check: fn(&str) -> bool, cases: &[(String, bool)]) {
    for (id, expected) in cases {
        assert_eq!(check(id), *expected, "{id:?}");
    }
}

#[test]
fn valid_id_and_valid_channel_id_boundaries() {
    let mut id_cases = Vec::new();
    for prefix in ['T', 'U', 'W'] {
        id_cases.push((format!("{prefix}1234567"), false)); // 8
        id_cases.push((format!("{prefix}12345678"), true)); // 9
        id_cases.push((format!("{prefix}{}", "A".repeat(19)), true)); // 20
        id_cases.push((format!("{prefix}{}", "A".repeat(20)), false)); // 21
    }
    id_cases.extend([
        ("C12345678".into(), false),
        ("t12345678".into(), false),
        ("T1234-678".into(), false),
        ("123456789012345678".into(), false),
    ]);
    assert_id_cases(valid_id, &id_cases);

    let channel_cases = [
        ("C1234567".into(), false),              // 8
        ("C12345678".into(), true),              // 9
        (format!("C{}", "9".repeat(19)), true),  // 20
        (format!("C{}", "9".repeat(20)), false), // 21
        ("U12345678".into(), false),
        ("c12345678".into(), false),
        ("C1234-678".into(), false),
        ("123456789012345678".into(), false),
    ];
    assert_id_cases(valid_channel_id, &channel_cases);
}

#[test]
fn valid_ids_reject_lower_case_letters_after_the_prefix() {
    assert_id_cases(
        valid_id,
        &[("T1234567a".into(), false), ("T12345a67890".into(), false)],
    );
    assert_id_cases(
        valid_channel_id,
        &[("C1234567a".into(), false), ("C12345a67890".into(), false)],
    );
}
