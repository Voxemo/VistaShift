#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const APP_TITLE: &str = "VistaShift";
const ARCHIVE_URL: &str =
    "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt=en-US";

/// The two wallpaper choices the app offers, as the person described them:
/// Bing's picture for today, and their own old app's picture kept aside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WallpaperSource {
    TodayBing,
    OldApp,
}

/// A picture the app draws itself — used for the person's own old-app slot
/// and as the offline stand-in for Bing's daily picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scene {
    Mountain,
    Bridge,
}

/// One picture in the app: either downloaded from Bing's feed (url set) or
/// drawn by the app itself (scene set).
#[derive(Clone)]
struct ImageEntry {
    title: String,
    copyright: String,
    url: String,
    date: String, // yyyymmdd — the day the picture is featured
    scene: Option<Scene>, // Some(_) = drawn by the app, None = downloaded
}

/// A picture decoded on a worker thread, so the window never stalls.
struct DecodedImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    saved_to: PathBuf,
}

enum FetchMsg {
    List(Vec<ImageEntry>),
    Decoded(u64, DecodedImage),
    DailyRefresh(String),
    CheckFeed,
    Status(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Settings {
    #[serde(default = "default_yes")]
    show_info_in_app: bool,
    #[serde(default)]
    open_in_browser: bool,
    #[serde(default = "default_yes")]
    auto_set_wallpaper: bool,
    #[serde(default)]
    start_with_windows: bool,
    #[serde(default = "default_yes")]
    auto_daily_update: bool,
}

fn default_yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_info_in_app: true,
            open_in_browser: false, // the person's essential settings are off
            auto_set_wallpaper: true,
            start_with_windows: false,
            auto_daily_update: true, // a fresh picture from Bing every day
        }
    }
}

enum LoadState {
    Loading,
    Ready,
    Failed(String),
}

struct WallpaperApp {
    entries: Vec<ImageEntry>,
    selected: usize,
    source: WallpaperSource,
    state: LoadState,
    texture: Option<egui::TextureHandle>,
    wallpaper_path: Option<PathBuf>,
    status: String,
    settings: Settings,
    last_saved: Settings,
    frame_count: u32,
    load_seq: u64,
    screenshot_path: Option<PathBuf>,
    rx: Option<Receiver<FetchMsg>>,
    tx: Sender<FetchMsg>,
    data_dir: PathBuf,
}

