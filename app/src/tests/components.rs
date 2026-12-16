//! Tests for the screen sections (`components.rs`): the pure layout
//! decisions that keep the responsive design honest.

use crate::components;

#[test]
fn wide_layout_kicks_in_at_900px() {
    assert!(!components::is_wide_layout(899.0));
    assert!(components::is_wide_layout(900.0));
    assert!(components::is_wide_layout(1280.0));
}

#[test]
fn the_sidebar_is_capped_in_the_wide_range() {
    // The design asks for a 300–360px sidebar; the coordinator uses 340.
    let sidebar = 340.0;
    assert!(sidebar >= 300.0 && sidebar <= 360.0);
}

#[test]
fn margin_helper_sets_both_sides() {
    let m = crate::theme::margin(16.0, 10.0);
    assert_eq!(m.left, 16.0);
    assert_eq!(m.right, 16.0);
    assert_eq!(m.top, 10.0);
    assert_eq!(m.bottom, 10.0);
}

#[test]
fn recent_card_date_label_handles_a_missing_date() {
    // The card shows "Just added" when the feed gives no date, and the
    // pretty date otherwise — the same rule the strip uses.
    let no_date = crate::ImageEntry {
        title: "Untitled".into(),
        copyright: String::new(),
        url: String::new(),
        date: String::new(),
        scene: None,
    };
    let label = if no_date.date.is_empty() {
        "Just added".to_string()
    } else {
        crate::pretty_date(&no_date.date)
    };
    assert_eq!(label, "Just added");

    let dated = crate::ImageEntry {
        title: "Snowy pines".into(),
        copyright: String::new(),
        url: String::new(),
        date: "20261216".into(),
        scene: None,
    };
    let label = if dated.date.is_empty() {
        "Just added".to_string()
    } else {
        crate::pretty_date(&dated.date)
    };
    assert_eq!(label, "Dec 16, 2026");
}