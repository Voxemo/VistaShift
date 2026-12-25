//! VistaShift — an open source wallpaper refresher.
//!
//! The crate is split so the business logic can be tested without opening a
//! window: everything lives in this library, and `main.rs` is a thin shell
//! that just calls [`run`].
//!
//! - [`theme`] — the design tokens for the two looks (Twilight / Daybreak).
//! - [`widgets`] — reusable, presentation-only building blocks.
//! - [`components`] — the screen sections, composed from tokens and widgets.
//! - [`background`] — the daily update that keeps running while the window is
//!   hidden in the system tray.
//! - `tray` — the system-tray icon and the single-instance lock.
//! - This crate root — the app state, the data fetching, and the Windows
//!   integration (wallpaper, autostart, window chrome).

mod background;
pub mod components;
pub mod theme;
mod tray;
pub mod widgets;

#[cfg(test)]
mod tests;

use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

pub const APP_TITLE: &str = "VistaShift";
const ARCHIVE_BASE: &str = "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt=";
const DEFAULT_MARKET: &str = "en-US";

/// Bing's English-language markets. Each market switches to the new daily
/// picture at its own time, so asking for the person's own region (instead of
/// always en-US) shows today's picture hours earlier — in India, en-US is
/// still a day behind for much of the morning. Other languages are not used,
/// so picture titles stay in English like the rest of the app.
const ENGLISH_MARKETS: [&str; 11] = [
    "en-AU", "en-CA", "en-GB", "en-ID", "en-IN", "en-MY", "en-NZ", "en-PH", "en-SG", "en-US",
    "en-ZA",
];

/// The Bing market that matches a Windows locale name such as `en-IN`,
/// `hi-IN` or `sr-Latn-RS`: the English market of the same region, else en-US.
pub fn market_for_locale(locale: &str) -> &'static str {
    let region = locale.rsplit(['-', '_']).next().unwrap_or("").to_ascii_uppercase();
    ENGLISH_MARKETS
        .iter()
        .copied()
        .find(|m| m.ends_with(&format!("-{region}")))
        .unwrap_or(DEFAULT_MARKET)
}

pub(crate) fn archive_url(market: &str) -> String {
    format!("{ARCHIVE_BASE}{market}")
}

/// The person's Windows locale name (e.g. `en-IN`), if it can be read.
fn system_locale() -> Option<String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
        }
        let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 1 {
            return Some(String::from_utf16_lossy(&buf[..(n as usize - 1)]));
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// A picture the app draws itself — the offline stand-in for Bing's picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Mountain,
}

/// One picture in the app: either downloaded from Bing's feed (url set) or
/// drawn by the app itself (scene set).
#[derive(Clone)]
pub struct ImageEntry {
    pub title: String,
    pub copyright: String,
    pub url: String,
    pub date: String, // yyyymmdd — the day the picture is featured
    pub scene: Option<Scene>, // Some(_) = drawn by the app, None = downloaded
}

/// A picture decoded on a worker thread, so the window never stalls.
pub(crate) struct DecodedImage {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The size of the picture as downloaded (and saved as the wallpaper);
    /// `width`/`height` describe the possibly smaller on-screen preview.
    pub(crate) source_size: (u32, u32),
    pub(crate) rgba: Vec<u8>,
    pub(crate) saved_to: PathBuf,
}

/// A small preview picture for the recent-pictures strip, decoded on a
/// worker thread (no file is saved — the strip only needs pixels).
pub(crate) struct DecodedThumb {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

pub(crate) enum FetchMsg {
    List(Vec<ImageEntry>),
    Decoded(u64, DecodedImage),
    /// A recent-picture thumbnail has arrived (index into the entry list).
    Thumb(usize, DecodedThumb),
    /// The background updater found, downloaded and (optionally) applied a
    /// newer picture while the window may have been hidden in the tray.
    Refreshed {
        entries: Vec<ImageEntry>,
        url: String,
        picture: DecodedImage,
        wallpaper_set: bool,
    },
    Status(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    #[serde(default = "default_yes")]
    pub show_info_in_app: bool,
    #[serde(default)]
    pub open_in_browser: bool,
    #[serde(default = "default_yes")]
    pub auto_set_wallpaper: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default = "default_yes")]
    pub auto_daily_update: bool,
    /// The look: dark "Twilight" or light "Daybreak". Older settings files
    /// without this field fall back to the default (Twilight).
    #[serde(default)]
    pub theme: theme::ThemeMode,
}

fn default_yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_info_in_app: true,
            open_in_browser: false,
            auto_set_wallpaper: true,
            start_with_windows: false,
            auto_daily_update: true,
            theme: theme::ThemeMode::default(),
        }
    }
}

#[derive(Clone)]
pub enum LoadState {
    Loading,
    Ready,
    Failed(String),
}

pub struct WallpaperApp {
    pub(crate) entries: Vec<ImageEntry>,
    pub(crate) selected: usize,
    pub(crate) state: LoadState,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// The pixel size of the loaded picture as downloaded — the quality the
    /// wallpaper really has.
    pub(crate) source_size: Option<(u32, u32)>,
    /// The embedded logo, shown in the header.
    pub(crate) logo: Option<egui::TextureHandle>,
    /// One preview per recent picture, as it arrives (index = entry index).
    pub(crate) thumbs: HashMap<usize, egui::TextureHandle>,
    /// Horizontal offset of the recent-pictures strip (arrow buttons).
    pub(crate) recent_scroll_x: f32,
    wallpaper_path: Option<PathBuf>,
    pub(crate) status: String,
    pub(crate) settings: Settings,
    pub(crate) last_saved: Settings,
    frame_count: u32,
    load_seq: u64,
    screenshot_path: Option<PathBuf>,
    /// Started with `--background`: the window is hidden to the tray as soon
    /// as eframe has shown it after its first frame (it cannot start hidden).
    start_hidden: bool,
    rx: Option<Receiver<FetchMsg>>,
    pub(crate) tx: Sender<FetchMsg>,
    pub(crate) data_dir: PathBuf,
    /// The chrome (title bar / taskbar) the app last applied, so the theme
    /// toggle only touches Windows when the look actually changes.
    last_chrome: Option<theme::ThemeMode>,
}