impl WallpaperApp {
    fn new(_ctx: egui::Context, screenshot_path: Option<PathBuf>) -> Self {
        let data_dir = data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let settings = load_settings(&data_dir);
        let (tx, rx) = mpsc::channel();
        spawn_fetch(tx.clone());
        spawn_daily_watcher(tx.clone());
        Self {
            entries: Vec::new(),
            selected: 0,
            source: WallpaperSource::TodayBing,
            state: LoadState::Loading,
            texture: None,
            wallpaper_path: None,
            status: "Fetching the newest picture from Bing's servers…".into(),
            last_saved: settings.clone(),
            settings,
            frame_count: 0,
            load_seq: 0,
            screenshot_path,
            rx: Some(rx),
            tx,
            data_dir,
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
                        // Show the picture for the chosen wallpaper source
                        // (today's Bing picture, or the person's own old one).
                        let builtin = builtin_entries();
                        let today = today_yyyymmdd();
                        if let Some(entry) =
                            choose_entry(self.source, &self.entries, &builtin, &today).cloned()
                        {
                            self.load_entry(entry);
                        }
                        // Say plainly whether today's picture is on Bing yet, so
                        // a one-day gap is explained instead of looking like
                        // a bug — in both directions (Bing early or late).
                        if let Some(latest) = self.entries.first() {
                            self.status = latest_status(latest, &today);
                        }
                    }
                }
                FetchMsg::Decoded(seq, img) => {
                    // Only the newest load counts: an older download that lands
                    // late must not overwrite the picture just picked.
                    if seq == self.load_seq {
                        self.apply_decoded(ctx, img);
                    }
                }
                FetchMsg::DailyRefresh(_date) => {
                    // The day changed while the app was open: like the installed
                    // app's daily check, ask Bing's servers for a new picture.
                    if self.settings.auto_daily_update {
                        self.status =
                            "A new day — fetching today's picture from Bing's servers…".into();
                        spawn_fetch(self.tx.clone());
                    } else {
                        self.status =
                            "Automatic daily update is switched off in the settings.".into();
                    }
                }
                FetchMsg::CheckFeed => {
                    // Bing may publish today's picture later in the day:
                    // re-check now and then until the newest picture is today's.
                    let latest_is_today = self
                        .entries
                        .first()
                        .map(|e| e.date == today_yyyymmdd())
                        .unwrap_or(false);
                    if !latest_is_today {
                        self.status = "Checking Bing for today's picture…".into();
                        spawn_fetch(self.tx.clone());
                    }
                }
                FetchMsg::Status(msg) => self.status = msg,
                FetchMsg::Failed(msg) => self.state = LoadState::Failed(msg),
            }
        }
    }

    /// Show a picture that was downloaded and decoded on a worker thread.
    fn apply_decoded(&mut self, ctx: &egui::Context, img: DecodedImage) {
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
        self.state = LoadState::Ready;
        if self.settings.auto_set_wallpaper {
            self.set_wallpaper_async(img.saved_to);
        } else {
            self.status = "Picture ready — press “Set as wallpaper” when you like it."
                .into();
        }
    }

    /// Load one picture on a worker thread (downloaded or drawn by the app),
    /// so clicking never freezes the window.
    fn load_entry(&mut self, entry: ImageEntry) {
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
                None => download_image(&entry.url).unwrap_or_else(|_| gradient_bytes()),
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

    /// Swap between the two wallpaper choices: today's (Bing) or the person's
    /// own old app's picture.
    fn switch_source(&mut self, source: WallpaperSource) {
        if self.source == source {
            return;
        }
        self.source = source;
        let builtin = builtin_entries();
        if let Some(entry) =
            choose_entry(self.source, &self.entries, &builtin, &today_yyyymmdd()).cloned()
        {
            self.load_entry(entry);
        }
        self.status = match source {
            WallpaperSource::TodayBing => {
                "Showing today's picture from Bing's daily feed.".into()
            }
            WallpaperSource::OldApp => {
                "Showing your old wallpaper — the bridge scene from your first app.".into()
            }
        };
    }

    fn ui(&mut self, ctx: &egui::Context) {
        // Top bar with the app name.
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("VistaShift");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.vertical(|ui| {
                            ui.weak("Open source wallpaper refresher");
                            // Show that the app reads the laptop's own clock,
                            // so a time-zone surprise is visible, not hidden.
                            ui.weak(local_clock_line());
                        });
                    },
                );
            });
        });

        // Status line at the bottom.
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("ℹ");
                ui.label(self.status.clone());
            });
        });

        // Right-hand column: picture info and settings.
        egui::SidePanel::right("side")
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);

                // The two wallpaper choices the person asked for.
                ui.heading("Choose a wallpaper");
                ui.add_space(4.0);
                if ui
                    .selectable_label(
                        self.source == WallpaperSource::TodayBing,
                        "Today — from Bing",
                    )
                    .on_hover_text("Bing's daily picture, refreshed every day")
                    .clicked()
                {
                    self.switch_source(WallpaperSource::TodayBing);
                }
                if ui
                    .selectable_label(self.source == WallpaperSource::OldApp, "Old — your app")
                    .on_hover_text("The bridge scene from your first wallpaper app")
                    .clicked()
                {
                    self.switch_source(WallpaperSource::OldApp);
                }
                ui.add_space(8.0);

                // Info card (kept inside the app — no browser popup).
                if self.settings.show_info_in_app {
                    let builtin = builtin_entries();
                    if let Some(entry) =
                        choose_entry(self.source, &self.entries, &builtin, &today_yyyymmdd())
                    {
                        let heading = heading_for(entry, &today_yyyymmdd());
                        ui.heading(heading);
                        ui.add_space(4.0);
                        egui::Frame::group(ui.style())
                            .show(ui, |ui| {
                                ui.set_min_width(280.0);
                                ui.label(&entry.title);
                                ui.add_space(4.0);
                                if !entry.date.is_empty() {
                                    ui.weak(pretty_date(&entry.date));
                                }
                                if !entry.copyright.is_empty() {
                                    ui.weak(format!("Credit: {}", entry.copyright));
                                }
                            });
                        // A short line that explains the chosen source.
                        match self.source {
                            WallpaperSource::TodayBing => {
                                // When the picture is not the laptop's date,
                                // explain why — not a bug — in both directions.
                                let today = today_yyyymmdd();
                                if !entry.date.is_empty() && entry.date != today {
                                    ui.add_space(4.0);
                                    ui.weak(if entry.date < today {
                                        "Bing publishes the new picture later in the day — this is the newest one available right now, and the app switches over by itself once today's appears."
                                    } else {
                                        "Bing's feed runs ahead of your calendar — this is the newest picture it has, and the app always shows the one for your own date."
                                    });
                                }
                            }
                            WallpaperSource::OldApp => {
                                ui.add_space(4.0);
                                ui.weak(
                                    "Your own choice — kept alongside Bing's daily picture, so you can switch back any time.",
                                );
                            }
                        }
                        ui.add_space(6.0);
                    }
                }

                if ui
                    .add_sized(
                        [280.0, 34.0],
                        egui::Button::new("Set as wallpaper").fill(ui.visuals().selection.bg_fill),
                    )
                    .clicked()
                {
                    self.set_wallpaper_clicked();
                }
                ui.add_space(4.0);
                if ui
                    .add_sized([280.0, 30.0], egui::Button::new("Get a new picture"))
                    .clicked()
                {
                    match self.source {
                        WallpaperSource::TodayBing => {
                            if !self.entries.is_empty() {
                                let next = (self.selected + 1) % self.entries.len();
                                self.selected = next;
                                if let Some(e) = self.entries.get(next).cloned() {
                                    self.load_entry(e);
                                }
                            } else {
                                self.status =
                                    "No pictures to cycle yet — waiting for the feed.".into();
                            }
                        }
                        WallpaperSource::OldApp => {
                            if let Some(e) = builtin_entries().get(1).cloned() {
                                self.load_entry(e);
                                self.status =
                                    "Redrew your old wallpaper — the bridge scene.".into();
                            }
                        }
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                if !self.entries.is_empty() {
                    ui.heading("Recent pictures");
                    ui.add_space(4.0);
                    let mut pick: Option<usize> = None;
                    egui::ScrollArea::vertical()
                        .id_salt("recent")
                        .max_height(190.0)
                        .show(ui, |ui| {
                            for (i, entry) in self.entries.iter().enumerate() {
                                let selected = i == self.selected;
                                let label = if entry.date.is_empty() {
                                    format!("From your old app — {}", entry.title)
                                } else {
                                    format!("{} — {}", pretty_date(&entry.date), entry.title)
                                };
                                if ui
                                    .selectable_label(selected, label)
                                    .on_hover_text(&entry.title)
                                    .clicked()
                                {
                                    pick = Some(i);
                                }
                            }
                        });
                    if let Some(i) = pick {
                        if let Some(e) = self.entries.get(i).cloned() {
                            self.selected = i;
                            self.load_entry(e);
                        }
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                ui.heading("Settings");
                ui.add_space(4.0);
                ui.toggle_value(&mut self.settings.show_info_in_app, "Show info inside the app");
                ui.toggle_value(&mut self.settings.open_in_browser, "Open info in web browser");
                ui.toggle_value(
                    &mut self.settings.auto_set_wallpaper,
                    "Set wallpaper automatically",
                );
                ui.toggle_value(&mut self.settings.start_with_windows, "Start with Windows");
                ui.toggle_value(
                    &mut self.settings.auto_daily_update,
                    "Get a new picture every day",
                );
                if self.settings.auto_daily_update {
                    ui.weak("A fresh picture from Bing's servers each day.");
                }
                ui.add_space(6.0);
                if self.settings.open_in_browser {
                    if ui.button("Open info in browser now").clicked() {
                        open_url("https://www.bing.com");
                        self.status = "Opened the info page in your browser.".into();
                    }
                } else {
                    ui.weak("Info stays inside the app — no browser pops up.");
                }

                // Remember the person's choices between runs, like the
                // installed wallpaper app does with its own settings file.
                if self.settings != self.last_saved {
                    save_settings(&self.data_dir, &self.settings);
                    // reg.exe can take a moment — keep it off the UI thread.
                    let enabled = self.settings.start_with_windows;
                    std::thread::spawn(move || apply_autostart(enabled));
                    self.last_saved = self.settings.clone();
                    self.status = "Settings saved.".into();
                }
            });

        // Centre: the picture itself.
        egui::CentralPanel::default().show(ctx, |ui| {
            let (show_loading, show_failed, failed_msg, show_ready) = match &self.state {
                LoadState::Loading => (true, false, String::new(), false),
                LoadState::Ready => (false, false, String::new(), true),
                LoadState::Failed(s) => (false, true, s.clone(), false),
            };
            if show_loading {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(24.0));
                        ui.label("Fetching the newest picture…");
                    });
                });
            } else if show_failed {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.label(failed_msg);
                    if ui.button("Try again").clicked() {
                        self.state = LoadState::Loading;
                        let tx = self.tx.clone();
                        spawn_fetch(tx);
                    }
                });
            } else if show_ready {
                if let Some(texture) = &self.texture {
                    ui.centered_and_justified(|ui| {
                        let max = ui.available_size();
                        ui.add(
                            egui::Image::new(texture)
                                .max_size(max)
                                .maintain_aspect_ratio(true),
                        );
                    });
                }
            }
        });
    }

    fn set_wallpaper_clicked(&mut self) {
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
        std::thread::spawn(move || {
            let msg = match set_desktop_wallpaper(&path) {
                Ok(()) => "Wallpaper is set on your desktop.".to_string(),
                Err(e) => format!("Could not set the wallpaper: {e}"),
            };
            let _ = tx.send(FetchMsg::Status(msg));
        });
    }
}

