//! The screen sections of VistaShift, composed from `widgets` and `theme`:
//! the header, the hero preview with its glassmorphic info overlay, the
//! scrollable "Recent pictures" strip (with real thumbnails), and the
//! sidebar controls.
//!
//! These functions only read app state and call its existing methods — all
//! the business logic stays in the crate root (`lib.rs`).

use crate::egui;
use crate::egui::{Align2, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::theme::Theme;
use crate::widgets::{self, IconKind};
use crate::WallpaperApp;

/// The breakpoint: at or above this width the layout is two columns.
pub const WIDE_BREAKPOINT: f32 = 900.0;

/// Pure decision used by the coordinator in the crate root.
pub fn is_wide_layout(width: f32) -> bool {
    width >= WIDE_BREAKPOINT
}

// ---------------------------------------------------------------------------
// Header: logo, name, tagline, clock, theme toggle.
// ---------------------------------------------------------------------------

pub fn header(ui: &mut Ui, theme: &Theme, app: &mut WallpaperApp) {
    ui.horizontal(|ui| {
        // The logo mark, from the embedded PNG. It has a transparent
        // background, so it sits directly on the header in either theme.
        if let Some(logo) = &app.logo {
            ui.add(egui::Image::from_texture(logo).max_size(Vec2::splat(36.0)));
        } else {
            let (rect, _) = ui.allocate_at_least(Vec2::splat(30.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, theme.radius_sm, theme.accent);
        }

        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(crate::APP_TITLE)
                    .strong()
                    .size(18.0)
                    .color(theme.text_primary),
            );
            ui.label(
                egui::RichText::new("A fresh desktop wallpaper, every day")
                    .size(12.0)
                    .color(theme.text_secondary),
            );
        });

        // Right-hand side: the clock, then the theme toggle.
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let current = if app.settings.theme == crate::theme::ThemeMode::Twilight {
                crate::theme::ThemeMode::Daybreak
            } else {
                crate::theme::ThemeMode::Twilight
            };
            let label = match current {
                crate::theme::ThemeMode::Daybreak => "Switch to the light Daybreak look",
                crate::theme::ThemeMode::Twilight => "Switch to the dark Twilight look",
            };
            if widgets::icon_button(
                ui,
                theme,
                32.0,
                label,
                |painter, rect, theme| {
                    widgets::draw_icon(
                        painter,
                        if app.settings.theme == crate::theme::ThemeMode::Twilight {
                            IconKind::Moon
                        } else {
                            IconKind::Sun
                        },
                        rect,
                        theme.text_primary,
                        theme.elevated,
                    );
                },
            ) {
                app.settings.theme = current;
            }
            ui.label(
                egui::RichText::new(crate::local_clock_line())
                    .size(12.0)
                    .color(theme.text_muted),
            );
        });
    });
}

// ---------------------------------------------------------------------------
// Hero: the picture itself, aspect-fit, with a glassmorphic info overlay.
// ---------------------------------------------------------------------------