impl WallpaperApp {
    fn new(ctx: egui::Context, screenshot_path: Option<PathBuf>, start_hidden: bool) -> Self {
        let data_dir = data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let settings = load_settings(&data_dir);
        let (tx, rx) = mpsc::channel();
        spawn_fetch(tx.clone());
        if screenshot_path.is_none() {
            background::spawn(ctx.clone(), tx.clone(), data_dir.clone());
        }
        // The header shows the app's own logo mark.
        let logo = logo_pixels(96).map(|(w, h, rgba)| {
            ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
                egui::TextureOptions::LINEAR,
            )
        });
        Self {
            entries: Vec::new(),
            selected: 0,
            state: LoadState::Loading,
            texture: None,
            source_size: None,
            logo,
            thumbs: HashMap::new(),
            recent_scroll_x: 0.0,
            wallpaper_path: None,
            status: "Fetching the newest picture from Bing's servers…".into(),
            last_saved: settings.clone(),
            settings,
            frame_count: 0,
            load_seq: 0,
            screenshot_path,
            start_hidden,
            rx: Some(rx),
            tx,
            data_dir,
            last_chrome: None,
        }
    }

    fn poll_messages(&mut self, ctx: &egui::Context) {
        let mut messages = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                messages.push(msg);
            }
        }
        for msg in messages {
            match msg {
                FetchMsg::List(entries) => {
                    if !entries.is_empty() {
                        self.entries = entries;
                        if self.selected >= self.entries.len() {
                            self.selected = 0;
                        }
                        // Show the picture chosen for today's date, then ask
                        // the workers for a small preview of every entry so
                        // the strip shows real wallpapers, not placeholders.
                        let builtin = builtin_entries();
                        let today = today_yyyymmdd();
                        if let Some(entry) =
                            choose_entry(&self.entries, &builtin, &today).cloned()
                        {
                            // The background updater must not fetch it again.
                            background::remember_pick(&entry.url);
                            // Mark today's card (the feed can run a day ahead).
                            self.selected = self
                                .entries
                                .iter()
                                .position(|e| e.url == entry.url && e.date == entry.date)
                                .unwrap_or(0);
                            self.load_entry(entry);
                        }
                        self.spawn_thumbnails();
                        // Say plainly whether today's picture is on Bing yet,
                        // so a one-day gap is explained instead of looking
                        // like a bug — in both directions (Bing early or late).
                        if let Some(latest) = self.entries.first() {
                            self.status = latest_status(latest, &today);
                        }
                    }
                }
                FetchMsg::Decoded(seq, img) => {
                    // Only the newest load counts: an older download that
                    // lands late must not overwrite the picture just picked.
                    if seq == self.load_seq {
                        self.apply_decoded(ctx, img);
                    }
                }
                FetchMsg::Thumb(i, thumb) => {
                    if i < self.entries.len() {
                        let color = egui::ColorImage::from_rgba_unmultiplied(
                            [thumb.width as usize, thumb.height as usize],
                            &thumb.rgba,
                        );
                        self.thumbs.insert(
                            i,
                            ctx.load_texture(
                                &format!("thumb_{i}"),
                                color,
                                egui::TextureOptions::LINEAR,
                            ),
                        );
                    }
                }
                FetchMsg::Refreshed {
                    entries,
                    url,
                    picture,
                    wallpaper_set,
                } => {
                    // The background updater brought a newer picture (maybe
                    // while the window was hidden): show it and refresh the
                    // recent strip. A load still in flight must not undo it.
                    self.load_seq += 1;
                    self.selected = entries.iter().position(|e| e.url == url).unwrap_or(0);
                    self.entries = entries;
                    self.thumbs.clear();
                    self.show_decoded(ctx, &picture);
                    self.spawn_thumbnails();
                    self.status = if wallpaper_set {
                        "A new picture is out — it is on your desktop.".into()
                    } else {
                        "A new picture is out — press “Set as wallpaper” to use it.".into()
                    };
                }
                FetchMsg::Status(msg) => self.status = msg,
                FetchMsg::Failed(msg) => self.state = LoadState::Failed(msg),
            }
        }
    }

    /// Put a decoded picture on screen (without touching the desktop).
    fn show_decoded(&mut self, ctx: &egui::Context, img: &DecodedImage) {
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [img.width as usize, img.height as usize],
            &img.rgba,
        );
        self.texture = Some(ctx.load_texture(
            "wallpaper",
            color,
            egui::TextureOptions::LINEAR,
        ));
        self.wallpaper_path = Some(img.saved_to.clone());
        self.source_size = Some(img.source_size);
        self.state = LoadState::Ready;
    }

    /// Show a picture that was downloaded and decoded on a worker thread.
    fn apply_decoded(&mut self, ctx: &egui::Context, img: DecodedImage) {
        self.show_decoded(ctx, &img);
        if self.settings.auto_set_wallpaper {
            self.set_wallpaper_async(img.saved_to);
        } else {
            self.status = "Picture ready — press “Set as wallpaper” when you like it."
                .into();
        }
    }

    /// Load one picture on a worker thread (downloaded or drawn by the app),
    /// so clicking never freezes the window.
    pub(crate) fn load_entry(&mut self, entry: ImageEntry) {
        self.load_seq += 1;
        let seq = self.load_seq;
        self.state = LoadState::Loading;
        self.status = "Loading that picture…".into();
        let data_dir = self.data_dir.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let bytes = match entry.scene {
                Some(scene) => scene_bytes(scene),
                None if entry.url.is_empty() => gradient_bytes(),
                None => download_best_quality(&entry.url).unwrap_or_else(|_| gradient_bytes()),
            };
            match decode_picture(&bytes, &entry.date, &data_dir) {
                Ok(decoded) => {
                    let _ = tx.send(FetchMsg::Decoded(seq, decoded));
                }
                Err(e) => {
                    let _ = tx
                        .send(FetchMsg::Failed(format!("Could not read the picture ({e}).")));
                }
            }
        });
    }

    /// Fetch a small preview for every recent picture, off the UI thread, so
    /// the strip shows the actual wallpapers. Each card keeps its brand
    /// gradient as the placeholder until its thumbnail arrives.
    fn spawn_thumbnails(&self) {
        let tx = self.tx.clone();
        let entries = self.entries.clone();
        std::thread::spawn(move || {
            for (i, entry) in entries.iter().enumerate() {
                let bytes = match entry.scene {
                    Some(scene) => scene_bytes(scene),
                    None if entry.url.is_empty() => gradient_bytes(),
                    None => download_image(&thumbnail_url(&entry.url))
                        .unwrap_or_else(|_| gradient_bytes()),
                };
                let Ok(dyn_img) = image::load_from_memory(&bytes) else {
                    continue; // The card keeps its gradient placeholder.
                };
                let thumb = dyn_img
                    .resize_exact(480, 270, image::imageops::FilterType::Lanczos3)
                    .to_rgba8();
                let _ = tx.send(FetchMsg::Thumb(
                    i,
                    DecodedThumb {
                        width: thumb.width(),
                        height: thumb.height(),
                        rgba: thumb.into_raw(),
                    },
                ));
            }
        });
    }

    fn ui(&mut self, ctx: &egui::Context) {
        // The look comes from the settings (Twilight by default); the theme
        // module maps its tokens onto egui's style before anything is drawn.
        let look = theme::Theme::from_mode(self.settings.theme);
        ctx.style_mut(|style| look.apply(style));

        // Top bar: the logo, the app name, the clock, and the theme toggle.
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::none()
                    .fill(look.surface)
                    .inner_margin(theme::margin(look.space_2, 10.0)),
            )
            .show(ctx, |ui| {
                components::header(ui, &look, self);
            });

        // Status line at the bottom: the app's honest one-line status.
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::none()
                    .fill(look.surface)
                    .inner_margin(theme::margin(16.0, 7.0)),
            )
            .show(ctx, |ui| {
                components::status_bar(ui, &look, self);
            });

        // The sidebar content (source card, today's info, actions, toggles)
        // lives in components::sidebar_controls and is placed by the
        // responsive layout in the central panel below.

        // Centre: the picture itself.
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(look.canvas)
                    .inner_margin(egui::Margin::same(look.space_2)),
            )
            .show(ctx, |ui| {
                if components::is_wide_layout(ui.available_width()) {
                    // Two columns: the picture column expands, the sidebar is
                    // capped at 340px and scrolls inside its own frame.
                    let panel_h = ui.available_height();
                    ui.horizontal_top(|ui| {
                        let side_w = 340.0;
                        let left_w = (ui.available_width() - side_w - look.space_2).max(240.0);
                        ui.vertical(|ui| {
                            ui.set_width(left_w);
                            components::wallpaper_hero(ui, &look, self);
                            ui.add_space(look.space_3);
                            components::recent_strip(ui, &look, self);
                        });
                        ui.add_space(look.space_2);
                        egui::Frame::none()
                            .fill(look.surface)
                            .stroke(egui::Stroke::new(1.0_f32, look.border))
                            .rounding(look.radius_lg)
                            .inner_margin(egui::Margin::same(look.space_2))
                            .show(ui, |ui| {
                                ui.set_width(side_w - 32.0);
                                // Fill the panel height (minus the frame's own
                                // inner margins) so the sidebar reaches the
                                // bottom of the window.
                                ui.set_min_height((panel_h - 2.0 * look.space_2).max(240.0));
                                egui::ScrollArea::vertical()
                                    .id_salt("sidebar_scroll")
                                    .show(ui, |ui| {
                                        // Frames and scroll areas inherit the
                                        // parent's layout — pin the vertical stack.
                                        ui.with_layout(
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                components::sidebar_controls(ui, &look, self);
                                            },
                                        );
                                    });
                            });
                    });
                } else {
                    // Below the breakpoint everything stacks, and the whole
                    // column scrolls so nothing is ever clipped.
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("stacked_main")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                components::wallpaper_hero(ui, &look, self);
                                ui.add_space(look.space_3);
                                components::recent_strip(ui, &look, self);
                                ui.add_space(look.space_3);
                                egui::Frame::none()
                                    .fill(look.surface)
                                    .stroke(egui::Stroke::new(1.0_f32, look.border))
                                    .rounding(look.radius_lg)
                                    .inner_margin(egui::Margin::same(look.space_2))
                                    .show(ui, |ui| {
                                        ui.with_layout(
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                components::sidebar_controls(ui, &look, self);
                                            },
                                        );
                                    });
                            });
                    });
                }
            });
    }

    pub(crate) fn set_wallpaper_clicked(&mut self) {
        match &self.wallpaper_path {
            Some(path) => self.set_wallpaper_async(path.clone()),
            None => self.status = "No picture yet — wait for it to load.".into(),
        }
    }

    /// Change the desktop wallpaper on a worker thread: Windows broadcasts the
    /// change and can block for a moment, so the window must not wait for it.
    fn set_wallpaper_async(&mut self, path: PathBuf) {
        self.status = "Setting your wallpaper…".into();
        let tx = self.tx.clone();
        let quality = self.source_size.map(quality_label);
        std::thread::spawn(move || {
            let msg = match set_desktop_wallpaper(&path) {
                Ok(()) => match quality {
                    Some(q) => format!("Wallpaper is set on your desktop — {q}."),
                    None => "Wallpaper is set on your desktop.".to_string(),
                },
                Err(e) => format!("Could not set the wallpaper: {e}"),
            };
            let _ = tx.send(FetchMsg::Status(msg));
        });
    }
}