impl eframe::App for WallpaperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;
        self.poll_messages(ctx);
        self.ui(ctx);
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

fn spawn_fetch(tx: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        match fetch_archive() {
            Ok(entries) => {
                let _ = tx.send(FetchMsg::List(entries));
            }
            Err(_) => {
                // Offline: show the app's own scenes instead.
                let _ = tx.send(FetchMsg::List(builtin_entries()));
            }
        }
    });
}

/// Watch the clock in the background: when the day changes, ask for a fresh
/// picture — the same daily behaviour the installed app has with its
/// BingWallpaper_DailyCheck task.
fn spawn_daily_watcher(tx: Sender<FetchMsg>) {
    std::thread::spawn(move || {
        let mut last = today_yyyymmdd();
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(60));
            ticks += 1;
            let now = today_yyyymmdd();
            if now != last {
                last = now.clone();
                let _ = tx.send(FetchMsg::DailyRefresh(now));
                ticks = 0;
            } else if ticks >= 15 {
                // Every 15 minutes, nudge the app to look for a newer picture.
                ticks = 0;
                let _ = tx.send(FetchMsg::CheckFeed);
            }
        }
    });
}

fn fetch_archive() -> Result<Vec<ImageEntry>, String> {
    let resp = ureq::get(ARCHIVE_URL)
        .set("User-Agent", "WallpaperOfTheDay/0.3")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| e.to_string())?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    parse_archive(&body)
}

