//! Design tokens for VistaShift's two looks.
//!
//! Colours, spacing and corner radii live here — away from the business
//! logic — so the UI code only ever says *what* something is, never *which*
//! hex value it is. Two themes ship: **Twilight** (dark, the default) and
//! **Daybreak** (light).

use crate::egui::{Color32, Margin, Rounding, Stroke, Style, Vec2, Visuals};

/// Which of the two looks the person can pick. Persisted in the settings
/// file, so the choice survives between runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum ThemeMode {
    #[default]
    Twilight,
    Daybreak,
}

/// All design tokens for one look.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    // ---- Colours -----------------------------------------------------------
    /// The page background behind the cards.
    pub canvas: Color32,
    /// Card / panel surface (sidebar, header, hero frame).
    pub surface: Color32,
    /// Slightly raised elements: buttons, toggle pills, info cards.
    pub elevated: Color32,
    /// Hairline borders around cards and controls.
    pub border: Color32,
    /// Main reading colour.
    pub text_primary: Color32,
    /// Secondary labels, subtitles, status line.
    pub text_secondary: Color32,
    /// Hints and captions (used for larger / less critical text).
    pub text_muted: Color32,
    /// The brand orange — selected states, links, focus rings.
    pub accent: Color32,
    /// Call-to-action gradient, left stop.
    pub cta_from: Color32,
    /// Call-to-action gradient, right stop.
    pub cta_to: Color32,
    /// Text drawn on top of the CTA gradient (dark, so it passes WCAG AA
    /// on both gradient stops).
    pub on_cta: Color32,
    /// Translucent fill for the glassmorphic hero overlay.
    pub overlay: Color32,

    // ---- Spacing (8px rhythm) ------------------------------------------------
    pub space_1: f32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,

    // ---- Corner radii ---------------------------------------------------------
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
}

impl Theme {
    /// The dark "Twilight" look from the mockup.
    pub fn twilight() -> Self {
        Self {
            canvas: Color32::from_rgb(0x0F, 0x12, 0x19),
            surface: Color32::from_rgb(0x16, 0x1B, 0x26),
            elevated: Color32::from_rgb(0x1E, 0x25, 0x34),
            border: Color32::from_rgb(0x28, 0x31, 0x44),
            text_primary: Color32::from_rgb(0xF4, 0xF6, 0xFA),
            text_secondary: Color32::from_rgb(0x94, 0xA0, 0xB8),
            text_muted: Color32::from_rgb(0x64, 0x70, 0x87),
            accent: Color32::from_rgb(0xFF, 0x7A, 0x3D),
            cta_from: Color32::from_rgb(0xFF, 0x7A, 0x3D),
            cta_to: Color32::from_rgb(0xF2, 0x4B, 0x6A),
            on_cta: Color32::from_rgb(0x26, 0x12, 0x0A),
            overlay: Color32::from_rgba_unmultiplied(0x0F, 0x12, 0x19, 210),

            space_1: 8.0,
            space_2: 16.0,
            space_3: 24.0,
            space_4: 32.0,

            radius_sm: 8.0,
            radius_md: 12.0,
            radius_lg: 16.0,
        }
    }

    /// The light "Daybreak" look: same brand, lighter surfaces. The CTA
    /// gradient stays identical so the app keeps one recognisable identity.
    pub fn daybreak() -> Self {
        Self {
            canvas: Color32::from_rgb(0xF4, 0xF5, 0xF9),
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            elevated: Color32::from_rgb(0xEC, 0xEF, 0xF5),
            border: Color32::from_rgb(0xD6, 0xDB, 0xE5),
            text_primary: Color32::from_rgb(0x1A, 0x22, 0x33),
            text_secondary: Color32::from_rgb(0x49, 0x56, 0x6B),
            text_muted: Color32::from_rgb(0x67, 0x74, 0x8A),
            accent: Color32::from_rgb(0xC2, 0x4E, 0x12),
            cta_from: Color32::from_rgb(0xFF, 0x7A, 0x3D),
            cta_to: Color32::from_rgb(0xF2, 0x4B, 0x6A),
            on_cta: Color32::from_rgb(0x26, 0x12, 0x0A),
            overlay: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 205),

            space_1: 8.0,
            space_2: 16.0,
            space_3: 24.0,
            space_4: 32.0,

            radius_sm: 8.0,
            radius_md: 12.0,
            radius_lg: 16.0,
        }
    }

    /// Pick the tokens for a mode.
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Twilight => Self::twilight(),
            ThemeMode::Daybreak => Self::daybreak(),
        }
    }

    /// Map the tokens onto egui's style so every built-in widget follows
    /// the theme without the UI code touching colours.
    pub fn apply(&self, style: &mut Style) {
        // Spacing: the 8px rhythm, a little room inside buttons.
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 7.0);
        style.spacing.indent = self.space_2;

        let v: &mut Visuals = &mut style.visuals;
        v.panel_fill = self.surface;
        v.window_fill = self.surface;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.window_rounding = Rounding::same(self.radius_lg);
        v.menu_rounding = Rounding::same(self.radius_md);
        v.extreme_bg_color = self.canvas;
        v.faint_bg_color = self.canvas;
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0_f32, self.accent);

        v.widgets.noninteractive.bg_fill = self.elevated;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);

        v.widgets.hovered.bg_fill = self.lighten(self.elevated, 0.10);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);

        v.widgets.active.bg_fill = self.accent;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.6_f32, self.on_cta);

        v.widgets.open.bg_fill = self.lighten(self.elevated, 0.06);
        v.widgets.open.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
    }

    /// A slightly lighter version of `color` — used for hovers on the
    /// theme's own surfaces.
    pub fn lighten(&self, color: Color32, amount: f32) -> Color32 {
        color.lerp_to_gamma(Color32::WHITE, amount.clamp(0.0, 1.0))
    }

    /// A slightly darker version of `color` — used for pressed states.
    pub fn darken(&self, color: Color32, amount: f32) -> Color32 {
        color.lerp_to_gamma(Color32::BLACK, amount.clamp(0.0, 1.0))
    }
}

/// Relative luminance per WCAG 2.x (pure, testable). Kept next to the tokens
/// so colour choices can always be checked against the contrast rules.
#[allow(dead_code)]
pub fn luminance(c: Color32) -> f32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// WCAG 2.x contrast ratio between two colours (pure, testable).
#[allow(dead_code)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// A margin with different horizontal and vertical values, without relying
/// on a particular `Margin` constructor signature.
pub fn margin(h: f32, v: f32) -> Margin {
    Margin {
        left: h,
        right: h,
        top: v,
        bottom: v,
    }
}