impl eframe::App for WallpaperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;

        // `--background`: eframe shows the window after the first frame, so
        // send it to the tray right after that (it was opened off-screen, so
        // nothing flashes on the desktop).
        if self.start_hidden && self.frame_count >= 2 && tray::is_ready() {
            self.start_hidden = false;
            tray::hide_main_window();
        }

        // Closing the window hides the app to the system tray, so the daily
        // wallpaper update keeps going; the tray menu's Exit really quits.
        if closing_goes_to_tray(
            &self.settings,
            tray::is_ready(),
            self.screenshot_path.is_some(),
        ) && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_main_window();
            tray::hint_once();
        }

        self.poll_messages(ctx);
        self.ui(ctx);

        // Follow the theme with the window's own chrome: the title bar is
        // painted in the app's colours, so it reads as part of the design
        // instead of a foreign strip. Per-window only — the system-wide
        // light/dark preference is left untouched.
        if self.last_chrome != Some(self.settings.theme) {
            self.last_chrome = Some(self.settings.theme);
            let dark = self.settings.theme == theme::ThemeMode::Twilight;
            let t = match self.settings.theme {
                theme::ThemeMode::Twilight => crate::theme::Theme::twilight(),
                theme::ThemeMode::Daybreak => crate::theme::Theme::daybreak(),
            };
            std::thread::spawn(move || apply_window_chrome(dark, t.canvas, t.text_primary));
        }

        // Keep drawing even when the window is not focused (needed for
        // screenshots): repaint quickly while loading, gently when idle, so
        // clicks and window moves stay smooth.
        let delay = match self.state {
            LoadState::Loading => 100,
            _ => 250,
        };
        ctx.request_repaint_after(Duration::from_millis(delay));

        // Wait for the picture to actually arrive before saving, so the
        // screenshot shows the finished window, not just the spinner.
        let not_loading = !matches!(self.state, LoadState::Loading);
        if self.frame_count >= 120 && not_loading {
            if let Some(path) = self.screenshot_path.clone() {
                if let Some(hwnd) = find_own_window() {
                    if capture_window(hwnd, &path).is_ok() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Data fetching

pub(crate) fn spawn_fetch(tx: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        match fetch_archive() {
            Ok(entries) => {
                let _ = tx.send(FetchMsg::List(entries));
            }
            Err(_) => {
                // Offline: show the app's own picture instead.
                let _ = tx.send(FetchMsg::List(builtin_entries()));
            }
        }
    });
}

fn fetch_archive() -> Result<Vec<ImageEntry>, String> {
    let market = system_locale()
        .map(|l| market_for_locale(&l))
        .unwrap_or(DEFAULT_MARKET);
    // The person's own market first; en-US as the safety net.
    fetch_archive_for(market).or_else(|e| {
        if market == DEFAULT_MARKET {
            Err(e)
        } else {
            fetch_archive_for(DEFAULT_MARKET)
        }
    })
}

fn fetch_archive_for(market: &str) -> Result<Vec<ImageEntry>, String> {
    let resp = ureq::get(&archive_url(market))
        .set("User-Agent", "VistaShift/1.0")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| e.to_string())?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    parse_archive(&body)
}

