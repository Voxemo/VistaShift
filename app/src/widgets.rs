//! Reusable building blocks for the VistaShift UI: buttons, toggle switches,
//! vector icons, cards, and two small pure helpers used by the hero.
//!
//! Everything here is presentation only — no app state, no business rules.

use crate::egui;
use crate::egui::{
    Align2, Color32, FontId, Pos2, Rect, Response, Rounding, Sense, Stroke, Ui, Vec2,
};

use crate::theme::Theme;

// ---------------------------------------------------------------------------
// Vector icons — drawn with primitives, so they stay crisp at any DPI.
// ---------------------------------------------------------------------------

/// The small set of vector icons the app uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconKind {
    Sun,
    Moon,
    ChevronLeft,
    ChevronRight,
    Check,
    Image,
    Mountain,
}

/// Draw `kind` centred inside `rect`, in `color`, cutting the moon's
/// crescent out of `bg`.
pub fn draw_icon(painter: &egui::Painter, kind: IconKind, rect: Rect, color: Color32, bg: Color32) {
    let c = rect.center();
    let w = rect.width().min(rect.height());
    match kind {
        IconKind::Sun => {
            painter.circle_filled(c, w * 0.18, color);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment(
                    [c + dir * (w * 0.27), c + dir * (w * 0.40)],
                    Stroke::new(1.6_f32, color),
                );
            }
        }
        IconKind::Moon => {
            painter.circle_filled(c, w * 0.32, color);
            // Bite out of the upper right to leave a crescent.
            painter.circle_filled(
                c + Vec2::new(w * 0.14, -w * 0.12),
                w * 0.26,
                bg,
            );
        }
        IconKind::ChevronLeft => {
            // Vertex on the left, the two tips on the right: "<".
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.min.x + w * 0.60, rect.min.y + w * 0.30),
                    Pos2::new(rect.min.x + w * 0.40, c.y),
                    Pos2::new(rect.min.x + w * 0.60, rect.max.y - w * 0.30),
                ],
                Stroke::new(2.0_f32, color),
            ));
        }
        IconKind::ChevronRight => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.min.x + w * 0.40, rect.min.y + w * 0.30),
                    Pos2::new(rect.min.x + w * 0.60, c.y),
                    Pos2::new(rect.min.x + w * 0.40, rect.max.y - w * 0.30),
                ],
                Stroke::new(2.0_f32, color),
            ));
        }
        IconKind::Check => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.min.x + w * 0.24, c.y + w * 0.02),
                    Pos2::new(rect.min.x + w * 0.42, c.y + w * 0.20),
                    Pos2::new(rect.min.x + w * 0.76, c.y - w * 0.18),
                ],
                Stroke::new(2.2_f32, color),
            ));
        }
        IconKind::Image => {
            // A picture frame with a little sun and two hills.
            let box_rect = Rect::from_center_size(c, Vec2::splat(w * 0.62));
            painter.rect_stroke(box_rect, 2.0, Stroke::new(1.6_f32, color));
            painter.circle_filled(
                Pos2::new(box_rect.min.x + w * 0.16, box_rect.min.y + w * 0.16),
                w * 0.05,
                color,
            );
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(box_rect.min.x + w * 0.08, box_rect.max.y - w * 0.10),
                    Pos2::new(box_rect.min.x + w * 0.26, box_rect.center().y),
                    Pos2::new(box_rect.min.x + w * 0.40, box_rect.max.y - w * 0.14),
                    Pos2::new(box_rect.min.x + w * 0.52, box_rect.center().y - w * 0.04),
                    Pos2::new(box_rect.max.x - w * 0.08, box_rect.max.y - w * 0.10),
                ],
                Stroke::new(1.6_f32, color),
            ));
        }
        IconKind::Mountain => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.min.x + w * 0.14, rect.max.y - w * 0.24),
                    Pos2::new(rect.min.x + w * 0.38, rect.min.y + w * 0.26),
                    Pos2::new(rect.min.x + w * 0.54, rect.min.y + w * 0.48),
                    Pos2::new(rect.min.x + w * 0.66, rect.min.y + w * 0.34),
                    Pos2::new(rect.max.x - w * 0.14, rect.max.y - w * 0.24),
                ],
                Stroke::new(1.8_f32, color),
            ));
            painter.circle_filled(
                Pos2::new(rect.max.x - w * 0.30, rect.min.y + w * 0.26),
                w * 0.07,
                color,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Small shared behaviours.
// ---------------------------------------------------------------------------

/// A click for custom-painted widgets: the mouse, or Enter/Space while the
/// widget holds keyboard focus (egui's built-in widgets do the same, so the
/// whole app stays keyboard navigable).
fn activate(ui: &Ui, response: &Response) -> bool {
    if response.clicked() {
        return true;
    }
    response.has_focus()
        && ui.input(|i| {
            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
        })
}

/// A visible focus ring for keyboard navigation (WCAG 2.4.7).
fn focus_ring(ui: &Ui, theme: &Theme, response: &Response, rect: Rect, rounding: f32) {
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect.expand(3.0), rounding + 3.0, Stroke::new(2.0_f32, theme.accent));
    }
}

