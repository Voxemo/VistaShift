//! Tests for the crate root (`lib.rs`): dates, the Bing feed, picture
//! choice, headings and status lines, settings, the screenshot option,
//! generated pictures, saving a picture, and branding.

use crate::*;
use std::path::PathBuf;

/// A private folder for one test, so tests never touch each other.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("vista-shift-tests")
        .join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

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

// ---- 1. dates ------------------------------------------------------------

#[test]
fn today_is_eight_digits() {
    let t = today_yyyymmdd();
    assert_eq!(t.len(), 8);
    assert!(t.chars().all(|c| c.is_ascii_digit()));
}

#[test]
fn pretty_date_formats_a_valid_day() {
    assert_eq!(pretty_date("20261216"), "Dec 16, 2026");
}

#[test]
fn pretty_date_without_a_date_says_today() {
    assert_eq!(pretty_date(""), "Today");
}

#[test]
fn pretty_date_passes_an_unknown_shape_through() {
    assert_eq!(pretty_date("soon"), "soon");
}

// ---- 2. feed parsing (no internet needed) --------------------------------

const SAMPLE_FEED: &str = r#"{
    "images": [
        {"title": "Snowy pines", "copyright": "(c) Someone", "url": "/th?id=OHR.Pines", "startdate": "20261216", "enddate": "20261217"},
        {"title": "", "copyright": "", "url": "/th?id=OHR.B", "startdate": "", "enddate": "20261215"},
        {"url": "/th?id=OHR.C"}
    ]
}"#;

#[test]
fn feed_parse_reads_title_credit_and_date() {
    let entries = parse_archive(SAMPLE_FEED).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].title, "Snowy pines");
    assert_eq!(entries[0].copyright, "(c) Someone");
    assert_eq!(entries[0].date, "20261216");
    assert!(entries[0].url.starts_with("https://www.bing.com/"));
}

#[test]
fn feed_parse_falls_back_to_enddate_when_startdate_missing() {
    let entries = parse_archive(SAMPLE_FEED).unwrap();
    assert_eq!(entries[1].date, "20261215");
}

#[test]
fn feed_parse_fills_defaults_for_missing_fields() {
    let entries = parse_archive(SAMPLE_FEED).unwrap();
    assert_eq!(entries[2].title, "Untitled");
    assert_eq!(entries[2].date, "");
    assert_eq!(entries[2].copyright, "");
}