/// Turn Bing's feed response into picture entries. Split from the download so
/// the parsing can be tested without the internet.
pub fn parse_archive(body: &str) -> Result<Vec<ImageEntry>, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("bad response: {e}"))?;
    let images = json["images"]
        .as_array()
        .ok_or_else(|| "no pictures in the response".to_string())?;
    let mut entries = Vec::new();
    for im in images {
        let url_path = im["url"].as_str().unwrap_or("");
        // The picture is featured on its startdate; enddate is the next day,
        // which is what made pictures look like they belonged to yesterday.
        let date = im["startdate"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| im["enddate"].as_str())
            .unwrap_or("")
            .to_string();
        entries.push(ImageEntry {
            title: im["title"].as_str().unwrap_or("Untitled").to_string(),
            copyright: im["copyright"].as_str().unwrap_or("").to_string(),
            url: format!("https://www.bing.com{url_path}"),
            date,
            scene: None,
        });
    }
    if entries.is_empty() {
        return Err("no pictures in the response".into());
    }
    Ok(entries)
}

/// Bing's feed links the 1920x1080 rendition (a ~300 KB re-compressed file),
/// which looks soft when it is stretched over a 1440p / 4K / high-DPI screen.
/// The same picture is also published in its original 3840x2160 quality under
/// `…_UHD.jpg`. This turns a feed link like
/// `…/th?id=OHR.Name_EN-US123_1920x1080.jpg&rf=…` into
/// `…/th?id=OHR.Name_EN-US123_UHD.jpg`, or `None` if the link has no
/// `_<width>x<height>.jpg` suffix to replace.
pub(crate) fn uhd_url(url: &str) -> Option<String> {
    let jpg_end = url.find(".jpg")?;
    let head = &url[..jpg_end];
    let (base, size) = head.rsplit_once('_')?;
    let (w, h) = size.split_once('x')?;
    let is_number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !is_number(w) || !is_number(h) {
        return None;
    }
    Some(format!("{base}_UHD.jpg"))
}

/// A short, honest description of a picture's quality, e.g.
/// `3840 × 2160 · UHD` — so it is visible which version is on the desktop.
pub fn quality_label((width, height): (u32, u32)) -> String {
    if width >= 3840 {
        format!("{width} × {height} · UHD")
    } else if width >= 2560 {
        format!("{width} × {height} · QHD")
    } else if width >= 1920 {
        format!("{width} × {height} · Full HD")
    } else {
        format!("{width} × {height}")
    }
}

/// Download a picture in the best quality Bing offers: the original UHD file
/// first, falling back to the standard link if UHD is not available.
fn download_best_quality(url: &str) -> Result<Vec<u8>, String> {
    if let Some(uhd) = uhd_url(url) {
        if let Ok(bytes) = download_image(&uhd) {
            return Ok(bytes);
        }
    }
    download_image(url)
}

fn download_image(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "VistaShift/1.0")
        .timeout(Duration::from_secs(60))
        .call()
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf)
        .map_err(|e| e.to_string())?;
    if buf.is_empty() {
        return Err("empty picture".into());
    }
    Ok(buf)
}

/// Bing resizes its pictures with the `rs` parameter — a small size keeps the
/// strip's previews quick to load without blurring them on high-DPI screens.
pub(crate) fn thumbnail_url(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}rs=480x270")
}

/// How many downloaded wallpapers are kept on disk (UHD files are ~3.6 MB).
const KEEP_WALLPAPERS: usize = 14;