pub fn wallpaper_hero(ui: &mut Ui, theme: &Theme, app: &mut WallpaperApp) {
    let avail = ui.available_size();
    // Reserve ~150px for the recent strip below, so hero and strip both fit
    // without the strip being cut off at shorter window heights.
    let hero_h = ((avail.y - 150.0) * 0.72).clamp(170.0, 520.0);

    egui::Frame::none()
        .fill(theme.surface)
        .stroke(Stroke::new(1.0_f32, theme.border))
        .rounding(theme.radius_lg)
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_min_height(hero_h);
            match app.state.clone() {
                crate::LoadState::Loading => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(50.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(22.0));
                            ui.add_space(theme.space_1);
                            ui.label("Fetching the newest picture…");
                        });
                    });
                }
                crate::LoadState::Failed(msg) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(50.0);
                        ui.label(msg);
                        ui.add_space(10.0);
                        if ui.button("Try again").clicked() {
                            app.state = crate::LoadState::Loading;
                            let tx = app.tx.clone();
                            crate::spawn_fetch(tx);
                        }
                    });
                }
                crate::LoadState::Ready => {
                    // Claim exactly the hero's computed height. Taking the
                    // whole available rect here would leave the recent strip
                    // below with no room at all.
                    let (inner, _) = ui.allocate_at_least(
                        Vec2::new(ui.available_width(), hero_h),
                        Sense::hover(),
                    );
                    if let Some(texture) = &app.texture {
                        // Letterbox the picture, keeping its aspect ratio.
                        let [tw, th] = texture.size();
                        let img_rect =
                            widgets::contain_fit(Vec2::new(tw as f32, th as f32), inner);
                        egui::Image::from_texture(texture)
                            .rounding(theme.radius_md)
                            .paint_at(ui, img_rect);

                        // The glassmorphic info overlay, bottom-left.
                        let today = crate::today_yyyymmdd();
                        let builtin = crate::builtin_entries();
                        if let Some(entry) =
                            crate::entry_on_screen(&app.entries, app.selected, &builtin, &today)
                        {
                            let heading = crate::heading_for(entry, &today);
                            let overlay_w = (img_rect.width() * 0.62).clamp(240.0, 460.0);
                            let overlay_h = 92.0;
                            let overlay = Rect::from_min_max(
                                Pos2::new(
                                    img_rect.min.x + 12.0,
                                    img_rect.max.y - overlay_h - 12.0,
                                ),
                                Pos2::new(
                                    img_rect.min.x + 12.0 + overlay_w,
                                    img_rect.max.y - 12.0,
                                ),
                            );
                            let painter = ui.painter();
                            painter.rect(
                                overlay,
                                theme.radius_md,
                                theme.overlay,
                                Stroke::new(1.0_f32, theme.border),
                            );

                            let text_x = overlay.min.x + 14.0;
                            let max_text_w = overlay.width() - 28.0;
                            painter.text(
                                Pos2::new(text_x, overlay.min.y + 12.0),
                                Align2::LEFT_TOP,
                                heading,
                                FontId::proportional(12.0),
                                theme.accent,
                            );
                            let title = widgets::truncate_to_width(
                                &entry.title,
                                max_text_w,
                                &|s| widgets::measure_text(ui, s, 16.0),
                            );
                            painter.text(
                                Pos2::new(text_x, overlay.min.y + 30.0),
                                Align2::LEFT_TOP,
                                title,
                                FontId::proportional(16.0),
                                theme.text_primary,
                            );
                            let meta = if entry.date.is_empty() {
                                entry.copyright.clone()
                            } else {
                                format!(
                                    "{}  ·  {}",
                                    crate::pretty_date(&entry.date),
                                    entry.copyright
                                )
                            };
                            let meta = widgets::truncate_to_width(
                                &meta,
                                max_text_w,
                                &|s| widgets::measure_text(ui, s, 11.5),
                            );
                            painter.text(
                                Pos2::new(text_x, overlay.min.y + 56.0),
                                Align2::LEFT_TOP,
                                meta,
                                FontId::proportional(11.5),
                                theme.text_secondary,
                            );

                            // Long titles stay readable: the full text on hover.
                            let mut hover = format!("{} — {}", entry.title, heading);
                            if !entry.copyright.is_empty() {
                                hover.push_str(&format!("  ·  {}", entry.copyright));
                            }
                            ui.interact(overlay, egui::Id::new("hero_overlay"), Sense::hover())
                                .on_hover_text(hover);
                        }
                    }
                }
            }
        });
}

// ---------------------------------------------------------------------------
// Recent strip: horizontally scrollable cards (wheel, drag, arrows), each
// showing the actual wallpaper as a thumbnail.
// ---------------------------------------------------------------------------

pub fn recent_strip(ui: &mut Ui, theme: &Theme, app: &mut WallpaperApp) {
    if app.entries.is_empty() {
        return;
    }

    ui.horizontal(|ui| {
        widgets::section_title(ui, theme, "Recent pictures");
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            // Right-to-left: the first button added ends up right-most.
            if widgets::icon_button(
                ui,
                theme,
                26.0,
                "Scroll to newer pictures",
                |painter, rect, theme| {
                    widgets::draw_icon(painter, IconKind::ChevronRight, rect, theme.text_secondary, theme.elevated);
                },
            ) {
                app.recent_scroll_x = (app.recent_scroll_x + 240.0).max(0.0);
            }
            if widgets::icon_button(
                ui,
                theme,
                26.0,
                "Scroll to older pictures",
                |painter, rect, theme| {
                    widgets::draw_icon(painter, IconKind::ChevronLeft, rect, theme.text_secondary, theme.elevated);
                },
            ) {
                app.recent_scroll_x = (app.recent_scroll_x - 240.0).max(0.0);
            }
        });
    });
    ui.add_space(theme.space_1);

    let mut pick: Option<usize> = None;
    egui::ScrollArea::horizontal()
        .id_salt("recent_strip")
        .drag_to_scroll(true)
        .horizontal_scroll_offset(app.recent_scroll_x)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, entry) in app.entries.iter().enumerate() {
                    // The thumbnail arrives asynchronously; until then the
                    // card keeps its brand-gradient placeholder.
                    let thumb = app.thumbs.get(&i);
                    if recent_card(ui, theme, i == app.selected, entry, thumb) {
                        pick = Some(i);
                    }
                }
            });
        });

    // Selecting a recent picture loads it into the hero.
    if let Some(i) = pick {
        if let Some(e) = app.entries.get(i).cloned() {
            app.selected = i;
            app.load_entry(e);
        }
    }
}

