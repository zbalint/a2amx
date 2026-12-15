use a2amx::picker::{PickerAction, scroll_into_view, target};

#[test]
fn scroll_into_view_uses_the_smallest_visible_window() {
    let cases = [
        ((0, 0, 5, 12), 0),
        ((0, 5, 5, 12), 1),
        ((1, 0, 5, 12), 0),
        ((3, 5, 5, 12), 3),
        ((0, 11, 5, 12), 7),
        ((9, 3, 5, 12), 3),
        ((0, 0, 0, 12), 0),
        ((4, 2, 5, 5), 0),
        ((10, 11, 5, 12), 7),
    ];

    for ((offset, selection, height, total), expected) in cases {
        assert_eq!(
            scroll_into_view(offset, selection, height, total),
            expected,
            "offset={offset}, selection={selection}, height={height}, total={total}"
        );
    }
}

#[test]
fn target_clamps_moves_pages_and_absolute_keys() {
    let cases = [
        ((0, PickerAction::Move(1), 5, 12), 1),
        ((0, PickerAction::Move(-1), 5, 12), 0),
        ((11, PickerAction::Move(1), 5, 12), 11),
        ((0, PickerAction::Page(1), 5, 12), 4),
        ((10, PickerAction::Page(1), 5, 12), 11),
        ((6, PickerAction::Page(-1), 5, 12), 2),
        ((2, PickerAction::Page(-1), 5, 12), 0),
        ((3, PickerAction::Page(1), 0, 12), 4),
        ((3, PickerAction::Home, 5, 12), 0),
        ((3, PickerAction::End, 5, 12), 11),
        ((0, PickerAction::End, 5, 0), 0),
        ((7, PickerAction::Select, 5, 12), 7),
        // A selection past the end (the list shrank) is bounded before moving.
        ((7, PickerAction::Move(1), 5, 3), 2),
        ((7, PickerAction::Move(-1), 5, 3), 1),
        ((7, PickerAction::Page(-1), 5, 3), 0),
    ];

    for ((selection, action, height, total), expected) in cases {
        assert_eq!(
            target(selection, action, height, total),
            expected,
            "selection={selection}, action={action:?}, height={height}, total={total}"
        );
    }
}