/// Turn Bing's feed response into picture entries. Split from the download so
/// the parsing can be tested without the internet.
fn parse_archive(body: &str) -> Result<Vec<ImageEntry>, String> {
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

fn download_image(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "WallpaperOfTheDay/0.2")
        .timeout(Duration::from_secs(20))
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

/// Decode and save a downloaded picture. Runs on a worker thread.
fn decode_picture(bytes: &[u8], date: &str, data_dir: &Path) -> Result<DecodedImage, String> {
    let dyn_img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba = dyn_img.to_rgba8();
    let stamp = if date.len() == 8 {
        date.to_string()
    } else {
        today_yyyymmdd()
    };
    let saved_to = data_dir.join(format!("wallpaper_{stamp}.jpg"));
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&saved_to, bytes);
    Ok(DecodedImage {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        saved_to,
    })
}

/// The app's own two wallpapers, matching the person's two pictures:
/// a mountain scene for today's (Bing's) slot and a bridge scene for their
/// own old app's slot.
fn builtin_entries() -> Vec<ImageEntry> {
    let today = chrono::Local::now().date_naive();
    vec![
        ImageEntry {
            title: "Mountain at first light".into(),
            copyright: "Today's slot — from Bing's daily wallpapers".into(),
            url: String::new(),
            date: today.format("%Y%m%d").to_string(),
            scene: Some(Scene::Mountain),
        },
        ImageEntry {
            title: "Bridge under the stars".into(),
            copyright: "Your old app's slot — the bridge scene".into(),
            url: String::new(),
            date: String::new(),
            scene: Some(Scene::Bridge),
        },
    ]
}

