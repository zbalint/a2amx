use a2amx::picker::{EntryState, Line, Outcome, PickerAction, PickerEntry, PickerView};

/// Builds a public, not held entry.
fn picker_entry(id: &str, name: &str, team: Option<&str>, state: EntryState) -> PickerEntry {
    PickerEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        team: team.map(str::to_owned),
        private: false,
        state,
        held: false,
    }
}

fn picker_fixture() -> Vec<PickerEntry> {
    vec![
        picker_entry("s1", "base", None, EntryState::Idle),
        PickerEntry {
            private: true,
            ..picker_entry("s2", "al-1", Some("alpha"), EntryState::Working)
        },
        PickerEntry {
            private: true,
            held: true,
            ..picker_entry("s3", "al-2", Some("alpha"), EntryState::Idle)
        },
        picker_entry("s4", "be-1", Some("beta"), EntryState::Working),
        picker_entry("s5", "be-2", Some("beta"), EntryState::Exited),
        picker_entry("s6", "ga-1", Some("gamma"), EntryState::Idle),
    ]
}

fn header(key: Option<&str>, text: &str) -> Line {
    Line::Header {
        key: key.map(str::to_owned),
        text: text.to_owned(),
    }
}

fn session(id: &str) -> Line {
    Line::Session { id: id.to_owned() }
}

#[track_caller]
fn assert_selection(view: &PickerView, line: Option<usize>, session: Option<&str>) {
    assert_eq!(view.selected_line(), line);
    assert_eq!(view.selected_session(), session);
}

#[test]
fn picker_view_initializes_folded_team_sections_and_current_selection() {
    let view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(
        view.lines(),
        vec![
            header(
                Some("alpha"),
                "[+] alpha (private) (2): 1 working, 1 idle, 1 held"
            ),
            header(Some("beta"), "[+] beta (2): 1 working, 1 exited"),
            header(Some("gamma"), "[+] gamma (1): 1 idle"),
            header(None, "[-] (no team) (1)"),
            session("s1"),
        ]
    );
    assert_selection(&view, Some(4), Some("s1"));
}

#[test]
fn picker_view_toggles_headers_and_folds_from_a_session() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    assert!(view.apply(PickerAction::Home, 5).is_none());
    assert!(view.apply(PickerAction::Select, 5).is_none());
    assert_eq!(
        view.lines(),
        vec![
            header(Some("alpha"), "[-] alpha (private) (2)"),
            session("s2"),
            session("s3"),
            header(Some("beta"), "[+] beta (2): 1 working, 1 exited"),
            header(Some("gamma"), "[+] gamma (1): 1 idle"),
            header(None, "[-] (no team) (1)"),
            session("s1"),
        ]
    );
    assert_eq!(view.selected_line(), Some(0));
    assert!(view.apply(PickerAction::Move(1), 5).is_none());
    assert_eq!(view.selected_session(), Some("s2"));
    let before = view.lines();
    assert!(view.apply(PickerAction::Unfold, 5).is_none());
    assert!(view.apply(PickerAction::Toggle, 5).is_none());
    assert_eq!(view.lines(), before);
    assert!(view.apply(PickerAction::Fold, 5).is_none());
    assert_eq!(view.selected_line(), Some(0));
    assert_eq!(
        view.lines()[0],
        header(
            Some("alpha"),
            "[+] alpha (private) (2): 1 working, 1 idle, 1 held"
        )
    );
}

#[test]
fn picker_view_expands_small_fleets_and_stays_flat_without_teams() {
    let small = picker_fixture()
        .into_iter()
        .filter(|entry| matches!(entry.team.as_deref(), Some("alpha" | "beta")))
        .collect();
    let view = PickerView::new(small, "s2");
    assert!(view.lines().iter().all(|line| match line {
        Line::Header { text, .. } => !text.starts_with("[+]"),
        Line::Session { .. } => true,
    }));

    let flat = vec![
        picker_entry("s1", "base", None, EntryState::Idle),
        picker_entry("s7", "solo", None, EntryState::Unknown),
    ];
    let view = PickerView::new(flat, "s1");
    assert_eq!(view.lines(), vec![session("s1"), session("s7")]);
}

#[test]
fn picker_view_opens_the_current_team_when_many_teams_are_folded() {
    let view = PickerView::new(picker_fixture(), "s5");
    assert_eq!(view.selected_session(), Some("s5"));
    assert_eq!(
        view.lines(),
        vec![
            header(
                Some("alpha"),
                "[+] alpha (private) (2): 1 working, 1 idle, 1 held"
            ),
            header(Some("beta"), "[-] beta (2)"),
            session("s4"),
            session("s5"),
            header(Some("gamma"), "[+] gamma (1): 1 idle"),
            header(None, "[+] (no team) (1): 1 idle"),
        ]
    );
}