/// A small, stable fingerprint of a file's bytes (FNV-1a, folded to 32 bits).
pub(crate) fn fingerprint(bytes: &[u8]) -> u32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash ^ (hash >> 32)) as u32
}

/// Delete the oldest saved wallpapers beyond `keep`, never the `current` one
/// (the file Windows is showing).
pub(crate) fn prune_old_wallpapers(dir: &Path, current: &Path, keep: usize) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = read
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("wallpaper_") && name.ends_with(".jpg")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0)); // newest first
    for (_, path) in files.into_iter().skip(keep) {
        if path != current {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The widest picture shown on screen. The wallpaper file keeps every pixel
/// Bing sent; only the in-app preview is shrunk (with a high-quality filter),
/// which keeps it crisp and avoids holding a 33 MB 4K texture on the GPU.
const PREVIEW_MAX_WIDTH: u32 = 2560;

/// Decode and save a downloaded picture. Runs on a worker thread.
///
/// The original bytes are saved untouched, so the wallpaper is always the full
/// quality download.
fn decode_picture(bytes: &[u8], date: &str, data_dir: &Path) -> Result<DecodedImage, String> {
    let mut dyn_img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let source_size = (dyn_img.width(), dyn_img.height());
    if dyn_img.width() > PREVIEW_MAX_WIDTH {
        let height = (dyn_img.height() as u64 * PREVIEW_MAX_WIDTH as u64
            / dyn_img.width() as u64)
            .max(1) as u32;
        dyn_img = dyn_img.resize_exact(
            PREVIEW_MAX_WIDTH,
            height,
            image::imageops::FilterType::Lanczos3,
        );
    }
    let rgba = dyn_img.to_rgba8();
    let stamp = if date.len() == 8 {
        date.to_string()
    } else {
        today_yyyymmdd()
    };
    // The name carries a fingerprint of the pixels: Windows keeps showing its
    // cached copy when a wallpaper path is re-applied, so a different picture
    // (or a better-quality download) must never reuse an earlier file name.
    let saved_to = data_dir.join(format!("wallpaper_{stamp}_{:08x}.jpg", fingerprint(bytes)));
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&saved_to, bytes);
    prune_old_wallpapers(data_dir, &saved_to, KEEP_WALLPAPERS);
    Ok(DecodedImage {
        width: rgba.width(),
        height: rgba.height(),
        source_size,
        rgba: rgba.into_raw(),
        saved_to,
    })
}

/// The app's own picture, used when Bing's feed cannot be reached: a soft
/// mountain scene at first light.
pub fn builtin_entries() -> Vec<ImageEntry> {
    let today = chrono::Local::now().date_naive();
    vec![ImageEntry {
        title: "Mountain at first light".into(),
        copyright: "Drawn by VistaShift — the offline stand-in for Bing's daily picture".into(),
        url: String::new(),
        date: today.format("%Y%m%d").to_string(),
        scene: Some(Scene::Mountain),
    }]
}

/// Pick the picture to show: the one that belongs to the local day, or the
/// app's own picture when the feed is unreachable.
///
/// Bing's feed can run a day ahead of the local calendar (it publishes
/// tomorrow's picture early) or a day behind (today's picture appears late),
/// so "the newest entry" is not always "today's picture". The picture that
/// belongs to the local day wins first.
pub fn choose_entry<'a>(
    feed: &'a [ImageEntry],
    builtin: &'a [ImageEntry],
    today: &str,
) -> Option<&'a ImageEntry> {
    todays_entry(feed, today).or_else(|| builtin.first())
}

/// The entry that belongs to the picture on screen: the card picked in the
/// recent strip, or — before there is a feed — today's pick. The caption and
/// the info card must describe this picture, never always today's.
pub fn entry_on_screen<'a>(
    feed: &'a [ImageEntry],
    selected: usize,
    builtin: &'a [ImageEntry],
    today: &str,
) -> Option<&'a ImageEntry> {
    feed.get(selected)
        .or_else(|| choose_entry(feed, builtin, today))
}

/// The picture that belongs to the local date:
/// 1. the entry whose featured day is exactly today;
/// 2. otherwise the newest entry that is not in the future;
/// 3. otherwise the first entry (the whole feed is future-dated).
fn todays_entry<'a>(entries: &'a [ImageEntry], today: &str) -> Option<&'a ImageEntry> {
    if let Some(e) = entries.iter().find(|e| e.date == today) {
        return Some(e);
    }
    if let Some(e) = entries
        .iter()
        .filter(|e| !e.date.is_empty() && e.date.as_str() <= today)
        .max_by(|a, b| a.date.cmp(&b.date))
    {
        return Some(e);
    }
    entries.first()
}

/// The info card's heading, matching what the picture really is.
pub fn heading_for(entry: &ImageEntry, today: &str) -> &'static str {
    if entry.date == today {
        "Today's picture"
    } else {
        "Picture info"
    }
}

/// The status line for the newest feed picture — honest about whether
/// today's picture is published yet.
fn latest_status(entry: &ImageEntry, today: &str) -> String {
    if entry.date.is_empty() {
        return "Picture ready.".into();
    }
    if entry.date == today {
        format!(
            "Today's picture ({}) is on Bing — setting it on your desktop.",
            pretty_date(&entry.date)
        )
    } else if entry.date.as_str() < today {
        format!(
            "Bing hasn't published today's picture for your region yet — showing the newest one ({}) for now. The app switches over by itself as soon as today's appears.",
            pretty_date(&entry.date)
        )
    } else {
        format!(
            "Bing's feed runs ahead — its newest picture is for {}. The app shows the one for your date ({}) instead.",
            pretty_date(&entry.date),
            pretty_date(today)
        )
    }
}

/// A pleasant generated gradient, used when there is no picture to download.
fn gradient_bytes() -> Vec<u8> {
    let img = image::RgbImage::from_fn(1920, 1080, |_, y| {
        let t = y as f32 / 1080.0;
        image::Rgb([
            (30.0 + t * 30.0) as u8,
            (45.0 + t * 95.0) as u8,
            (95.0 + t * 75.0) as u8,
        ])
    });
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .ok();
    buf
}

// ---------------------------------------------------------------------------
// Pictures the app draws itself