/// Fill a rounded rectangle with a smooth horizontal gradient.
///
/// Painted as a single mesh with per-vertex colours, so there are no flat
/// mid-colour bands: the body is a fan of vertical slices whose top and
/// bottom edges follow the rounding, and small triangle fans close off the
/// four corners. Gamma-space interpolation keeps the mid-tones rich
/// instead of washing out.
pub fn paint_gradient(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    from: Color32,
    to: Color32,
) {
    let r = rounding
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0);
    let slices = 24;
    let w = rect.width();
    // Position along the gradient: 0 at the left edge, 1 at the right.
    let t_at = |x: f32| ((x - rect.min.x) / w).clamp(0.0, 1.0);

    let mut mesh = egui::Mesh::default();
    fn vertex(mesh: &mut egui::Mesh, pos: Pos2, colour: Color32) -> u32 {
        let idx = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: Pos2::ZERO,
            color: colour,
        });
        idx
    }

    // The body: vertical slices, the outermost pair pulled in by the
    // rounding so the corner fans below can close the corners off.
    let mut top_prev: Option<u32> = None;
    let mut bottom_prev: Option<u32> = None;
    for i in 0..=slices {
        let x = rect.min.x + w * (i as f32 / slices as f32);
        let inset = if i == 0 || i == slices { r } else { 0.0 };
        let top = vertex(
            &mut mesh,
            Pos2::new(x, rect.min.y + inset),
            from.lerp_to_gamma(to, t_at(x)),
        );
        let bottom = vertex(
            &mut mesh,
            Pos2::new(x, rect.max.y - inset),
            from.lerp_to_gamma(to, t_at(x)),
        );
        if let (Some(tp), Some(bp)) = (top_prev, bottom_prev) {
            mesh.add_triangle(tp, bottom, top);
            mesh.add_triangle(tp, bp, bottom);
        }
        top_prev = Some(top);
        bottom_prev = Some(bottom);
    }

    // The four rounded corners: a triangle fan over a quarter circle each,
    // coloured by where the corner sits along the gradient.
    let arc_segments = 5;
    let corners: [(Pos2, f32, f32); 4] = [
        // (centre of the corner circle, start angle, end angle) — angles in
        // screen space, where y grows downwards.
        (Pos2::new(rect.min.x + r, rect.min.y + r), 180.0, 270.0),
        (Pos2::new(rect.max.x - r, rect.min.y + r), 270.0, 360.0),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0, 90.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), 90.0, 180.0),
    ];
    for (centre, a0, a1) in corners {
        let centre_v = vertex(&mut mesh, centre, from.lerp_to_gamma(to, t_at(centre.x)));
        let mut prev: Option<u32> = None;
        for i in 0..=arc_segments {
            let angle = (a0 + (a1 - a0) * (i as f32 / arc_segments as f32)).to_radians();
            let pos = centre + Vec2::new(angle.cos(), angle.sin()) * r;
            let v = vertex(&mut mesh, pos, from.lerp_to_gamma(to, t_at(pos.x)));
            if let Some(p) = prev {
                mesh.add_triangle(centre_v, p, v);
            }
            prev = Some(v);
        }
    }

    painter.add(egui::Shape::mesh(mesh));
}