#[test]
fn picker_view_filters_by_session_name_and_team_then_cancels() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::StartFilter, 5);
    for byte in b"be-2" {
        view.apply(PickerAction::Char(*byte), 5);
    }
    assert_eq!(
        view.lines(),
        vec![header(Some("beta"), "[-] beta (1)"), session("s5")]
    );
    assert_eq!(view.selected_session(), Some("s5"));
    view.apply(PickerAction::Backspace, 5);
    assert_eq!(
        view.lines(),
        vec![
            header(Some("beta"), "[-] beta (2)"),
            session("s4"),
            session("s5"),
        ]
    );
    assert_eq!(view.selected_session(), Some("s5"));
    assert_eq!(view.apply(PickerAction::Cancel, 5), None);
    assert!(!view.filter_mode());
    assert_eq!(view.query(), "");
    assert_eq!(view.selected_line(), Some(1));
    assert_eq!(view.apply(PickerAction::Cancel, 5), Some(Outcome::Cancel));
}

#[test]
fn picker_view_filter_matches_team_case_insensitively_and_handles_empty_results() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::StartFilter, 5);
    for byte in b"alpha" {
        view.apply(PickerAction::Char(*byte), 5);
    }
    assert_eq!(
        view.lines(),
        vec![
            header(Some("alpha"), "[-] alpha (private) (2)"),
            session("s2"),
            session("s3"),
        ]
    );
    view.apply(PickerAction::Backspace, 5);
    view.apply(PickerAction::Backspace, 5);
    view.apply(PickerAction::Backspace, 5);
    view.apply(PickerAction::Backspace, 5);
    view.apply(PickerAction::Backspace, 5);
    for byte in b"GA" {
        view.apply(PickerAction::Char(*byte), 5);
    }
    assert_eq!(
        view.lines(),
        vec![header(Some("gamma"), "[-] gamma (1)"), session("s6")]
    );
    view.apply(PickerAction::Backspace, 5);
    view.apply(PickerAction::Backspace, 5);
    for byte in b"zz" {
        view.apply(PickerAction::Char(*byte), 5);
    }
    assert!(view.lines().is_empty());
    assert_eq!(view.selected_line(), None);
}

#[test]
fn picker_view_selects_sessions_and_cancels_without_filter() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(
        view.apply(PickerAction::Select, 5),
        Some(Outcome::Attach("s1".into()))
    );
    assert_eq!(view.apply(PickerAction::Cancel, 5), Some(Outcome::Cancel));
}

#[test]
fn picker_view_replace_preserves_folds_and_falls_back_by_identity() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::Home, 5);
    view.apply(PickerAction::Select, 5);
    view.apply(PickerAction::Move(1), 5);
    view.apply(PickerAction::Move(1), 5);
    assert_eq!(view.selected_session(), Some("s3"));
    let without_s3 = picker_fixture()
        .into_iter()
        .filter(|entry| entry.id != "s3")
        .collect();
    view.replace(without_s3);
    assert_eq!(
        view.lines()[0],
        header(Some("alpha"), "[-] alpha (private) (1)")
    );
    assert_eq!(view.selected_line(), Some(2));
    assert_eq!(
        view.lines()[2],
        header(Some("beta"), "[+] beta (2): 1 working, 1 exited")
    );

    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::Home, 5);
    view.apply(PickerAction::Select, 5);
    view.apply(PickerAction::Move(1), 5);
    view.apply(PickerAction::Move(1), 5);
    view.replace(picker_fixture());
    assert_selection(&view, Some(2), Some("s3"));
}

#[test]
fn picker_view_with_no_entries_ignores_every_action() {
    let mut empty = PickerView::new(vec![], "s1");
    for action in [
        PickerAction::Move(1),
        PickerAction::Page(1),
        PickerAction::Home,
        PickerAction::End,
        PickerAction::Select,
    ] {
        assert_eq!(empty.apply(action, 5), None);
        assert_eq!(empty.lines(), Vec::<Line>::new());
        assert_selection(&empty, None, None);
    }
}

#[track_caller]
fn assert_unfiltered_on_s1(view: &PickerView, filter_mode: bool) {
    assert_eq!(view.filter_mode(), filter_mode);
    assert_eq!(view.query(), "");
    assert_eq!(view.selected_session(), Some("s1"));
}

#[test]
fn picker_view_ignores_filter_keys_outside_filter_mode() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    for action in [PickerAction::Char(b'a'), PickerAction::Backspace] {
        assert_eq!(view.apply(action, 5), None);
        assert_unfiltered_on_s1(&view, false);
    }
}