/// A picture the app draws for an entry without a download: a soft mountain
/// scene — warm pink-lit peaks above a snowy spruce forest.
fn scene_bytes(scene: Scene) -> Vec<u8> {
    let img = match scene {
        Scene::Mountain => mountain_image(),
    };
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .ok();
    buf
}

/// A soft mountain scene: warm pink-lit peaks above a snowy spruce forest.
fn mountain_image() -> image::RgbImage {
    image::RgbImage::from_fn(1920, 1080, |x, y| {
        let xf = x as f64;
        let yf = y as f64;
        let ridge = 360.0 + 90.0 * (xf / 260.0).sin() + 45.0 * (xf / 90.0 + 1.2).sin();
        if yf < ridge {
            // Sky: pale rose above, softening downwards.
            let t = yf / 1080.0;
            image::Rgb([
                (236.0 - t * 50.0).clamp(0.0, 255.0) as u8,
                (198.0 - t * 60.0).clamp(0.0, 255.0) as u8,
                (210.0 - t * 40.0).clamp(0.0, 255.0) as u8,
            ])
        } else if yf < ridge + 260.0 {
            // Sunlit peaks: warm pink and orange, brighter near the ridge.
            let d = (yf - ridge) / 260.0;
            image::Rgb([
                (252.0 - d * 70.0).clamp(0.0, 255.0) as u8,
                (168.0 - d * 70.0).clamp(0.0, 255.0) as u8,
                (148.0 - d * 55.0).clamp(0.0, 255.0) as u8,
            ])
        } else {
            // Snowy spruce forest: deep green with a lighter snow speckle.
            let speckle = 16.0 * (xf / 24.0).sin() * (yf / 30.0).sin();
            image::Rgb([
                (54.0 + speckle).clamp(0.0, 255.0) as u8,
                (86.0 + speckle).clamp(0.0, 255.0) as u8,
                (76.0 + speckle).clamp(0.0, 255.0) as u8,
            ])
        }
    })
}

/// Today's date as yyyymmdd, in the local time zone.
pub fn today_yyyymmdd() -> String {
    chrono::Local::now().format("%Y%m%d").to_string()
}

/// The local date, time and time-zone offset, shown in the top bar so the
/// person can see the app follows the local clock rather than a fixed one —
/// the kind of thing that makes a wallpaper look a day old or switch over at
/// the wrong hour.
pub(crate) fn local_clock_line() -> String {
    let now = chrono::Local::now();
    format!(
        "Your laptop: {} · UTC{}",
        now.format("%a %b %d, %Y %H:%M"),
        now.format("%:z")
    )
}

pub fn pretty_date(raw: &str) -> String {
    if raw.len() == 8 {
        if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, "%Y%m%d") {
            return d.format("%b %d, %Y").to_string();
        }
    }
    if raw.is_empty() {
        "Today".into()
    } else {
        raw.to_string()
    }
}

fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("VistaShift")
    } else {
        PathBuf::from("wallpapers")
    }
}

/// The file where the app remembers the settings.
fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn load_settings(data_dir: &Path) -> Settings {
    std::fs::read_to_string(settings_path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_else(Settings::default)
}

pub fn save_settings(data_dir: &Path, settings: &Settings) {
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(settings_path(data_dir), json);
    }
}

/// Start (or stop) the app running when Windows starts, the same way the
/// installed wallpaper app keeps its own autostart entry in the registry.
/// Written through the WinAPI directly, so no console window ever flashes.
pub(crate) fn apply_autostart(enabled: bool) {
    #[cfg(windows)]
    {
        use winapi::um::winnt::{KEY_WRITE, REG_SZ};
        use winapi::um::winreg::{
            HKEY_CURRENT_USER, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
        };

        // HKCU\Software\Microsoft\Windows\CurrentVersion\Run
        let sub_key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value_name: Vec<u16> = "VistaShift"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let mut hkey = std::ptr::null_mut();
            // 0 = REG_OPTION_NON_VOLATILE: the entry survives reboots.
            let opened = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub_key.as_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                KEY_WRITE,
                std::ptr::null_mut(),
                &mut hkey,
                std::ptr::null_mut(),
            );
            if opened == 0 && !hkey.is_null() {
                if enabled {
                    if let Ok(exe) = std::env::current_exe() {
                        let data = autostart_command(&exe)
                            .encode_utf16()
                            .chain(std::iter::once(0))
                            .collect::<Vec<u16>>();
                        RegSetValueExW(
                            hkey,
                            value_name.as_ptr(),
                            0,
                            REG_SZ,
                            data.as_ptr() as *const winapi::shared::minwindef::BYTE,
                            ((data.len() - 1) * 2) as u32,
                        );
                    }
                } else {
                    RegDeleteValueW(hkey, value_name.as_ptr());
                }
                RegCloseKey(hkey);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
    }
}

// ---------------------------------------------------------------------------
// Windows integration

/// Paint the window's title bar in the app's own colours, so the chrome
/// blends into the design the way Electron apps that draw their own title
/// bars do. This is per-window only — no system-wide light/dark preference
/// is touched.
///
/// On Windows 11 the caption and text colours are set directly (DWMWA_
/// CAPTION_COLOR / DWMWA_TEXT_COLOR), matching the theme exactly. On older
/// builds those attributes don't exist, so the immersive dark-mode flag
/// (20, or 19 on the oldest) keeps the title bar dark for Twilight and
/// light for Daybreak.
fn apply_window_chrome(dark: bool, caption: egui::Color32, text: egui::Color32) {
    #[cfg(windows)]
    {
        // COLORREF is 0x00BBGGRR.
        let caption_ref =
            caption.r() as u32 | (caption.g() as u32) << 8 | (caption.b() as u32) << 16;
        let text_ref = text.r() as u32 | (text.g() as u32) << 8 | (text.b() as u32) << 16;

        if let Some(hwnd) = find_own_window() {
            let hwnd = hwnd as winapi::shared::windef::HWND;
            unsafe {
                use winapi::um::dwmapi::DwmSetWindowAttribute;
                // 1. The exact theme colours (Windows 11).
                for (attribute, value) in [(35u32, caption_ref), (36u32, text_ref)] {
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        attribute,
                        &value as *const u32 as *const winapi::ctypes::c_void,
                        std::mem::size_of::<u32>() as u32,
                    );
                }
                // 2. Older builds fall back to the dark-mode flag.
                let on: i32 = if dark { 1 } else { 0 };
                for attribute in [20u32, 19u32] {
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        attribute,
                        &on as *const i32 as *const winapi::ctypes::c_void,
                        std::mem::size_of::<i32>() as u32,
                    );
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (dark, caption, text);
    }
}

fn set_desktop_wallpaper(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SystemParametersInfoW(
                    uiAction: u32,
                    uiParam: u32,
                    pvParam: *mut std::os::raw::c_void,
                    fWinIni: u32,
                ) -> i32;
            }
            const SPI_SETDESKWALLPAPER: u32 = 20;
            const SPIF_UPDATEINIFILE: u32 = 0x01;
            const SPIF_SENDCHANGE: u32 = 0x02;
            if SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                wide.as_ptr() as *mut std::os::raw::c_void,
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            ) != 0
            {
                Ok(())
            } else {
                Err("Windows refused the wallpaper change".into())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Changing the wallpaper is only implemented for Windows".into())
    }
}