#[test]
fn feed_parse_rejects_a_response_with_no_pictures() {
    assert!(parse_archive(r#"{"images": []}"#).is_err());
    assert!(parse_archive("not json at all").is_err());
    assert!(parse_archive("{}").is_err());
}

#[test]
fn thumbnail_url_appends_the_bing_resize_parameter() {
    let url = thumbnail_url("https://www.bing.com/th?id=OHR.Pines");
    assert_eq!(url, "https://www.bing.com/th?id=OHR.Pines&rs=480x270");
    // A URL that already has query parameters keeps them.
    let url = thumbnail_url("https://www.bing.com/th?a=1&b=2");
    assert_eq!(url, "https://www.bing.com/th?a=1&b=2&rs=480x270");
    // An empty URL stays empty.
    assert_eq!(thumbnail_url(""), "");
}

#[test]
fn uhd_url_swaps_the_1080p_suffix_for_bings_original_quality() {
    let feed = "https://www.bing.com/th?id=OHR.Pokljuka_EN-US7749486814_1920x1080.jpg&rf=LaDigue_1920x1080.jpg&pid=hp";
    assert_eq!(
        uhd_url(feed).as_deref(),
        Some("https://www.bing.com/th?id=OHR.Pokljuka_EN-US7749486814_UHD.jpg")
    );
    // Other rendition sizes are upgraded too.
    assert_eq!(
        uhd_url("https://www.bing.com/th?id=OHR.A_EN-US1_1366x768.jpg&pid=hp").as_deref(),
        Some("https://www.bing.com/th?id=OHR.A_EN-US1_UHD.jpg")
    );
}

#[test]
fn uhd_url_leaves_links_it_does_not_understand_alone() {
    assert_eq!(uhd_url(""), None);
    assert_eq!(uhd_url("https://www.bing.com/th?id=OHR.Pines"), None);
    assert_eq!(uhd_url("https://www.bing.com/th?id=OHR.A_final.jpg"), None);
    assert_eq!(uhd_url("https://www.bing.com/th?id=OHR.A_UHD.jpg"), None);
}

#[test]
fn market_follows_the_windows_region() {
    assert_eq!(market_for_locale("en-IN"), "en-IN");
    assert_eq!(market_for_locale("en-GB"), "en-GB");
    assert_eq!(market_for_locale("en-US"), "en-US");
    // Other languages use the English market of their region.
    assert_eq!(market_for_locale("hi-IN"), "en-IN");
    assert_eq!(market_for_locale("fr-CA"), "en-CA");
    assert_eq!(market_for_locale("sr-Latn-ZA"), "en-ZA");
    // Case and separators do not matter.
    assert_eq!(market_for_locale("en_in"), "en-IN");
}

#[test]
fn market_falls_back_to_en_us() {
    assert_eq!(market_for_locale(""), "en-US");
    assert_eq!(market_for_locale("de-DE"), "en-US");
    assert_eq!(market_for_locale("nonsense"), "en-US");
}

#[test]
fn archive_url_asks_for_the_given_market() {
    let url = archive_url("en-IN");
    assert!(url.starts_with("https://www.bing.com/HPImageArchive.aspx?"));
    assert!(url.ends_with("&mkt=en-IN"));
    assert!(url.contains("n=8"));
}

// ---- 3. the picture choice ------------------------------------------------

#[test]
fn today_uses_the_newest_feed_picture() {
    let feed = vec![entry("A", "20261216", None), entry("B", "20261215", None)];
    let builtin = builtin_entries();
    let chosen = choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(chosen.title, "A");
}

#[test]
fn today_prefers_the_local_day_when_the_feed_is_ahead() {
    // The feed's newest picture is for tomorrow, while today's picture sits
    // further down: the picture for the local day must win.
    let feed = vec![
        entry("Tomorrow", "20261217", None),
        entry("Today", "20261216", None),
        entry("Yesterday", "20261215", None),
    ];
    let builtin = builtin_entries();
    let chosen = choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(
        chosen.title, "Today",
        "the picture for the laptop's date must win, not the newest entry"
    );
}

#[test]
fn today_falls_back_to_the_newest_past_picture_when_bing_is_late() {
    let feed = vec![entry("Dec15", "20261215", None), entry("Dec14", "20261214", None)];
    let builtin = builtin_entries();
    let chosen = choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(chosen.title, "Dec15");
}

#[test]
fn today_falls_back_to_the_generated_scene_when_offline() {
    let feed: Vec<ImageEntry> = Vec::new();
    let builtin = builtin_entries();
    let chosen = choose_entry(&feed, &builtin, "20261216").unwrap();
    assert_eq!(chosen.scene, Some(Scene::Mountain));
}

#[test]
fn caption_follows_the_picked_card_not_todays_picture() {
    let feed = vec![
        entry("Today", "20261216", None),
        entry("Yesterday", "20261215", None),
        entry("Before", "20261214", None),
    ];
    let builtin = builtin_entries();
    let shown = entry_on_screen(&feed, 2, &builtin, "20261216").unwrap();
    assert_eq!(shown.title, "Before");
    let shown = entry_on_screen(&feed, 0, &builtin, "20261216").unwrap();
    assert_eq!(shown.title, "Today");
}

#[test]
fn caption_falls_back_to_todays_pick_without_a_valid_card() {
    let feed = vec![entry("Tomorrow", "20261217", None), entry("Today", "20261216", None)];
    let builtin = builtin_entries();
    let shown = entry_on_screen(&feed, 9, &builtin, "20261216").unwrap();
    assert_eq!(shown.title, "Today");
    let offline: Vec<ImageEntry> = Vec::new();
    let shown = entry_on_screen(&offline, 0, &builtin, "20261216").unwrap();
    assert_eq!(shown.scene, Some(Scene::Mountain));
}

#[test]
fn builtin_fallback_is_a_single_mountain_scene() {
    let builtin = builtin_entries();
    assert_eq!(builtin.len(), 1);
    assert_eq!(builtin[0].scene, Some(Scene::Mountain));
    assert_eq!(builtin[0].date.len(), 8, "the fallback is dated today");
}

// ---- 4. headings and status lines ------------------------------------------

#[test]
fn heading_says_today_when_the_picture_is_todays() {
    let e = entry("X", &today_yyyymmdd(), None);
    assert_eq!(heading_for(&e, &today_yyyymmdd()), "Today's picture");
}

#[test]
fn heading_says_picture_info_for_an_older_picture() {
    let e = entry("X", "20260101", None);
    assert_eq!(heading_for(&e, &today_yyyymmdd()), "Picture info");
}

#[test]
fn status_explains_a_feed_that_runs_ahead() {
    let e = entry("X", "20261217", None);
    let s = latest_status(&e, "20261216");
    assert!(s.contains("runs ahead"));
}

#[test]
fn status_explains_a_picture_that_is_not_todays_yet() {
    let e = entry("X", "20261215", None);
    let s = latest_status(&e, &today_yyyymmdd());
    assert!(s.contains("hasn't published today's picture"));
}

#[test]
fn status_celebrates_a_picture_that_is_todays() {
    let e = entry("X", &today_yyyymmdd(), None);
    let s = latest_status(&e, &today_yyyymmdd());
    assert!(s.contains("Today's picture"));
}

// ---- 5. settings -----------------------------------------------------------

#[test]
fn settings_default_with_the_browser_off() {
    let s = Settings::default();
    assert!(!s.open_in_browser, "the essential settings are off");
    assert!(s.show_info_in_app);
    assert!(s.auto_set_wallpaper);
    assert!(!s.start_with_windows);
    assert!(s.auto_daily_update);
}

#[test]
fn settings_survive_a_save_and_load() {
    let dir = temp_dir("settings-roundtrip");
    let mut s = Settings::default();
    s.open_in_browser = true;
    s.start_with_windows = true;
    save_settings(&dir, &s);
    let loaded = load_settings(&dir);
    assert_eq!(loaded, s);
}

#[test]
fn missing_settings_file_falls_back_to_defaults() {
    let dir = temp_dir("settings-missing");
    let loaded = load_settings(&dir);
    assert_eq!(loaded, Settings::default());
}

#[test]
fn partial_settings_fill_the_rest_with_defaults() {
    let dir = temp_dir("settings-partial");
    let _ = std::fs::write(settings_path(&dir), r#"{"open_in_browser": true}"#);
    let loaded = load_settings(&dir);
    assert!(loaded.open_in_browser);
    assert!(loaded.show_info_in_app);
    assert!(loaded.auto_daily_update);
}

#[test]
fn theme_roundtrips_through_the_settings_file() {
    let dir = temp_dir("theme-roundtrip");
    let mut s = Settings::default();
    assert_eq!(s.theme, theme::ThemeMode::Twilight);
    s.theme = theme::ThemeMode::Daybreak;
    save_settings(&dir, &s);
    let loaded = load_settings(&dir);
    assert_eq!(loaded.theme, theme::ThemeMode::Daybreak);
}

#[test]
fn an_old_settings_file_without_a_theme_still_loads() {
    let dir = temp_dir("theme-old-file");
    let _ = std::fs::write(settings_path(&dir), r#"{"open_in_browser": true}"#);
    let s = load_settings(&dir);
    assert!(s.open_in_browser);
    assert_eq!(s.theme, theme::ThemeMode::default());
}

// ---- 6. the screenshot option -----------------------------------------------

#[test]
fn screenshot_option_is_understood() {
    let args = vec![
        "vista-shift.exe".to_string(),
        "--screenshot".to_string(),
        "out.png".to_string(),
    ];
    assert_eq!(parse_screenshot_arg(&args), Some(PathBuf::from("out.png")));
}

#[test]
fn screenshot_option_without_a_file_is_ignored() {
    let args = vec!["vista-shift.exe".to_string(), "--screenshot".to_string()];
    assert_eq!(parse_screenshot_arg(&args), None);
}

#[test]
fn running_without_the_option_opens_normally() {
    let args = vec!["vista-shift.exe".to_string()];
    assert_eq!(parse_screenshot_arg(&args), None);
}

// ---- 7. generated pictures ---------------------------------------------------

#[test]
fn mountain_scene_saves_as_a_real_picture() {
    let bytes = scene_bytes(Scene::Mountain);
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!(img.width(), 1920);
    assert_eq!(img.height(), 1080);
}

#[test]
fn offline_gradient_is_a_real_picture() {
    let bytes = gradient_bytes();
    assert!(!bytes.is_empty());
    assert!(image::load_from_memory(&bytes).is_ok());
}

// ---- 8. saving a picture -----------------------------------------------------

#[test]
fn decode_picture_saves_under_the_pictures_date() {
    let dir = temp_dir("decode-dated");
    let bytes = scene_bytes(Scene::Mountain);
    let decoded = decode_picture(&bytes, "20261216", &dir).unwrap();
    let name = decoded.saved_to.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("wallpaper_20261216_") && name.ends_with(".jpg"), "{name}");
    assert!(decoded.saved_to.exists());
}

#[test]
fn a_different_picture_never_reuses_a_file_name() {
    // Windows caches a wallpaper by path, so two pictures for the same day
    // (e.g. from two Bing markets) must land in two different files.
    let dir = temp_dir("decode-unique-names");
    let a = decode_picture(&jpeg_bytes(640, 360), "20261216", &dir).unwrap();
    let b = decode_picture(&jpeg_bytes(641, 360), "20261216", &dir).unwrap();
    assert_ne!(a.saved_to, b.saved_to);
    // The same picture keeps the same name.
    let again = decode_picture(&jpeg_bytes(640, 360), "20261216", &dir).unwrap();
    assert_eq!(a.saved_to, again.saved_to);
}

#[test]
fn fingerprint_is_stable_and_sensitive() {
    assert_eq!(fingerprint(b"abc"), fingerprint(b"abc"));
    assert_ne!(fingerprint(b"abc"), fingerprint(b"abd"));
}

#[test]
fn old_wallpapers_are_pruned_but_the_current_one_stays() {
    let dir = temp_dir("prune");
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
    let mut paths = Vec::new();
    for i in 0..6 {
        let p = dir.join(format!("wallpaper_2026121{i}_{i:08x}.jpg"));
        std::fs::write(&p, b"x").unwrap();
        // Spread the modified times so the order is well defined.
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(600 - i * 60);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        paths.push(p);
    }
    let other = dir.join("settings.json");
    std::fs::write(&other, b"{}").unwrap();

    // Keep the 3 newest; the oldest file is protected as the current one.
    prune_old_wallpapers(&dir, &paths[0], 3);
    assert!(paths[0].exists(), "the current wallpaper is never deleted");
    assert!(!paths[1].exists() && !paths[2].exists());
    assert!(paths[3].exists() && paths[4].exists() && paths[5].exists());
    assert!(other.exists(), "only wallpaper files are touched");
}

#[test]
fn decode_picture_uses_todays_name_when_the_date_is_odd() {
    let dir = temp_dir("decode-odd");
    let bytes = gradient_bytes();
    let decoded = decode_picture(&bytes, "not-a-date", &dir).unwrap();
    let name = decoded
        .saved_to
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    assert!(name.starts_with("wallpaper_") && name.ends_with(".jpg"));
    assert!(name.contains(&today_yyyymmdd()));
}

/// A plain JPEG of the given size.
fn jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

#[test]
fn decode_picture_saves_the_original_bytes_untouched() {
    let dir = temp_dir("decode-original");
    let bytes = jpeg_bytes(3000, 1688);
    let decoded = decode_picture(&bytes, "20261216", &dir).unwrap();
    assert_eq!(std::fs::read(&decoded.saved_to).unwrap(), bytes);
}

#[test]
fn decode_picture_caps_only_the_preview_not_the_wallpaper() {
    let dir = temp_dir("decode-preview");
    let decoded = decode_picture(&jpeg_bytes(3000, 1688), "20261216", &dir).unwrap();
    assert_eq!(decoded.width, PREVIEW_MAX_WIDTH);
    // The aspect ratio is kept.
    assert_eq!(decoded.height, 1688 * PREVIEW_MAX_WIDTH / 3000);
    assert_eq!(
        decoded.rgba.len(),
        (decoded.width * decoded.height * 4) as usize
    );
    // The saved wallpaper is still full size.
    let saved = image::open(&decoded.saved_to).unwrap();
    assert_eq!((saved.width(), saved.height()), (3000, 1688));
}

#[test]
fn decode_picture_reports_the_downloaded_size() {
    let dir = temp_dir("decode-source-size");
    let decoded = decode_picture(&jpeg_bytes(3840, 2160), "20261216", &dir).unwrap();
    assert_eq!(decoded.source_size, (3840, 2160));
    // The preview is smaller, but the reported quality is the real one.
    assert!(decoded.width < 3840);
}

#[test]
fn quality_label_names_the_resolution() {
    assert_eq!(quality_label((3840, 2160)), "3840 × 2160 · UHD");
    assert_eq!(quality_label((2560, 1440)), "2560 × 1440 · QHD");
    assert_eq!(quality_label((1920, 1080)), "1920 × 1080 · Full HD");
    assert_eq!(quality_label((800, 600)), "800 × 600");
}

#[test]
fn decode_picture_does_not_shrink_a_small_picture() {
    let dir = temp_dir("decode-small");
    let decoded = decode_picture(&jpeg_bytes(1920, 1080), "20261216", &dir).unwrap();
    assert_eq!((decoded.width, decoded.height), (1920, 1080));
}

// ---- 9. branding --------------------------------------------------------------

#[test]
fn app_icon_comes_from_the_embedded_logo() {
    let icon = app_icon();
    assert_eq!(icon.width, 64);
    assert_eq!(icon.height, 64);
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);
}

#[test]
fn the_app_is_called_vistashift() {
    assert_eq!(APP_TITLE, "VistaShift");
}

#[test]
fn the_logo_helper_produces_square_rgba_pixels() {
    let (w, h, rgba) = logo_pixels(48).expect("logo.png must decode");
    assert_eq!((w, h), (48, 48));
    assert_eq!(rgba.len(), 48 * 48 * 4);
}

#[test]
fn the_logo_is_the_shape_of_the_mark_not_a_square_tile() {
    // A fully opaque square would have no transparent corners.
    let (w, _, rgba) = logo_pixels(128).unwrap();
    let alpha = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
    for (x, y) in [(0, 0), (127, 0), (0, 127), (127, 127), (3, 64), (124, 64)] {
        assert_eq!(alpha(x, y), 0, "pixel ({x},{y}) should be transparent");
    }
    // ...while the mark itself is solid.
    let solid = rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
    assert!(solid > 128 * 128 / 4, "the mark should fill a good part of the icon");
}

#[test]
fn transparent_pixels_carry_no_colour_into_the_edges() {
    // Half the picture solid orange, half fully transparent *black*: a naive
    // resize would darken the seam; the premultiplied resize keeps it orange.
    let img = image::RgbaImage::from_fn(64, 64, |x, _| {
        if x < 32 {
            image::Rgba([240, 130, 60, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    let out = resize_premultiplied(&img, 16);
    for px in out.chunks_exact(4).filter(|p| p[3] > 0) {
        assert!(px[0] >= 235 && px[1] >= 125 && px[2] >= 55, "dark fringe: {px:?}");
    }
}

#[test]
fn the_icon_mask_hides_transparent_pixels_and_shows_the_mark() {
    // 20 px wide -> rows are padded to 32 bits (4 bytes). Left 10 px solid,
    // right 10 px transparent.
    let (w, h) = (20u32, 2u32);
    let mut rgba = Vec::new();
    for _y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(if x < 10 { &[200, 100, 50, 255] } else { &[0, 0, 0, 0] });
        }
    }
    let mask = tray::and_mask(&rgba, w, h);
    assert_eq!(mask.len(), 4 * 2, "16-bit aligned rows");
    // Row 0: pixels 0-9 solid (bits 0), 10-19 transparent (bits 1).
    assert_eq!(mask[0], 0b0000_0000);
    assert_eq!(mask[1], 0b0011_1111); // pixels 8,9 solid; 10..15 hidden
    assert_eq!(mask[2], 0b1111_0000); // pixels 16..19 hidden, padding clear
    assert_eq!(&mask[4..8], &mask[0..4], "every row is masked the same");
}

#[test]
fn the_real_logo_has_a_mask_that_hides_the_corners() {
    let (w, h, rgba) = logo_pixels(32).unwrap();
    let mask = tray::and_mask(&rgba, w, h);
    assert_eq!(mask[0] & 0x80, 0x80, "top-left corner is hidden");
    assert!(mask.iter().any(|&b| b != 0xFF), "the mark itself stays visible");
}

// ---- 10. the window-size override ---------------------------------------------

#[test]
fn window_size_override_is_understood() {
    assert_eq!(parse_window_size("1280x800"), Some((1280, 800)));
    assert_eq!(parse_window_size("860 x 640"), Some((860, 640)));
    assert_eq!(parse_window_size("tiny"), None);
    assert_eq!(parse_window_size("100x100"), None);
}

// ---- 10b. tray and background ---------------------------------------------------

#[test]
fn closing_hides_to_the_tray_only_when_it_makes_sense() {
    let mut s = Settings::default();
    assert!(s.auto_daily_update);
    // Tray up + daily update on: closing hides the window.
    assert!(closing_goes_to_tray(&s, true, false));
    // No tray icon: closing must really quit, or the app would be unreachable.
    assert!(!closing_goes_to_tray(&s, false, false));
    // The screenshot run must be able to close itself.
    assert!(!closing_goes_to_tray(&s, true, true));
    // Daily update off: nothing to keep running for, so closing quits.
    s.auto_daily_update = false;
    assert!(!closing_goes_to_tray(&s, true, false));
}

#[test]
fn background_flag_is_recognised() {
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(parse_background_arg(&args(&["vista-shift.exe", "--background"])));
    assert!(!parse_background_arg(&args(&["vista-shift.exe"])));
    assert!(!parse_background_arg(&args(&["vista-shift.exe", "--screenshot", "a.png"])));
}

#[test]
fn autostart_starts_the_app_quietly_in_the_tray() {
    let cmd = autostart_command(std::path::Path::new(r"C:\Apps\VistaShift\VistaShift.exe"));
    assert_eq!(cmd, r#""C:\Apps\VistaShift\VistaShift.exe" --background"#);
}

#[test]
fn an_unseen_picture_is_new_but_the_offline_one_never_is() {
    let mut e = entry("Fresh", "20261217", None);
    e.url = "https://www.bing.com/th?id=OHR.Fresh_UHD.jpg".into();
    assert!(background::pick_is_new("", &e));
    assert!(background::pick_is_new("https://other", &e));
    assert!(!background::pick_is_new(&e.url, &e), "already shown");
    // The app's own picture has no link: there is nothing to download.
    let offline = entry("Mountain", "20261217", Some(Scene::Mountain));
    assert!(!background::pick_is_new("", &offline));
}

#[test]
fn background_checks_happen_at_start_new_day_and_every_15_minutes() {
    // First look at the feed.
    assert!(background::check_is_due(None, "", "20261217"));
    // Same day, only a few minutes later: wait.
    assert!(!background::check_is_due(Some(3), "20261217", "20261217"));
    assert!(!background::check_is_due(Some(14), "20261217", "20261217"));
    // Quarter of an hour later: look again (Bing may have published).
    assert!(background::check_is_due(Some(15), "20261217", "20261217"));
    // The calendar day changed (e.g. the laptop woke up the next morning).
    assert!(background::check_is_due(Some(1), "20261216", "20261217"));
}

#[test]
fn remembering_a_pick_is_what_stops_a_second_download() {
    let mut e = entry("Fresh", "20261217", None);
    e.url = "https://www.bing.com/th?id=OHR.Remembered_UHD.jpg".into();
    background::remember_pick(&e.url);
    // The window loaded it at start-up, so the updater sees nothing new.
    assert!(!background::pick_is_new(&background::seen_pick(), &e));
}

#[test]
fn the_apps_own_window_is_not_found_when_none_is_open() {
    // The test process has no window titled "VistaShift".
    assert_eq!(find_own_window(), None);
}

// ---- 11. autostart -----------------------------------------------------------

#[test]
#[cfg(windows)]
fn autostart_toggles_the_run_entry() {
    fn run_value_exists() -> bool {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "VistaShift",
            ])
            .output()
            .expect("reg query ran");
        out.status.success()
    }

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    // The entry the person really has (if any). Under `cargo test` the
    // registered exe is the test binary, so it must be put back afterwards
    // instead of being left pointing at a throw-away file.
    let original = std::process::Command::new("reg")
        .args(["query", RUN_KEY, "/v", "VistaShift"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| l.contains("REG_SZ"))
                .and_then(|l| l.split_once("REG_SZ"))
                .map(|(_, data)| data.trim().to_string())
        });

    // The WinAPI write must land in the Run key, and the delete must remove it.
    apply_autostart(true);
    assert!(run_value_exists(), "enabling writes the Run entry");
    apply_autostart(false);
    assert!(!run_value_exists(), "disabling removes the Run entry");

    match original {
        Some(data) => {
            let _ = std::process::Command::new("reg")
                .args([
                    "add", RUN_KEY, "/v", "VistaShift", "/t", "REG_SZ", "/d", &data, "/f",
                ])
                .output();
            assert!(run_value_exists(), "the original entry is restored");
        }
        None => assert!(!run_value_exists(), "no entry is left behind"),
    }
}