/// Measure a string's width with the current UI's font (for truncation).
pub fn measure_text(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            FontId::proportional(size),
            Color32::WHITE,
        )
        .size()
        .x
}

/// Shorten `text` so it fits `max_width`, ending with an ellipsis.
/// `measure` returns the pixel width of any candidate string (injectable
/// so this stays testable without a UI).
pub fn truncate_to_width(text: &str, max_width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        if measure(&candidate) > max_width {
            break;
        }
        out = candidate;
    }
    format!("{out}…")
}

// ---------------------------------------------------------------------------
// Buttons.
// ---------------------------------------------------------------------------

/// The primary call-to-action button: the brand gradient, hover lightens,
/// pressed darkens, keyboard focusable.
pub fn gradient_button(ui: &mut Ui, theme: &Theme, text: &str, min_size: Vec2) -> bool {
    let desired = Vec2::new(min_size.x.max(120.0), min_size.y.max(38.0));
    let (rect, response) = ui.allocate_at_least(desired, Sense::click());
    let painter = ui.painter();

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let (from, to) = if pressed {
        (theme.darken(theme.cta_from, 0.15), theme.darken(theme.cta_to, 0.15))
    } else if hovered {
        (theme.lighten(theme.cta_from, 0.10), theme.lighten(theme.cta_to, 0.10))
    } else {
        (theme.cta_from, theme.cta_to)
    };
    paint_gradient(painter, rect, theme.radius_md, from, to);

    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(15.0),
        theme.on_cta,
    );
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        theme.on_cta,
    );

    focus_ring(ui, theme, &response, rect, theme.radius_md);
    activate(ui, &response)
}

/// The quiet sibling of [`gradient_button`]: elevated surface, hairline
/// border, hover lightens.
pub fn secondary_button(ui: &mut Ui, theme: &Theme, text: &str, min_size: Vec2) -> bool {
    let desired = Vec2::new(min_size.x.max(120.0), min_size.y.max(34.0));
    let (rect, response) = ui.allocate_at_least(desired, Sense::click());
    let painter = ui.painter();

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let fill = if pressed {
        theme.darken(theme.elevated, 0.10)
    } else if hovered {
        theme.lighten(theme.elevated, 0.10)
    } else {
        theme.elevated
    };
    let stroke = if hovered { theme.accent } else { theme.border };
    painter.rect(rect, theme.radius_md, fill, Stroke::new(1.0_f32, stroke));

    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(14.0),
        theme.text_primary,
    );
    painter.galley(rect.center() - galley.size() / 2.0, galley, theme.text_primary);

    focus_ring(ui, theme, &response, rect, theme.radius_md);
    activate(ui, &response)
}

/// A small square icon button (header theme toggle, strip arrows).
pub fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    size: f32,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, &Theme),
) -> bool {
    let (rect, response) = ui.allocate_at_least(Vec2::splat(size), Sense::click());
    let painter = ui.painter();

    let fill = if response.hovered() {
        theme.lighten(theme.elevated, 0.10)
    } else {
        theme.elevated
    };
    let stroke = if response.hovered() { theme.accent } else { theme.border };
    painter.rect(rect, theme.radius_sm, fill, Stroke::new(1.0_f32, stroke));
    draw(painter, rect, theme);

    let response = response.on_hover_text(tooltip);
    focus_ring(ui, theme, &response, rect, theme.radius_sm);
    activate(ui, &response)
}

// ---------------------------------------------------------------------------
// Cards and switches.
// ---------------------------------------------------------------------------