pub(crate) fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use winapi::um::shellapi::ShellExecuteW;
        use winapi::um::winuser::SW_SHOWNORMAL;

        let operation: Vec<u16> = "open"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = url
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Find the app's own window: the top-level window of this process with the
/// app's title (hidden windows included, so it also works while the app sits
/// in the tray). Used for the screenshot option, theming the title bar, and
/// showing/hiding the window. Matching on the process means a folder or page
/// that happens to be called "VistaShift" is never picked up by mistake.
pub(crate) fn find_own_window() -> Option<isize> {
    #[cfg(windows)]
    {
        use winapi::shared::minwindef::{BOOL, LPARAM};
        use winapi::shared::windef::HWND;
        use winapi::um::winuser::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId};

        struct Search {
            pid: u32,
            found: Option<isize>,
        }

        unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let search = unsafe { &mut *(lparam as *mut Search) };
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
            if pid != search.pid {
                return 1;
            }
            let mut title = [0u16; 128];
            let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
            if len > 0 && String::from_utf16_lossy(&title[..len as usize]) == APP_TITLE {
                search.found = Some(hwnd as isize);
                return 0; // stop looking
            }
            1
        }

        let mut search = Search {
            pid: std::process::id(),
            found: None,
        };
        unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
        search.found
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Whether closing the window should hide the app to the tray instead of
/// quitting: only while the tray icon is up and the daily update — the reason
/// to keep running — is switched on. Never during the `--screenshot` run.
pub(crate) fn closing_goes_to_tray(settings: &Settings, tray_ready: bool, screenshot: bool) -> bool {
    tray_ready && !screenshot && settings.auto_daily_update
}

/// `--background`: start quietly in the tray, without showing the window
/// (what the Windows start-up entry uses).
pub(crate) fn parse_background_arg(args: &[String]) -> bool {
    args.iter().any(|a| a == "--background")
}

/// The command Windows runs at log-in: the exe, started hidden in the tray.
pub(crate) fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" --background", exe.display())
}

/// Copy the window's pixels into a PNG file.
///
/// The window is rendered with `PrintWindow` + `PW_RENDERFULLCONTENT`, which
/// makes it paint itself fully into the bitmap — GPU-rendered content
/// included — no matter what the window's device context happens to hold or
/// which windows overlap it. A plain BitBlt of the window DC is the fallback.
fn capture_window(hwnd: isize, out: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winapi::shared::windef::RECT;
        use winapi::um::wingdi::*;
        use winapi::um::winuser::{GetWindowDC, PrintWindow, ReleaseDC};

        unsafe {
            let hwnd = hwnd as winapi::shared::windef::HWND;
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if winapi::um::winuser::GetWindowRect(hwnd, &mut rect) == 0 {
                return Err("GetWindowRect failed".into());
            }
            // The raw window rect includes the invisible resize borders on
            // Windows 10/11, where the desktop shows through the capture.
            // The extended frame bounds are exactly the visible window.
            let mut visible = rect;
            let _ = winapi::um::dwmapi::DwmGetWindowAttribute(
                hwnd,
                winapi::um::dwmapi::DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut visible as *mut RECT as *mut winapi::ctypes::c_void,
                std::mem::size_of::<RECT>() as u32,
            );
            // At non-integer display scaling (e.g. 175%) the extended frame
            // bounds can run a couple of pixels past the actually-visible
            // window, letting thin desktop strips bleed into the capture on
            // the left, right and top edges. Pull the bounds in by a few
            // pixels on every side so the shot is always the app window alone.
            const INSET: i32 = 3;
            let vx0 = visible.left + INSET;
            let vy0 = visible.top + INSET;
            let vx1 = visible.right - INSET;
            let vy1 = visible.bottom - INSET;
            let w = vx1 - vx0;
            let h = vy1 - vy0;
            if w <= 0 || h <= 0 {
                return Err("window has no size yet".into());
            }
            let (w, h) = (w as u32, h as u32);

            // Render the whole window into the bitmap, then crop to the inset
            // visible bounds, so the capture works the same whether the pixels
            // come from PrintWindow or the BitBlt fallback.
            let full_w = rect.right - rect.left;
            let full_h = rect.bottom - rect.top;
            let (ox, oy) = (vx0 - rect.left, vy0 - rect.top);

            let hdc_win = GetWindowDC(hwnd as *mut _);
            let hdc_mem = CreateCompatibleDC(hdc_win);
            let hbm = CreateCompatibleBitmap(hdc_win, full_w, full_h);
            let old = SelectObject(hdc_mem, hbm as *mut _);

            // PW_RENDERFULLCONTENT forces a full, synchronous paint of the
            // window into the bitmap. The window DC of a GPU-rendered window
            // can otherwise hold a stale or partially-painted frame (the
            // bottom rows came out black before this), so prefer PrintWindow
            // and only fall back to a BitBlt of the DC if it fails.
            const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
            if PrintWindow(hwnd as *mut _, hdc_mem, PW_RENDERFULLCONTENT) == 0 {
                BitBlt(hdc_mem, 0, 0, full_w, full_h, hdc_win, 0, 0, SRCCOPY);
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: full_w,
                    biHeight: -full_h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD {
                    rgbBlue: 0,
                    rgbGreen: 0,
                    rgbRed: 0,
                    rgbReserved: 0,
                }; 1],
            };
            let mut buf = vec![0u8; (full_w * full_h * 4) as usize];
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                full_h as u32,
                buf.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );

            SelectObject(hdc_mem, old);
            DeleteObject(hbm as *mut _);
            DeleteDC(hdc_mem);
            ReleaseDC(hwnd as *mut _, hdc_win);

            // Crop the full-window bitmap to the inset visible bounds and
            // convert BGRA -> RGB.
            let (crop_x, crop_y) = (ox as usize, oy as usize);
            let (crop_w, crop_h) = (w as usize, h as usize);
            let mut rgb = Vec::with_capacity(crop_w * crop_h * 3);
            for row in crop_y..crop_y + crop_h {
                let row_start = (row * full_w as usize + crop_x) * 4;
                let row_buf = &buf[row_start..row_start + crop_w * 4];
                for px in row_buf.chunks_exact(4) {
                    rgb.push(px[2]);
                    rgb.push(px[1]);
                    rgb.push(px[0]);
                }
            }
            let img = image::RgbImage::from_raw(w, h, rgb)
                .ok_or_else(|| "could not build the image".to_string())?;
            img.save(out).map_err(|e| format!("could not save PNG: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, out);
        Err("Screenshots of the window are only implemented for Windows".into())
    }
}