#[test]
fn picker_view_ignores_backspace_on_an_empty_query() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(view.apply(PickerAction::StartFilter, 5), None);
    assert!(view.filter_mode());
    assert_eq!(view.apply(PickerAction::Backspace, 5), None);
    assert_unfiltered_on_s1(&view, true);
}

#[test]
fn picker_view_filter_text_lands_on_a_header_select_ignores_and_start_filter_clears_it() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(view.apply(PickerAction::StartFilter, 5), None);
    assert_eq!(view.apply(PickerAction::Char(b'a'), 5), None);
    assert_eq!(view.apply(PickerAction::Char(b'l'), 5), None);
    assert_eq!(view.query(), "al");
    assert_eq!(view.apply(PickerAction::Home, 5), None);
    assert_selection(&view, Some(0), None);
    let filtered_lines = view.lines();
    assert_eq!(view.apply(PickerAction::Select, 5), None);
    assert_eq!(view.lines(), filtered_lines);

    assert_eq!(view.apply(PickerAction::StartFilter, 5), None);
    assert!(view.filter_mode());
    assert_eq!(view.query(), "");
}

#[test]
fn picker_view_backspace_to_empty_uses_reconcile_empty_with_folded_team() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::StartFilter, 5);
    view.apply(PickerAction::Char(b'a'), 5);
    view.apply(PickerAction::Char(b'l'), 5);
    assert_eq!(view.selected_session(), Some("s2"));
    assert_eq!(view.apply(PickerAction::Backspace, 5), None);
    assert_eq!(view.query(), "a");
    assert_eq!(view.selected_session(), Some("s2"));

    assert_eq!(view.apply(PickerAction::Backspace, 5), None);
    assert!(view.filter_mode());
    assert_eq!(view.query(), "");
    assert_selection(&view, Some(0), None);
    assert_eq!(
        view.lines(),
        vec![
            header(
                Some("alpha"),
                "[+] alpha (private) (2): 1 working, 1 idle, 1 held"
            ),
            header(Some("beta"), "[+] beta (2): 1 working, 1 exited"),
            header(Some("gamma"), "[+] gamma (1): 1 idle"),
            header(None, "[-] (no team) (1)"),
            session("s1"),
        ]
    );
}

#[test]
fn picker_view_fold_actions_on_headers_no_team_unsectioned_and_filtered() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::Home, 5);
    let folded_lines = view.lines();
    view.apply(PickerAction::Fold, 5);
    assert_eq!(view.lines(), folded_lines);

    view.apply(PickerAction::Unfold, 5);
    assert_eq!(
        view.lines()[0],
        header(Some("alpha"), "[-] alpha (private) (2)")
    );
    let expanded_lines = view.lines();
    view.apply(PickerAction::Unfold, 5);
    assert_eq!(view.lines(), expanded_lines);

    view.apply(PickerAction::Toggle, 5);
    assert_eq!(view.lines(), folded_lines);
    view.apply(PickerAction::Toggle, 5);
    assert_eq!(view.lines(), expanded_lines);

    let mut view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(view.selected_session(), Some("s1"));
    view.apply(PickerAction::Fold, 5);
    assert_selection(&view, Some(3), None);
    assert_eq!(view.lines()[3], header(None, "[+] (no team) (1): 1 idle"));

    let flat = vec![
        picker_entry("s1", "base", None, EntryState::Idle),
        picker_entry("s7", "solo", None, EntryState::Unknown),
    ];
    let mut flat_view = PickerView::new(flat, "s1");
    let flat_before = flat_view.lines();
    flat_view.apply(PickerAction::Fold, 5);
    assert_eq!(flat_view.selected_session(), Some("s1"));
    assert_eq!(flat_view.lines(), flat_before);

    let mut filtered = PickerView::new(picker_fixture(), "s1");
    filtered.apply(PickerAction::StartFilter, 5);
    filtered.apply(PickerAction::Char(b'b'), 5);
    filtered.apply(PickerAction::Char(b'e'), 5);
    filtered.apply(PickerAction::Home, 5);
    let filtered_before = filtered.lines();
    filtered.apply(PickerAction::Toggle, 5);
    filtered.apply(PickerAction::Fold, 5);
    filtered.apply(PickerAction::Unfold, 5);
    assert_eq!(filtered.lines(), filtered_before);
    filtered.apply(PickerAction::Move(1), 5);
    assert_eq!(filtered.selected_session(), Some("s4"));
    filtered.apply(PickerAction::Fold, 5);
    assert_eq!(filtered.selected_session(), Some("s4"));
    assert_eq!(filtered.lines(), filtered_before);
}

