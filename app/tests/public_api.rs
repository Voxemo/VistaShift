//! Integration tests: the public surface of the `vista_shift` library,
//! used exactly as an outside consumer would — no private items, no
//! window, no internet.

use vista_shift::{
    self, components, theme, ImageEntry, Scene, Settings, APP_TITLE,
};

/// A small picture entry for the choice/heading tests.
fn entry(title: &str, date: &str, scene: Option<Scene>) -> ImageEntry {
    ImageEntry {
        title: title.into(),
        copyright: String::new(),
        url: String::new(),
        date: date.into(),
        scene,
    }
}

// ---- the feed parsing ------------------------------------------------------

#[test]
fn the_public_parser_reads_a_bing_style_response() {
    let body = r#"{
        "images": [
            {"title": "Snowy pines", "copyright": "(c) Someone", "url": "/th?id=OHR.Pines",
             "startdate": "20261216", "enddate": "20261217"}
        ]
    }"#;
    let entries = vista_shift::parse_archive(body).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "Snowy pines");
    assert_eq!(entries[0].date, "20261216");
    assert!(entries[0].url.starts_with("https://www.bing.com/"));
    assert_eq!(entries[0].scene, None, "a downloaded picture has no scene");
}

// ---- the picture choice -----------------------------------------------------

#[test]
fn the_public_choice_picks_todays_picture() {
    let feed = vec![
        entry("Tomorrow", "20261217", None),
        entry("Today", "20261216", None),
    ];
    let builtin = vista_shift::builtin_entries();
    let chosen = vista_shift::choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(chosen.title, "Today");
}

#[test]
fn the_public_choice_falls_back_offline() {
    let feed: Vec<ImageEntry> = Vec::new();
    let builtin = vista_shift::builtin_entries();
    let chosen = vista_shift::choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(chosen.scene, Some(Scene::Mountain));
}

#[test]
fn the_heading_matches_the_picture() {
    let today = vista_shift::today_yyyymmdd();
    assert_eq!(
        vista_shift::heading_for(&entry("X", &today, None), &today),
        "Today's picture"
    );
    assert_eq!(
        vista_shift::heading_for(&entry("X", "20260101", None), &today),
        "Picture info"
    );
}

// ---- dates -------------------------------------------------------------------

#[test]
fn the_public_date_helpers_are_sound() {
    let today = vista_shift::today_yyyymmdd();
    assert_eq!(today.len(), 8);
    assert!(today.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(vista_shift::pretty_date("20261216"), "Dec 16, 2026");
    assert_eq!(vista_shift::pretty_date(""), "Today");
}

// ---- settings -----------------------------------------------------------------

#[test]
fn settings_defaults_are_public_and_sane() {
    let s = Settings::default();
    assert!(s.show_info_in_app);
    assert!(s.auto_set_wallpaper);
    assert!(s.auto_daily_update);
    assert!(!s.open_in_browser);
    assert!(!s.start_with_windows);
    assert_eq!(s.theme, theme::ThemeMode::Twilight, "dark by default");
}

#[test]
fn settings_roundtrip_through_a_real_file() {
    let dir = std::env::temp_dir().join("vista-shift-integration");
    let _ = std::fs::create_dir_all(&dir);
    let mut s = Settings::default();
    s.theme = theme::ThemeMode::Daybreak;
    s.open_in_browser = true;
    vista_shift::save_settings(&dir, &s);

    // Read the file back the way an outside tool would.
    let text = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    let loaded: Settings = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded, s);
    assert_eq!(loaded.theme, theme::ThemeMode::Daybreak);
}

// ---- the public UI decisions ---------------------------------------------------

#[test]
fn the_layout_breakpoint_is_public() {
    assert!(!components::is_wide_layout(899.0));
    assert!(components::is_wide_layout(900.0));
}

#[test]
fn the_theme_tokens_are_public() {
    let t = theme::Theme::twilight();
    assert!(theme::contrast_ratio(t.text_primary, t.surface) >= 4.5);
    let light = theme::Theme::daybreak();
    assert!(theme::luminance(light.canvas) > theme::luminance(t.canvas));
}

// ---- branding and window plumbing ------------------------------------------------

#[test]
fn the_public_icon_and_title_come_from_the_brand() {
    assert_eq!(APP_TITLE, "VistaShift");
    let icon = vista_shift::app_icon();
    assert_eq!((icon.width, icon.height), (64, 64));
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);
}

#[test]
fn the_public_window_size_parser_is_forgiving() {
    assert_eq!(vista_shift::parse_window_size("1280x800"), Some((1280, 800)));
    assert_eq!(vista_shift::parse_window_size(" 900 x 600 "), Some((900, 600)));
    assert_eq!(vista_shift::parse_window_size("wide"), None);
}