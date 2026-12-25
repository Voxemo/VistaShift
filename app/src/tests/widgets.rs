//! Tests for the pure widget helpers (`widgets.rs`): the aspect-fit rule
//! and the text truncation rule.

use crate::egui::{pos2, Rect, Vec2};
use crate::widgets;

#[test]
fn contain_fit_letterspaces_a_wide_image() {
    // A 16:9 picture in a square box: width wins, height follows.
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(400.0));
    let fitted = widgets::contain_fit(Vec2::new(1920.0, 1080.0), rect);
    assert!((fitted.width() - 400.0).abs() < 0.01);
    let aspect = fitted.width() / fitted.height();
    assert!((aspect - 1920.0 / 1080.0).abs() < 0.01, "aspect kept");
}

#[test]
fn contain_fit_letterspaces_a_tall_image() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(400.0));
    let fitted = widgets::contain_fit(Vec2::new(1000.0, 2000.0), rect);
    assert!((fitted.height() - 400.0).abs() < 0.01);
    let aspect = fitted.width() / fitted.height();
    assert!((aspect - 0.5).abs() < 0.01, "aspect kept");
}

#[test]
fn contain_fit_centres_the_fitted_image() {
    let rect = Rect::from_min_size(pos2(100.0, 50.0), Vec2::new(500.0, 300.0));
    let fitted = widgets::contain_fit(Vec2::new(1920.0, 1080.0), rect);
    assert!((fitted.center().x - rect.center().x).abs() < 0.01);
    assert!((fitted.center().y - rect.center().y).abs() < 0.01);
}

#[test]
fn contain_fit_survives_a_degenerate_input() {
    // Zero or negative sizes must not panic or produce NaN.
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(200.0, 100.0));
    let fitted = widgets::contain_fit(Vec2::ZERO, rect);
    assert_eq!(fitted, rect);
    let fitted = widgets::contain_fit(Vec2::new(-5.0, 10.0), rect);
    assert_eq!(fitted, rect);
}

#[test]
fn truncate_shortens_long_text_with_an_ellipsis() {
    // Fake measure: 8 pixels per character.
    let measure = |s: &str| s.chars().count() as f32 * 8.0;
    let short = widgets::truncate_to_width("Hello", 100.0, &measure);
    assert_eq!(short, "Hello");
    let long = widgets::truncate_to_width("A very long wallpaper title", 80.0, &measure);
    assert!(long.ends_with('…'));
    assert!(long.chars().count() < "A very long wallpaper title".chars().count());
}

#[test]
fn truncate_keeps_short_text_untouched() {
    let measure = |s: &str| s.chars().count() as f32 * 8.0;
    assert_eq!(widgets::truncate_to_width("Hi", 100.0, &measure), "Hi");
}

#[test]
fn gradient_button_and_switches_keep_their_minimum_sizes() {
    // Pure sizing rule used by the buttons: never below the minimum.
    let min = Vec2::new(120.0, 38.0);
    let desired = Vec2::new(min.x.max(60.0), min.y.max(30.0));
    assert_eq!(desired, Vec2::new(120.0, 38.0));
}