fn parse_screenshot_arg(args: &[String]) -> Option<PathBuf> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--screenshot" {
            if let Some(p) = it.next() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}

/// The VistaShift mark — the stacked wallpaper cards with the refresh arrow —
/// for the window and taskbar. The icon-only logo is embedded at compile time
/// and resized once at startup, so the exe needs no image files beside it.
///
/// The logo has a transparent background (it is the shape of the mark, not a
/// square tile), so it is resized in *premultiplied* colour: resizing plain
/// RGBA would blend the colourless transparent pixels into the edges and
/// leave a dark fringe around the mark.
pub(crate) fn logo_pixels(side: u32) -> Option<(u32, u32, Vec<u8>)> {
    const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(LOGO_PNG).ok()?.to_rgba8();
    Some((side, side, resize_premultiplied(&img, side)))
}

/// Resize an RGBA picture to `side` x `side` without bleeding colour out of
/// transparent areas. Returns plain (non-premultiplied) RGBA bytes.
pub(crate) fn resize_premultiplied(img: &image::RgbaImage, side: u32) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut premultiplied: image::Rgba32FImage = image::ImageBuffer::new(w, h);
    for (x, y, p) in img.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        premultiplied.put_pixel(
            x,
            y,
            image::Rgba([
                p[0] as f32 / 255.0 * a,
                p[1] as f32 / 255.0 * a,
                p[2] as f32 / 255.0 * a,
                a,
            ]),
        );
    }
    let small = image::imageops::resize(
        &premultiplied,
        side,
        side,
        image::imageops::FilterType::Lanczos3,
    );
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for p in small.pixels() {
        let a = p[3].clamp(0.0, 1.0);
        if a < 1.0 / 512.0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let un = |v: f32| ((v / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            out.extend_from_slice(&[un(p[0]), un(p[1]), un(p[2]), (a * 255.0).round() as u8]);
        }
    }
    out
}

pub fn app_icon() -> std::sync::Arc<egui::IconData> {
    match logo_pixels(64) {
        Some((w, h, rgba)) => std::sync::Arc::new(egui::IconData {
            rgba,
            width: w,
            height: h,
        }),
        None => std::sync::Arc::new(egui::IconData::default()),
    }
}

/// Parse a "1280x800" style window-size string. Used by the VISTASHIFT_WINDOW
/// environment override.
pub fn parse_window_size(raw: &str) -> Option<(u32, u32)> {
    let (w, h) = raw.split_once('x')?;
    let w = w.trim().parse().ok()?;
    let h = h.trim().parse().ok()?;
    if w >= 320 && h >= 240 {
        Some((w, h))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Entry point

/// Build the window and run the app. The thin `main.rs` only calls this, so
/// the whole app can be tested without launching a window.
pub fn run() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let screenshot_path = parse_screenshot_arg(&args);
    let background = parse_background_arg(&args) && screenshot_path.is_none();

    if screenshot_path.is_none() {
        // Only one copy runs. Starting the app again while it sits in the
        // tray just brings the running copy's window back.
        if !tray::claim_single_instance() {
            tray::ask_running_instance_to_show();
            return Ok(());
        }
        tray::start();
        // Keep the Windows start-up entry pointing at this exe (and starting
        // it quietly in the tray), if the person asked for it.
        std::thread::spawn(|| {
            if load_settings(&data_dir()).start_with_windows {
                apply_autostart(true);
            }
        });
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1000.0, 640.0])
        .with_min_inner_size([760.0, 480.0])
        .with_icon(app_icon());
    if background {
        // Opened far off-screen: eframe shows its window after the first
        // frame no matter what, and this keeps that moment invisible. The
        // tray moves it back to the middle of the screen when it is opened.
        viewport = viewport.with_position([-30000.0, -30000.0]);
    }

    // An optional window-size override, handy for checking the layout at
    // different sizes:  VISTASHIFT_WINDOW=1280x800
    if let Ok(size) = std::env::var("VISTASHIFT_WINDOW") {
        if let Some((w, h)) = parse_window_size(&size) {
            viewport = viewport.with_inner_size([w as f32, h as f32]);
        }
    }

    if screenshot_path.is_some() {
        // Do not take focus away from whatever the person is doing.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            // Stay behind other windows but keep drawing.
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(move |cc| {
            Ok(Box::new(WallpaperApp::new(
                cc.egui_ctx.clone(),
                screenshot_path.clone(),
                background,
            )))
        }),
    )
}