#[test]
fn picker_view_reconcile_empty_handles_clamping_vanished_header_empty_and_none() {
    let mut view = PickerView::new(picker_fixture(), "s1");
    assert_eq!(view.selected_line(), Some(4));
    let without_s1: Vec<_> = picker_fixture()
        .into_iter()
        .filter(|entry| entry.id != "s1")
        .collect();
    view.replace(without_s1);
    assert_selection(&view, Some(2), None);

    let mut view = PickerView::new(picker_fixture(), "s1");
    view.apply(PickerAction::Home, 5);
    view.apply(PickerAction::Move(1), 5);
    view.apply(PickerAction::Move(1), 5);
    assert_eq!(view.selected_line(), Some(2));
    let without_s6: Vec<_> = picker_fixture()
        .into_iter()
        .filter(|entry| entry.id != "s6")
        .collect();
    view.replace(without_s6);
    assert_eq!(view.selected_line(), Some(2));
    assert_eq!(view.lines()[2], header(None, "[-] (no team) (1)"));

    view.replace(vec![]);
    assert_eq!(view.lines(), Vec::<Line>::new());
    assert_selection(&view, None, None);

    view.replace(picker_fixture());
    assert_selection(&view, Some(0), None);
}

#[test]
fn picker_view_header_text_covers_busy_unknown_exited_held_and_private_no_team() {
    let entries = vec![
        picker_entry("t1-w", "w", Some("t1"), EntryState::Working),
        picker_entry("t1-b1", "b1", Some("t1"), EntryState::Busy),
        picker_entry("t1-b2", "b2", Some("t1"), EntryState::Busy),
        picker_entry("t2-u1", "u1", Some("t2"), EntryState::Unknown),
        picker_entry("t2-u2", "u2", Some("t2"), EntryState::Unknown),
        PickerEntry {
            held: true,
            ..picker_entry("t3-e1", "e1", Some("t3"), EntryState::Exited)
        },
        PickerEntry {
            private: true,
            ..picker_entry("solo", "solo", None, EntryState::Idle)
        },
    ];
    let mut view = PickerView::new(entries, "t1-w");
    assert_eq!(
        view.lines(),
        vec![
            header(Some("t1"), "[-] t1 (3)"),
            session("t1-w"),
            session("t1-b1"),
            session("t1-b2"),
            header(Some("t2"), "[+] t2 (2)"),
            header(Some("t3"), "[+] t3 (1): 1 exited"),
            header(None, "[+] (no team) (1): 1 idle"),
        ]
    );
    view.apply(PickerAction::Fold, 5);
    assert_eq!(
        view.lines()[0],
        header(Some("t1"), "[+] t1 (3): 1 working, 2 busy")
    );
}

#[test]
fn picker_view_toggle_and_unfold_on_session_leave_view_unchanged() {
    let mut toggle_view = PickerView::new(picker_fixture(), "s1");
    let before_toggle = toggle_view.lines();
    assert_eq!(toggle_view.apply(PickerAction::Toggle, 5), None);
    assert_eq!(toggle_view.lines(), before_toggle);
    assert_selection(&toggle_view, Some(4), Some("s1"));

    let mut unfold_view = PickerView::new(picker_fixture(), "s1");
    let before_unfold = unfold_view.lines();
    assert_eq!(unfold_view.apply(PickerAction::Unfold, 5), None);
    assert_eq!(unfold_view.lines(), before_unfold);
    assert_selection(&unfold_view, Some(4), Some("s1"));
}

fn refilter_empty_selection_with_lines() -> (PickerView, Vec<Line>) {
    let mut view = PickerView::new(picker_fixture(), "s1");
    let expected_lines = view.lines();
    assert_eq!(view.apply(PickerAction::StartFilter, 5), None);
    assert_eq!(view.apply(PickerAction::Char(b'z'), 5), None);
    assert_eq!(view.apply(PickerAction::Char(b'z'), 5), None);
    assert_eq!(view.lines(), Vec::<Line>::new());
    assert_eq!(view.selected_line(), None);
    assert_eq!(view.apply(PickerAction::StartFilter, 5), None);
    assert_eq!(view.lines(), expected_lines);
    assert_eq!(view.selected_line(), None);
    (view, expected_lines)
}

#[test]
fn picker_view_move_with_lines_and_no_selection_stays_unselected() {
    let (mut view, expected_lines) = refilter_empty_selection_with_lines();
    assert_eq!(view.apply(PickerAction::Move(1), 5), None);
    assert_eq!(view.lines(), expected_lines);
    assert_selection(&view, None, None);
}

#[test]
fn picker_view_backspace_with_empty_query_and_no_selection_stays_unselected() {
    let (mut view, expected_lines) = refilter_empty_selection_with_lines();
    assert_eq!(view.apply(PickerAction::Backspace, 5), None);
    assert_eq!(view.lines(), expected_lines);
    assert_selection(&view, None, None);
}