/// One card in the recent strip: the wallpaper's actual thumbnail on top,
/// the date and the (truncated) title below. Selected cards get the accent
/// border and a check badge. Before a thumbnail has arrived the card shows
/// the brand gradient as a tasteful placeholder.
fn recent_card(
    ui: &mut Ui,
    theme: &Theme,
    selected: bool,
    entry: &crate::ImageEntry,
    thumb: Option<&egui::TextureHandle>,
) -> bool {
    let (rect, response) =
        ui.allocate_at_least(Vec2::new(170.0, 126.0), Sense::click());
    let painter = ui.painter();

    let fill = if selected {
        theme.lighten(theme.elevated, 0.05)
    } else if response.hovered() {
        theme.lighten(theme.elevated, 0.10)
    } else {
        theme.elevated
    };
    let stroke = if selected {
        Stroke::new(2.0_f32, theme.accent)
    } else {
        Stroke::new(1.0_f32, theme.border)
    };
    painter.rect(rect, theme.radius_md, fill, stroke);

    // The preview band: the real thumbnail, aspect-fit inside the band.
    let band = Rect::from_min_max(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 10.0),
        Pos2::new(rect.max.x - 10.0, rect.min.y + 76.0),
    );
    match thumb {
        Some(texture) => {
            let [tw, th] = texture.size();
            let img_rect = widgets::contain_fit(Vec2::new(tw as f32, th as f32), band);
            egui::Image::from_texture(texture)
                .rounding(6.0)
                .paint_at(ui, img_rect);
        }
        None => {
            // Placeholder until the thumbnail arrives: the brand gradient.
            widgets::paint_gradient(painter, band, 6.0, theme.cta_from, theme.cta_to);
        }
    }

    if selected {
        // A small check badge marks the selected card at a glance.
        let badge_rect = Rect::from_center_size(
            Pos2::new(rect.max.x - 20.0, rect.min.y + 20.0),
            Vec2::splat(20.0),
        );
        painter.circle_filled(badge_rect.center(), 10.0, theme.on_cta);
        widgets::draw_icon(
            painter,
            IconKind::Check,
            badge_rect,
            theme.cta_from,
            theme.on_cta,
        );
    }

    let date = if entry.date.is_empty() {
        "Just added".to_string()
    } else {
        crate::pretty_date(&entry.date)
    };
    painter.text(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 84.0),
        Align2::LEFT_TOP,
        date,
        FontId::proportional(10.5),
        theme.text_secondary,
    );
    let title = widgets::truncate_to_width(
        &entry.title,
        rect.width() - 20.0,
        &|s| widgets::measure_text(ui, s, 12.0),
    );
    painter.text(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 99.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.0),
        theme.text_primary,
    );

    let response = response.on_hover_text(&entry.title);
    focus_and_click(ui, theme, &response, rect)
}

/// Shared focus ring + click handling for painter-drawn cards.
fn focus_and_click(
    ui: &Ui,
    theme: &Theme,
    response: &egui::Response,
    rect: Rect,
) -> bool {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            theme.radius_md + 3.0,
            Stroke::new(2.0_f32, theme.accent),
        );
    }
    response.clicked()
        || (response.has_focus()
            && ui.input(|i| {
                i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
            }))
}

// ---------------------------------------------------------------------------
// Sidebar: today's info, actions, automation.
// ---------------------------------------------------------------------------