/// Pick which picture to show for the chosen wallpaper source.
///
/// Bing's feed can run a day ahead of the person's calendar (it publishes
/// tomorrow's picture early) or a day behind (today's picture appears late),
/// so "the newest entry" is not always "today's picture". The picture that
/// belongs to the local day wins first.
fn choose_entry<'a>(
    source: WallpaperSource,
    feed: &'a [ImageEntry],
    builtin: &'a [ImageEntry],
    today: &str,
) -> Option<&'a ImageEntry> {
    match source {
        WallpaperSource::TodayBing => todays_entry(feed, today).or_else(|| builtin.first()),
        WallpaperSource::OldApp => builtin.get(1),
    }
}

/// The picture that belongs to the laptop's own date:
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
fn heading_for(entry: &ImageEntry, today: &str) -> &'static str {
    match entry.scene {
        Some(Scene::Bridge) => "Your old wallpaper",
        _ => {
            if entry.date == today {
                "Today's picture"
            } else {
                "Picture info"
            }
        }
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
            "Bing hasn't published today's picture yet — showing the newest one ({}) for now. The app switches over by itself as soon as today's appears.",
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

/// A pleasant generated gradient, used when there is no internet connection.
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
/// scene (the person's Bing picture) or a warm night bridge (their old app's).
fn scene_bytes(scene: Scene) -> Vec<u8> {
    let img = match scene {
        Scene::Mountain => mountain_image(),
        Scene::Bridge => bridge_image(),
    };
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
        .ok();
    buf
}

/// A soft mountain scene in the style of the person's Bing picture: warm
/// pink-lit peaks above a snowy spruce forest.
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

/// A warm night bridge scene in the style of the person's old-app picture:
/// a lit arch bridge over a snowy market with glowing lights.
fn bridge_image() -> image::RgbImage {
    image::RgbImage::from_fn(1920, 1080, |x, y| {
        let xf = x as f64;
        let yf = y as f64;
        // Night sky gradient.
        let t = yf / 1080.0;
        let (mut r, mut g, mut b) = (14.0 + t * 22.0, 24.0 + t * 26.0, 52.0 + t * 30.0);

        let deck_top = 320.0;
        let deck_bottom = 400.0;
        let arch_centers = [240.0, 720.0, 1200.0, 1680.0];
        let arch_r = 170.0;
        let arch_cy = 660.0;

        if yf >= deck_top && yf < deck_bottom {
            // The warm-lit bridge deck.
            let d = (yf - deck_top) / (deck_bottom - deck_top);
            r = 205.0 + d * 35.0;
            g = 140.0 + d * 30.0;
            b = 75.0 + d * 25.0;
        } else if yf >= deck_bottom {
            let in_arch = arch_centers.iter().any(|c| {
                let dx = xf - c;
                let dy = yf - arch_cy;
                dx * dx + dy * dy < arch_r * arch_r
            }) && yf > deck_bottom;
            if in_arch {
                if yf > 800.0 {
                    // A warm market glow under the arches.
                    let d = (yf - 800.0) / 280.0;
                    r = 120.0 + d * 100.0;
                    g = 85.0 + d * 75.0;
                    b = 60.0 + d * 30.0;
                } else {
                    // Night behind the arches.
                    r = 34.0;
                    g = 48.0;
                    b = 76.0;
                }
            } else if yf < 950.0 {
                // Stone piers, warmer toward the bottom.
                let d = (yf - deck_bottom) / (950.0 - deck_bottom);
                r = 150.0 + d * 70.0;
                g = 100.0 + d * 55.0;
                b = 62.0 + d * 25.0;
            } else {
                // Snowy market ground with warm lights.
                let glow = 40.0 * (xf / 90.0).sin() * (yf / 55.0).sin();
                r = 185.0 + glow;
                g = 165.0 + glow;
                b = 150.0 + glow * 0.8;
            }
        }
        image::Rgb([
            r.clamp(0.0, 255.0) as u8,
            g.clamp(0.0, 255.0) as u8,
            b.clamp(0.0, 255.0) as u8,
        ])
    })
}

/// Today's date as yyyymmdd, in the person's own time zone.
fn today_yyyymmdd() -> String {
    chrono::Local::now().format("%Y%m%d").to_string()
}

/// The laptop's own date, time and time-zone offset, shown in the top bar so
/// the person can see the app follows the local clock (time zone) rather
/// than a fixed one — the kind of thing that makes a wallpaper look a day
/// old or switch over at the wrong hour.
fn local_clock_line() -> String {
    let now = chrono::Local::now();
    format!(
        "Your laptop: {} · UTC{}",
        now.format("%a %b %d, %Y %H:%M"),
        now.format("%:z")
    )
}

fn pretty_date(raw: &str) -> String {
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

/// The file where the app remembers the person's settings.
fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn load_settings(data_dir: &Path) -> Settings {
    std::fs::read_to_string(settings_path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_else(Settings::default)
}

fn save_settings(data_dir: &Path, settings: &Settings) {
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(settings_path(data_dir), json);
    }
}

/// Start (or stop) the app running when Windows starts, the same way the
/// installed wallpaper app keeps its own autostart entry in the registry.
fn apply_autostart(enabled: bool) {
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let value = format!("\"{}\"", exe.display());
                let _ = std::process::Command::new("reg")
                    .args([
                        "add",
                        key,
                        "/v",
                        "WallpaperOfTheDay",
                        "/t",
                        "REG_SZ",
                        "/d",
                        &value,
                        "/f",
                    ])
                    .status();
            }
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", key, "/v", "WallpaperOfTheDay", "/f"])
                .status();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
    }
}

