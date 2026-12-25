//! Tests for the design tokens (`theme.rs`): the two looks, their spacing
//! rhythm, and the WCAG contrast rules they must satisfy.

use crate::egui::{Color32, Style, Vec2};
use crate::theme::{self, Theme};

fn rgb(c: Color32) -> [u8; 3] {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    [r, g, b]
}

#[test]
fn twilight_tokens_match_the_design() {
    let t = Theme::twilight();
    assert_eq!(rgb(t.canvas), [0x0F, 0x12, 0x19]);
    assert_eq!(rgb(t.surface), [0x16, 0x1B, 0x26]);
    assert_eq!(rgb(t.elevated), [0x1E, 0x25, 0x34]);
    assert_eq!(rgb(t.border), [0x28, 0x31, 0x44]);
    assert_eq!(rgb(t.text_primary), [0xF4, 0xF6, 0xFA]);
    assert_eq!(rgb(t.text_secondary), [0x94, 0xA0, 0xB8]);
    assert_eq!(rgb(t.text_muted), [0x64, 0x70, 0x87]);
    assert_eq!(rgb(t.accent), [0xFF, 0x7A, 0x3D]);
    assert_eq!(rgb(t.cta_from), [0xFF, 0x7A, 0x3D]);
    assert_eq!(rgb(t.cta_to), [0xF2, 0x4B, 0x6A]);
}

#[test]
fn daybreak_is_a_light_theme_with_the_same_brand() {
    let dark = Theme::twilight();
    let light = Theme::daybreak();
    assert!(
        theme::luminance(light.canvas) > theme::luminance(dark.canvas),
        "daybreak's canvas must be lighter than twilight's"
    );
    assert!(
        theme::luminance(light.text_primary) < 0.2,
        "dark text on light canvas"
    );
    // Same CTA gradient in both looks: one recognisable identity.
    assert_eq!(light.cta_from, dark.cta_from);
    assert_eq!(light.cta_to, dark.cta_to);
}

#[test]
fn spacing_follows_an_8px_rhythm() {
    for t in [Theme::twilight(), Theme::daybreak()] {
        assert_eq!(t.space_1, 8.0);
        assert_eq!(t.space_2, 16.0);
        assert_eq!(t.space_3, 24.0);
        assert_eq!(t.space_4, 32.0);
        for s in [t.space_1, t.space_2, t.space_3, t.space_4] {
            assert!((s % 8.0).abs() < f32::EPSILON, "{s} is not a multiple of 8");
        }
    }
}

#[test]
fn text_contrast_meets_wcag_aa() {
    for t in [Theme::twilight(), Theme::daybreak()] {
        // Body text: AA needs 4.5:1.
        assert!(
            theme::contrast_ratio(t.text_primary, t.surface) >= 4.5,
            "primary text on surface: {:.2}",
            theme::contrast_ratio(t.text_primary, t.surface)
        );
        assert!(
            theme::contrast_ratio(t.text_secondary, t.surface) >= 4.5,
            "secondary text on surface: {:.2}",
            theme::contrast_ratio(t.text_secondary, t.surface)
        );
        // Muted hints: AA-large needs 3:1.
        assert!(
            theme::contrast_ratio(t.text_muted, t.canvas) >= 3.0,
            "muted text on canvas: {:.2}",
            theme::contrast_ratio(t.text_muted, t.canvas)
        );
        // CTA text on both gradient stops: AA needs 4.5:1.
        assert!(theme::contrast_ratio(t.on_cta, t.cta_from) >= 4.5);
        assert!(theme::contrast_ratio(t.on_cta, t.cta_to) >= 4.5);
    }
}

#[test]
fn apply_moves_the_style_onto_the_tokens() {
    let t = Theme::twilight();
    let mut style = Style::default();
    t.apply(&mut style);
    assert_eq!(style.visuals.panel_fill, t.surface);
    assert_eq!(style.visuals.extreme_bg_color, t.canvas);
    assert_eq!(style.visuals.hyperlink_color, t.accent);
    assert_eq!(style.visuals.widgets.noninteractive.bg_fill, t.elevated);
    assert_eq!(style.spacing.item_spacing, Vec2::new(8.0, 8.0));
}

#[test]
fn contrast_ratio_is_symmetric_and_at_least_one() {
    let a = Color32::from_rgb(0xF4, 0xF6, 0xFA);
    let b = Color32::from_rgb(0x0F, 0x12, 0x19);
    let r1 = theme::contrast_ratio(a, b);
    let r2 = theme::contrast_ratio(b, a);
    assert!((r1 - r2).abs() < 0.001);
    assert!(r1 >= 1.0);
}