/// The sidebar column: a vertical stack of the picture's info, the actions,
/// and the automation toggles. Callers must seat it in a vertical layout
/// (egui 0.29 frames and scroll areas inherit the parent's layout).
pub fn sidebar_controls(ui: &mut Ui, theme: &Theme, app: &mut WallpaperApp) {
    // 1. Today's picture — what is on the desktop right now.
    widgets::section_title(ui, theme, "Today's picture");
    ui.add_space(theme.space_1);

    let today = crate::today_yyyymmdd();
    let builtin = crate::builtin_entries();
    if let Some(entry) = crate::entry_on_screen(&app.entries, app.selected, &builtin, &today) {
        // The "newest picture" note below is about today's pick only.
        let is_todays_pick = crate::choose_entry(&app.entries, &builtin, &today)
            .is_some_and(|d| d.url == entry.url && d.date == entry.date);
        widgets::card(ui, theme, |ui| {
            ui.label(
                egui::RichText::new(crate::heading_for(entry, &today))
                    .strong()
                    .size(14.0)
                    .color(theme.text_primary),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(&entry.title)
                    .size(13.0)
                    .color(theme.text_primary),
            );
            if !entry.date.is_empty() {
                ui.add_space(2.0);
                ui.weak(crate::pretty_date(&entry.date));
            }
            if !entry.copyright.is_empty() {
                ui.weak(format!("Credit: {}", entry.copyright));
            }
            if let Some(size) = app.source_size {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("Quality: {}", crate::quality_label(size)))
                        .size(12.0)
                        .color(theme.accent),
                );
            }
        });
        // An honest note when today's picture is not on the feed yet.
        if is_todays_pick && !entry.date.is_empty() && entry.date != today {
            ui.add_space(4.0);
            ui.weak(if entry.date < today {
                "This is the newest picture Bing has for your region right now — the app switches over by itself as soon as a newer one is published."
            } else {
                "Bing's feed runs ahead of your calendar — this is the newest picture it has, and the app always shows the one for your own date."
            });
        }
        ui.add_space(theme.space_1);
    }

    // 2. Actions.
    if widgets::gradient_button(
        ui,
        theme,
        "Set as wallpaper",
        Vec2::new(ui.available_width(), 42.0),
    ) {
        app.set_wallpaper_clicked();
    }
    ui.add_space(theme.space_1);
    if widgets::secondary_button(
        ui,
        theme,
        "Get a new picture",
        Vec2::new(ui.available_width(), 38.0),
    ) {
        if !app.entries.is_empty() {
            let next = (app.selected + 1) % app.entries.len();
            app.selected = next;
            if let Some(e) = app.entries.get(next).cloned() {
                app.load_entry(e);
            }
        } else {
            app.status = "No pictures to cycle yet — waiting for the feed.".into();
        }
    }
    ui.add_space(theme.space_2);
    ui.separator();
    ui.add_space(theme.space_1);

    // 3. Automation, as toggle switches.
    widgets::section_title(ui, theme, "Automate");
    ui.add_space(4.0);
    widgets::toggle_switch(
        ui,
        theme,
        &mut app.settings.show_info_in_app,
        "Show info inside the app",
        "Picture details stay inside the window",
    );
    widgets::toggle_switch(
        ui,
        theme,
        &mut app.settings.open_in_browser,
        "Open info in web browser",
        "Opens the picture's info page in your browser",
    );
    widgets::toggle_switch(
        ui,
        theme,
        &mut app.settings.auto_set_wallpaper,
        "Set wallpaper automatically",
        "Applies the picture to your desktop as soon as it loads",
    );
    widgets::toggle_switch(
        ui,
        theme,
        &mut app.settings.start_with_windows,
        "Start with Windows",
        "VistaShift starts quietly when you log in",
    );
    widgets::toggle_switch(
        ui,
        theme,
        &mut app.settings.auto_daily_update,
        "Get a new picture every day",
        "Checks Bing's feed once a day for a new picture",
    );
    if app.settings.auto_daily_update {
        ui.weak(
            "A fresh picture each day. Closing the window keeps VistaShift running in the system tray — right-click its icon to exit.",
        );
    }
    ui.add_space(6.0);
    if app.settings.open_in_browser {
        if ui.button("Open info in browser now").clicked() {
            crate::open_url("https://www.bing.com");
            app.status = "Opened the info page in your browser.".into();
        }
    } else {
        ui.weak("Info stays inside the app — no browser pops up.");
    }

    // 4. Remember the choices between runs: any settings change — including
    //    the theme toggle in the header — is persisted here, and autostart
    //    is applied off the UI thread.
    if app.settings != app.last_saved {
        crate::save_settings(&app.data_dir, &app.settings);
        let enabled = app.settings.start_with_windows;
        std::thread::spawn(move || crate::apply_autostart(enabled));
        app.last_saved = app.settings.clone();
        app.status = "Settings saved.".into();
    }

    // Breathing room at the bottom of the scrollable sidebar.
    ui.add_space(theme.space_4);
}

// ---------------------------------------------------------------------------
// Status bar: the honest one-line status at the bottom.
// ---------------------------------------------------------------------------

pub fn status_bar(ui: &mut Ui, theme: &Theme, app: &WallpaperApp) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_at_least(Vec2::splat(16.0), Sense::hover());
        let painter = ui.painter();
        painter.circle_filled(rect.center(), 8.0, theme.accent);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "i",
            FontId::proportional(11.0),
            theme.on_cta,
        );
        ui.label(
            egui::RichText::new(app.status.clone())
                .size(12.5)
                .color(theme.text_secondary),
        );
    });
}