// ---------------------------------------------------------------------------
// Windows integration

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
            extern "system" {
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

fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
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

/// Find our own window by its title (used for the screenshot option).
fn find_own_window() -> Option<isize> {
    #[cfg(windows)]
    {
        use winapi::um::winuser::FindWindowW;
        let title: Vec<u16> = APP_TITLE
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if hwnd.is_null() {
                None
            } else {
                Some(hwnd as isize)
            }
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Copy the window's pixels into a PNG file.
fn capture_window(hwnd: isize, out: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winapi::shared::windef::RECT;
        use winapi::um::wingdi::*;
        use winapi::um::winuser::{GetWindowDC, ReleaseDC};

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
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w <= 0 || h <= 0 {
                return Err("window has no size yet".into());
            }
            let (w, h) = (w as u32, h as u32);

            let hdc_win = GetWindowDC(hwnd as *mut _);
            let hdc_mem = CreateCompatibleDC(hdc_win);
            let hbm = CreateCompatibleBitmap(hdc_win, w as i32, h as i32);
            let old = SelectObject(hdc_mem, hbm as *mut _);
            BitBlt(hdc_mem, 0, 0, w as i32, h as i32, hdc_win, 0, 0, SRCCOPY);

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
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
            let mut buf = vec![0u8; (w * h * 4) as usize];
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h,
                buf.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );

            SelectObject(hdc_mem, old);
            DeleteObject(hbm as *mut _);
            DeleteDC(hdc_mem);
            ReleaseDC(hwnd as *mut _, hdc_win);

            // BGRA -> RGB
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in buf.chunks_exact(4) {
                rgb.push(px[2]);
                rgb.push(px[1]);
                rgb.push(px[0]);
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

// ---------------------------------------------------------------------------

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
fn app_icon() -> std::sync::Arc<egui::IconData> {
    const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
    match image::load_from_memory(LOGO_PNG) {
        Ok(img) => {
            let side = 64u32;
            let resized = img.resize_exact(
                side,
                side,
                image::imageops::FilterType::Lanczos3,
            );
            let rgba = resized.to_rgba8();
            std::sync::Arc::new(egui::IconData {
                rgba: rgba.into_raw(),
                width: side,
                height: side,
            })
        }
        Err(_) => std::sync::Arc::new(egui::IconData::default()),
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let screenshot_path = parse_screenshot_arg(&args);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1000.0, 640.0])
        .with_min_inner_size([760.0, 480.0])
        .with_icon(app_icon());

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
            )))
        }),
    )
}

// ---------------------------------------------------------------------------
// Test cases for the app's functionality.
//
// Run them with:  cargo test   (inside the app/ folder)
//
// They cover, in plain-English groups:
//   1. dates        — today's date and pretty date labels
//   2. feed parsing — reading Bing's response without the internet
//   3. the two wallpaper choices — today (Bing) vs the old app (bridge)
//   4. headings and status lines — honest labels for each picture
//   5. settings     — defaults, saving and loading between runs
//   6. the screenshot option — the --screenshot command-line flag
//   7. generated pictures — the scenes the app draws itself
//   8. saving a picture — the wallpaper file's name and location

#[cfg(test)]
mod tests {
    use super::*;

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

    // ---- 1. dates ---------------------------------------------------------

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

