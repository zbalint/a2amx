use a2amx::picker::{PickerAction, PickerParser};

#[track_caller]
fn assert_feeds(parser: &mut PickerParser, steps: &[(&[u8], bool, Vec<PickerAction>)]) {
    for (i, (bytes, alone, expected)) in steps.iter().enumerate() {
        assert_eq!(
            parser.feed(bytes, *alone),
            *expected,
            "step {i}: bytes={bytes:?}"
        );
    }
}

#[test]
fn parser_maps_picker_keys_and_retains_split_sequences() {
    let sequences = [
        (b"\x1b[H".as_slice(), PickerAction::Home),
        (b"\x1bOH".as_slice(), PickerAction::Home),
        (b"\x1b[1~".as_slice(), PickerAction::Home),
        (b"\x1b[F".as_slice(), PickerAction::End),
        (b"\x1bOF".as_slice(), PickerAction::End),
        (b"\x1b[4~".as_slice(), PickerAction::End),
        (b"\x1b[5~".as_slice(), PickerAction::Page(-1)),
        (b"\x1b[6~".as_slice(), PickerAction::Page(1)),
    ];

    for (sequence, expected) in sequences {
        let mut parser = PickerParser::default();
        let mut actions = Vec::new();
        for byte in sequence {
            actions.extend(parser.feed(&[*byte], false));
        }
        assert_eq!(actions, vec![expected], "sequence={sequence:?}");
    }

    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1b[5", false), Vec::<PickerAction>::new());
    assert_eq!(parser.feed(b"~", false), vec![PickerAction::Page(-1)]);
}

#[test]
fn parser_preserves_existing_keys_and_recovers_from_unknown_sequences() {
    let mut parser = PickerParser::default();
    assert_feeds(
        &mut parser,
        &[
            (b"\x1b[A", false, vec![PickerAction::Move(-1)]),
            (b"j", false, vec![PickerAction::Move(1)]),
            (b"\r", false, vec![PickerAction::Select]),
            (b"\x1b[9~", false, vec![]),
            (b"j", false, vec![PickerAction::Move(1)]),
        ],
    );
}

#[test]
fn parser_maps_an_alone_escape_to_cancel() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(&[0x1b], true), vec![PickerAction::Cancel]);
}

#[test]
fn parser_maps_normal_q_to_cancel() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"q", false), vec![PickerAction::Cancel]);
}

#[test]
fn parser_maps_normal_k_to_move_up() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"k", false), vec![PickerAction::Move(-1)]);
}

#[test]
fn parser_maps_csi_down_to_move_down() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1b[B", false), vec![PickerAction::Move(1)]);
}

#[test]
fn parser_maps_ss3_up_to_move_up() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1bOA", false), vec![PickerAction::Move(-1)]);
}

#[test]
fn parser_maps_ss3_down_to_move_down() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1bOB", false), vec![PickerAction::Move(1)]);
}

#[test]
fn parser_drops_unmapped_normal_bytes() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"x\t", false), Vec::<PickerAction>::new());
}

#[test]
fn parser_unknown_three_byte_escape_swallows_the_next_byte() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1b[Zj", false), Vec::<PickerAction>::new());
}

#[test]
fn parser_handles_text_after_a_pending_escape() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1bj", false), vec![PickerAction::Move(1)]);
}

#[test]
fn parser_maps_fold_filter_and_filter_text_keys() {
    let mut parser = PickerParser::default();
    assert_feeds(
        &mut parser,
        &[
            (b" ", false, vec![PickerAction::Toggle]),
            (b"h", false, vec![PickerAction::Fold]),
            (b"l", false, vec![PickerAction::Unfold]),
            (b"/", false, vec![PickerAction::StartFilter]),
            (b"\x1b[D", false, vec![PickerAction::Fold]),
            (b"\x1b[C", false, vec![PickerAction::Unfold]),
            (b"\x1bOD", false, vec![PickerAction::Fold]),
            (b"\x1bOC", false, vec![PickerAction::Unfold]),
        ],
    );

    parser.set_filter_mode(true);
    for byte in *b"qjkhl/x " {
        assert_eq!(parser.feed(&[byte], false), vec![PickerAction::Char(byte)]);
    }
    assert_feeds(
        &mut parser,
        &[
            (&[0x7f], false, vec![PickerAction::Backspace]),
            (&[0x08], false, vec![PickerAction::Backspace]),
            (b"\r", false, vec![PickerAction::Select]),
            (b"\x1b[A", false, vec![PickerAction::Move(-1)]),
            (b"\x1b", true, vec![PickerAction::Cancel]),
            (b"\x1bb", false, vec![PickerAction::Char(b'b')]),
        ],
    );

    parser.set_filter_mode(false);
    assert_feeds(
        &mut parser,
        &[
            (b"\x1bj", false, vec![PickerAction::Move(1)]),
            (b"\x1b[A", false, vec![PickerAction::Move(-1)]),
        ],
    );
}

#[test]
fn parser_handles_split_escape_restart_and_escape_alone_reset() {
    let mut parser = PickerParser::default();
    assert_feeds(
        &mut parser,
        &[
            (b"\x1b", false, vec![]),
            (b"[", false, vec![]),
            (b"A", false, vec![PickerAction::Move(-1)]),
            (b"\x1b[", false, vec![]),
            (b"A", false, vec![PickerAction::Move(-1)]),
            (b"\x1bx", false, vec![]),
            (b"\x1b\x1b[A", false, vec![PickerAction::Move(-1)]),
            (b"\x1b[\x1b[A", false, vec![]),
            (b"\x1b[5x", false, vec![]),
            (b"j", false, vec![PickerAction::Move(1)]),
            (b"\x1b", false, vec![]),
            (b"\x1b", true, vec![PickerAction::Cancel]),
            (b"[A", false, vec![]),
            (
                b"jk\r",
                false,
                vec![
                    PickerAction::Move(1),
                    PickerAction::Move(-1),
                    PickerAction::Select,
                ],
            ),
        ],
    );

    parser.set_filter_mode(true);
    assert_eq!(
        parser.feed(&[0x1f, 0x20, 0x7e, 0x80], false),
        vec![PickerAction::Char(0x20), PickerAction::Char(0x7e)]
    );
}

#[test]
fn parser_escape_while_three_bytes_pending_clears_buffer_instead_of_restarting() {
    let mut parser = PickerParser::default();
    assert_eq!(parser.feed(b"\x1b[Z", false), Vec::<PickerAction>::new());
    assert_eq!(parser.feed(b"\x1b", false), Vec::<PickerAction>::new());
    assert_eq!(parser.feed(b"j", false), vec![PickerAction::Move(1)]);
}

#[test]
fn parser_drops_the_keys_next_to_the_mapped_keys() {
    for byte in *b"\nHJKLQZ" {
        let mut parser = PickerParser::default();
        assert_eq!(
            parser.feed(&[byte], false),
            Vec::<PickerAction>::new(),
            "byte={byte:?}"
        );
    }

    for seq in [b"\x1b[2~".as_slice(), b"\x1b[3~", b"\x1b[7~", b"\x1b[8~"] {
        let mut parser = PickerParser::default();
        assert_feeds(
            &mut parser,
            &[
                (seq, false, vec![]),
                (b"j", false, vec![PickerAction::Move(1)]),
            ],
        );
    }
}
