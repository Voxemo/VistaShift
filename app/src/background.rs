//! The daily update that keeps running while the window is hidden in the tray.
//!
//! It does everything on its own — ask Bing, download the picture, save it,
//! set it as the wallpaper — and only *tells* the window afterwards, so a
//! hidden window that is not drawing cannot hold it up.
//!
//! It checks when the day changes and then every 15 minutes (Bing publishes
//! the new picture at different times in different regions), and only acts
//! when Bing's pick for today is a picture it has not shown yet. A picture the
//! person chose by hand is therefore never overwritten by a re-check.

use crate::{FetchMsg, ImageEntry};
use eframe::egui;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// How often Bing is asked whether a newer picture is out.
const CHECK_EVERY_MINUTES: i64 = 15;
/// After a failed check (offline, just resumed from sleep) try again sooner.
const RETRY_AFTER_MINUTES: i64 = 2;

/// The link of the picture Bing last offered for today, whoever showed it —
/// the window at start-up or this updater.
static SEEN_PICK: Mutex<String> = Mutex::new(String::new());

/// Note which picture is today's pick, so it is not downloaded twice.
pub(crate) fn remember_pick(url: &str) {
    if let Ok(mut seen) = SEEN_PICK.lock() {
        *seen = url.to_string();
    }
}

pub(crate) fn seen_pick() -> String {
    SEEN_PICK.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Is `entry` a picture that has not been shown yet? The app's own offline
/// picture (no link) never counts: there is nothing new to download.
pub(crate) fn pick_is_new(seen: &str, entry: &ImageEntry) -> bool {
    !entry.url.is_empty() && entry.url != seen
}

/// Time for another look at Bing's feed? Yes at the first check, when the
/// calendar day has changed, and when the last check is old enough.
pub(crate) fn check_is_due(
    minutes_since_last_check: Option<i64>,
    last_day: &str,
    today: &str,
) -> bool {
    match minutes_since_last_check {
        None => true,
        Some(minutes) => last_day != today || minutes >= CHECK_EVERY_MINUTES,
    }
}

/// Start the updater thread.
pub(crate) fn spawn(ctx: egui::Context, tx: Sender<FetchMsg>, data_dir: PathBuf) {
    std::thread::spawn(move || {
        // Let the window's own start-up load finish first: when it is showing,
        // it fetches and applies today's picture itself and records it. (A
        // window hidden in the tray does not draw, so then this does it.)
        std::thread::sleep(Duration::from_secs(15));

        let mut last_check = None::<chrono::DateTime<chrono::Local>>;
        let mut last_day = String::new();
        loop {
            let now = chrono::Local::now();
            let today = crate::today_yyyymmdd();
            // Wall-clock minutes, so time spent asleep counts.
            let minutes = last_check.map(|t| (now - t).num_minutes());
            if check_is_due(minutes, &last_day, &today) {
                last_day = today;
                let settings = crate::load_settings(&data_dir);
                let ok = !settings.auto_daily_update
                    || check_for_new_picture(&ctx, &tx, &data_dir, settings.auto_set_wallpaper);
                last_check = Some(if ok {
                    now
                } else {
                    now - chrono::Duration::minutes(CHECK_EVERY_MINUTES - RETRY_AFTER_MINUTES)
                });
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

/// Look at Bing's feed; if today's pick is new, download and apply it.
/// Returns `false` when something went wrong and a retry is worthwhile.
fn check_for_new_picture(
    ctx: &egui::Context,
    tx: &Sender<FetchMsg>,
    data_dir: &std::path::Path,
    set_wallpaper: bool,
) -> bool {
    let Ok(entries) = crate::fetch_archive() else {
        return false;
    };
    let builtin = crate::builtin_entries();
    let today = crate::today_yyyymmdd();
    let Some(entry) = crate::choose_entry(&entries, &builtin, &today).cloned() else {
        return true;
    };
    if !pick_is_new(&seen_pick(), &entry) {
        return true;
    }
    let Ok(bytes) = crate::download_best_quality(&entry.url) else {
        return false;
    };
    let Ok(picture) = crate::decode_picture(&bytes, &entry.date, data_dir) else {
        return false;
    };
    remember_pick(&entry.url);
    if set_wallpaper {
        let _ = crate::set_desktop_wallpaper(&picture.saved_to);
    }
    let _ = tx.send(FetchMsg::Refreshed {
        entries,
        url: entry.url,
        picture,
        wallpaper_set: set_wallpaper,
    });
    ctx.request_repaint();
    true
}