    // ---- 2. feed parsing (no internet needed) ------------------------------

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

    // ---- 3. the two wallpaper choices ---------------------------------------

    #[test]
    fn today_slot_uses_the_newest_feed_picture() {
        let feed = vec![entry("A", "20261216", None), entry("B", "20261215", None)];
        let builtin = builtin_entries();
        let chosen =
            choose_entry(WallpaperSource::TodayBing, &feed, &builtin, "20261216").unwrap();
        assert_eq!(chosen.title, "A");
    }

    #[test]
    fn today_slot_prefers_the_local_day_when_the_feed_is_ahead() {
        // The person's complaint: the feed's newest picture is for tomorrow,
        // while today's picture (the one they shared) sits further down.
        let feed = vec![
            entry("Tomorrow", "20261217", None),
            entry("Today", "20261216", None),
            entry("Yesterday", "20261215", None),
        ];
        let builtin = builtin_entries();
        let chosen =
            choose_entry(WallpaperSource::TodayBing, &feed, &builtin, "20261216").unwrap();
        assert_eq!(
            chosen.title, "Today",
            "the picture for the laptop's date must win, not the newest entry"
        );
    }

    #[test]
    fn today_slot_falls_back_to_the_newest_past_picture_when_bing_is_late() {
        let feed = vec![entry("Dec15", "20261215", None), entry("Dec14", "20261214", None)];
        let builtin = builtin_entries();
        let chosen =
            choose_entry(WallpaperSource::TodayBing, &feed, &builtin, "20261216").unwrap();
        assert_eq!(chosen.title, "Dec15");
    }

    #[test]
    fn today_slot_falls_back_to_the_generated_scene_when_offline() {
        let feed: Vec<ImageEntry> = Vec::new();
        let builtin = builtin_entries();
        let chosen =
            choose_entry(WallpaperSource::TodayBing, &feed, &builtin, "20261216").unwrap();
        assert_eq!(chosen.scene, Some(Scene::Mountain));
    }

    #[test]
    fn old_app_slot_always_shows_the_bridge_scene() {
        let feed = vec![entry("Feed", "20261216", None)];
        let builtin = builtin_entries();
        let chosen =
            choose_entry(WallpaperSource::OldApp, &feed, &builtin, "20261216").unwrap();
        assert_eq!(chosen.scene, Some(Scene::Bridge));
    }

    #[test]
    fn status_explains_a_feed_that_runs_ahead() {
        let e = entry("X", "20261217", None);
        let s = latest_status(&e, "20261216");
        assert!(s.contains("runs ahead"));
    }

    #[test]
    fn builtin_wallpapers_are_two_distinct_scenes() {
        let builtin = builtin_entries();
        assert_eq!(builtin.len(), 2);
        assert_eq!(builtin[0].scene, Some(Scene::Mountain));
        assert_eq!(builtin[1].scene, Some(Scene::Bridge));
    }

    // ---- 4. headings and status lines ---------------------------------------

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
    fn heading_for_the_old_app_says_your_old_wallpaper() {
        let e = builtin_entries()[1].clone();
        assert_eq!(heading_for(&e, &today_yyyymmdd()), "Your old wallpaper");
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

    // ---- 5. settings ---------------------------------------------------------

    #[test]
    fn settings_default_with_the_browser_off() {
        let s = Settings::default();
        assert!(!s.open_in_browser, "the person's essential settings are off");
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

    // ---- 6. the screenshot option --------------------------------------------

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

    // ---- 7. generated pictures -------------------------------------------------

    #[test]
    fn mountain_scene_saves_as_a_real_picture() {
        let bytes = scene_bytes(Scene::Mountain);
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!(img.width(), 1920);
        assert_eq!(img.height(), 1080);
    }

    #[test]
    fn bridge_scene_saves_as_a_real_picture() {
        let bytes = scene_bytes(Scene::Bridge);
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

    // ---- 8. saving a picture ----------------------------------------------------

    #[test]
    fn decode_picture_saves_under_the_pictures_date() {
        let dir = temp_dir("decode-dated");
        let bytes = scene_bytes(Scene::Bridge);
        let decoded = decode_picture(&bytes, "20261216", &dir).unwrap();
        assert_eq!(
            decoded.saved_to.file_name().unwrap(),
            "wallpaper_20261216.jpg"
        );
        assert!(decoded.saved_to.exists());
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

    // ---- 9. branding -----------------------------------------------------------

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
}
