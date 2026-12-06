#![allow(clippy::expect_used, clippy::unwrap_used)]

use a2amx::gateway::{MAX_CHAT_CHARS, split_message};
use proptest::prelude::*;

#[test]
fn split_message_uses_newline_then_space_and_never_splits_scalars() {
    assert_eq!(split_message("one\ntwo three", 7), ["one", "two", "three"]);
    assert_eq!(split_message("abcdefghij", 5), ["abcde", "fghij"]);
    let text = "é".repeat(MAX_CHAT_CHARS + 1);
    let pieces = split_message(&text, MAX_CHAT_CHARS);
    assert_eq!(pieces.len(), 2);
    assert!(
        pieces
            .iter()
            .all(|piece| piece.chars().count() <= MAX_CHAT_CHARS)
    );
    assert_eq!(pieces.concat(), text);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn split_message_preserves_non_whitespace_chars(
        text in "[\\u{0}-\\u{10ffff}]{0,300}",
        max_chars in 1usize..=80,
    ) {
        let pieces = split_message(&text, max_chars);
        prop_assert!(pieces.iter().all(|piece| !piece.is_empty()));
        prop_assert!(pieces.iter().all(|piece| piece.chars().count() <= max_chars));
        let input_non_whitespace: String = text.chars().filter(|character| !character.is_whitespace()).collect();
        let output_non_whitespace: String = pieces.iter().flat_map(|piece| piece.chars()).filter(|character| !character.is_whitespace()).collect();
        prop_assert_eq!(output_non_whitespace, input_non_whitespace);
    }
}

#[test]
fn split_message_prefers_a_newline_over_a_later_space() {
    assert_eq!(split_message("a b\nc d", 5), ["a b", "c d"]);
}

#[test]
fn split_message_does_not_cut_at_window_start() {
    assert_eq!(split_message("\nab cd", 4), ["\nab ", "cd"]);
}

#[test]
fn split_message_does_not_search_the_final_window() {
    assert_eq!(split_message("ab cd", 5), ["ab cd"]);
}

#[test]
fn split_message_with_a_zero_limit_returns_no_pieces() {
    assert!(split_message("abc", 0).is_empty());
}