/// A rounded card: elevated fill, hairline border, roomy inner margin.
pub fn card(ui: &mut Ui, theme: &Theme, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(theme.elevated)
        .stroke(Stroke::new(1.0_f32, theme.border))
        .rounding(theme.radius_md)
        .inner_margin(crate::theme::margin(12.0, 10.0))
        .show(ui, |ui| add_contents(ui));
}

/// A section heading inside a column ("Choose a wallpaper", "Automate"…).
pub fn section_title(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .strong()
            .size(15.0)
            .color(theme.text_primary),
    );
}

/// A selectable source card: icon disc, title, subtitle. Selected state gets
/// the accent border; the whole card is a keyboard-focusable click target.
pub fn source_card(
    ui: &mut Ui,
    theme: &Theme,
    selected: bool,
    icon: IconKind,
    title: &str,
    subtitle: &str,
    tooltip: &str,
) -> bool {
    let (rect, response) = ui.allocate_at_least(Vec2::new(ui.available_width(), 58.0), Sense::click());
    let painter = ui.painter();

    let fill = if selected {
        theme.lighten(theme.elevated, 0.06)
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

    // Icon disc on the left.
    let disc_center = Pos2::new(rect.min.x + 30.0, rect.center().y);
    let disc_fill = if selected { theme.accent } else { theme.canvas };
    painter.circle_filled(disc_center, 16.0, disc_fill);
    draw_icon(
        painter,
        icon,
        Rect::from_center_size(disc_center, Vec2::splat(24.0)),
        if selected { theme.on_cta } else { theme.text_secondary },
        disc_fill,
    );

    // Title and subtitle.
    let text_x = rect.min.x + 54.0;
    painter.text(
        Pos2::new(text_x, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.5),
        theme.text_primary,
    );
    painter.text(
        Pos2::new(text_x, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(12.0),
        theme.text_secondary,
    );

    let response = response.on_hover_text(tooltip);
    focus_ring(ui, theme, &response, rect, theme.radius_md);
    activate(ui, &response)
}

/// A toggle switch (pill + knob) with a label — the mockup's settings rows.
/// Returns `true` on the frame it was flipped. Clicking the label toggles
/// too; Enter/Space work while it holds keyboard focus.
pub fn toggle_switch(
    ui: &mut Ui,
    theme: &Theme,
    selected: &mut bool,
    label: &str,
    hint: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (pill_rect, mut response) = ui.allocate_at_least(Vec2::new(42.0, 24.0), Sense::click());
        let painter = ui.painter();

        let fill = if *selected { theme.accent } else { theme.elevated };
        let stroke = if *selected {
            Stroke::new(1.0_f32, theme.accent)
        } else {
            Stroke::new(1.0_f32, theme.border)
        };
        painter.rect(pill_rect, Rounding::same(12.0), fill, stroke);

        // The knob slides to the side that means "on".
        let knob_r = 8.0;
        let knob_x = if *selected {
            pill_rect.max.x - knob_r - 4.0
        } else {
            pill_rect.min.x + knob_r + 4.0
        };
        painter.circle_filled(
            Pos2::new(knob_x, pill_rect.center().y),
            knob_r,
            if *selected {
                Color32::WHITE
            } else {
                theme.text_secondary
            },
        );

        focus_ring(ui, theme, &response, pill_rect, 12.0);
        if activate(ui, &response) {
            *selected = !*selected;
            changed = true;
            response.mark_changed();
        }

        let label_response = ui
            .label(egui::RichText::new(label).size(13.5).color(theme.text_primary))
            .on_hover_text(hint);
        if label_response.clicked() {
            *selected = !*selected;
            changed = true;
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// Pure geometry helpers (tested without a UI).
// ---------------------------------------------------------------------------

/// Fit an image of `image_size` inside `rect`, preserving the aspect ratio
/// and centring — the hero preview's letterbox rule.
pub fn contain_fit(image_size: Vec2, rect: Rect) -> Rect {
    if image_size.x <= 0.0 || image_size.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / image_size.x).min(rect.height() / image_size.y);
    let size = Vec2::new(image_size.x * scale, image_size.y * scale);
    Rect::from_center_size(rect.center(), size)
}

