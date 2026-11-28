// ui/icons.rs
// Small, hand-painted icons so the player does not depend on emoji glyphs.

use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Rect, Response, Sense, Shape, Stroke, Ui,
};

use super::theme;

/// A round icon button with a subtle border, hover fill and tooltip.
pub fn round_button(
    ui: &mut Ui,
    size: f32,
    tooltip: &str,
    active: bool,
    draw: impl FnOnce(&Painter, Rect, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    let fill = if active {
        theme::ACCENT
    } else if resp.hovered() {
        theme::SURFACE_HOVER
    } else {
        Color32::TRANSPARENT
    };

    if fill != Color32::TRANSPARENT {
        p.circle_filled(rect.center(), size * 0.5, fill);
    }
    p.circle_stroke(
        rect.center(),
        (size * 0.5 - 0.5).max(1.0),
        Stroke::new(1.0_f32, theme::BORDER),
    );

    let color = if active || resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    draw(p, rect, color);
    resp.on_hover_text(tooltip)
}

/// A larger accent-filled control, used for play/pause.
pub fn primary_button(
    ui: &mut Ui,
    size: f32,
    tooltip: &str,
    draw: impl FnOnce(&Painter, Rect, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        theme::ACCENT_HOVER
    } else {
        theme::ACCENT
    };
    p.circle_filled(rect.center(), size * 0.5, fill);
    draw(p, rect, theme::TEXT_PRIMARY);
    resp.on_hover_text(tooltip)
}

pub fn paint_play(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.26;
    let points = vec![
        pos2(c.x - s * 0.65, c.y - s),
        pos2(c.x - s * 0.65, c.y + s),
        pos2(c.x + s, c.y),
    ];
    p.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

pub fn paint_pause(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.20;
    let w = s * 0.65;
    let h = s * 2.1;
    p.rect_filled(
        Rect::from_center_size(pos2(c.x - s * 0.6, c.y), vec2(w, h)),
        2.0,
        color,
    );
    p.rect_filled(
        Rect::from_center_size(pos2(c.x + s * 0.6, c.y), vec2(w, h)),
        2.0,
        color,
    );
}

/// Circular arrow with a centered "5".
pub fn paint_skip(p: &Painter, rect: Rect, color: Color32, forward: bool) {
    let c = rect.center();
    let r = rect.width() * 0.31;
    let start_deg = if forward { 300.0_f32 } else { 240.0_f32 };
    let sweep = 300.0_f32;
    let mut points = Vec::with_capacity(36);
    for i in 0..=32 {
        let t = i as f32 / 32.0;
        let angle = if forward {
            (start_deg + sweep * t).to_radians()
        } else {
            (start_deg - sweep * t).to_radians()
        };
        points.push(pos2(c.x + r * angle.cos(), c.y + r * angle.sin()));
    }
    p.add(Shape::line(points, Stroke::new(1.8_f32, color)));

    let end_angle = if forward {
        (start_deg + sweep).to_radians()
    } else {
        (start_deg - sweep).to_radians()
    };
    let tip = pos2(c.x + r * end_angle.cos(), c.y + r * end_angle.sin());
    let tangent = if forward {
        vec2(-end_angle.sin(), end_angle.cos())
    } else {
        vec2(end_angle.sin(), -end_angle.cos())
    };
    let normal = vec2(end_angle.cos(), end_angle.sin());
    let head = vec![
        tip,
        tip - tangent * 7.0 + normal * 3.4,
        tip - tangent * 7.0 - normal * 3.4,
    ];
    p.add(Shape::convex_polygon(head, color, Stroke::NONE));

    p.text(
        c,
        Align2::CENTER_CENTER,
        "5",
        FontId::proportional(rect.width() * 0.30),
        color,
    );
}

pub fn paint_volume(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.24;
    let speaker = vec![
        pos2(c.x - s, c.y - s * 0.45),
        pos2(c.x - s * 0.25, c.y - s * 0.45),
        pos2(c.x + s * 0.35, c.y - s),
        pos2(c.x + s * 0.35, c.y + s),
        pos2(c.x - s * 0.25, c.y + s * 0.45),
        pos2(c.x - s, c.y + s * 0.45),
    ];
    p.add(Shape::convex_polygon(speaker, color, Stroke::NONE));

    for (radius, width) in [(s * 0.95, 1.2_f32), (s * 1.45, 1.2_f32)] {
        let mut points = Vec::with_capacity(12);
        for i in 0..=10 {
            let angle = (-45.0_f32 + 90.0 * i as f32 / 10.0).to_radians();
            points.push(pos2(
                c.x + s * 0.35 + radius * angle.cos() * 0.6,
                c.y + radius * angle.sin() * 0.6,
            ));
        }
        p.add(Shape::line(points, Stroke::new(width, color)));
    }
}

pub fn paint_fullscreen(p: &Painter, rect: Rect, color: Color32, on: bool) {
    let c = rect.center();
    let s = rect.width() * 0.26;
    let stroke = Stroke::new(1.6_f32, color);
    let corners = [
        (vec2(-1.0, -1.0), vec2(1.0, 0.0)),
        (vec2(1.0, -1.0), vec2(-1.0, 0.0)),
        (vec2(-1.0, 1.0), vec2(1.0, 0.0)),
        (vec2(1.0, 1.0), vec2(-1.0, 0.0)),
    ];

    for (dir, inward) in corners {
        let corner = pos2(c.x + dir.x * s, c.y + dir.y * s);
        let dx = inward.x * s * if on { -0.45 } else { 0.55 };
        let dy = dir.y * s * if on { -0.45 } else { 0.55 };
        p.line_segment([corner, pos2(corner.x + dx, corner.y)], stroke);
        p.line_segment([corner, pos2(corner.x, corner.y + dy)], stroke);
    }
}

pub fn paint_back(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width() * 0.22;
    p.line_segment(
        [pos2(c.x + s * 0.45, c.y - s), pos2(c.x - s * 0.55, c.y)],
        Stroke::new(1.8_f32, color),
    );
    p.line_segment(
        [pos2(c.x - s * 0.55, c.y), pos2(c.x + s * 0.45, c.y + s)],
        Stroke::new(1.8_f32, color),
    );
}

pub fn paint_chevron(p: &Painter, rect: Rect, color: Color32, forward: bool) {
    let c = rect.center();
    let s = rect.width() * 0.20;
    let sign = if forward { 1.0 } else { -1.0 };
    p.line_segment(
        [
            pos2(c.x - sign * s * 0.4, c.y - s),
            pos2(c.x + sign * s * 0.5, c.y),
        ],
        Stroke::new(1.8_f32, color),
    );
    p.line_segment(
        [
            pos2(c.x + sign * s * 0.5, c.y),
            pos2(c.x - sign * s * 0.4, c.y + s),
        ],
        Stroke::new(1.8_f32, color),
    );
}

/// Red rounded square with a white play triangle.
pub fn logo(p: &Painter, rect: Rect) {
    p.rect_filled(rect, 7.0, theme::ACCENT);
    let c = rect.center();
    let s = rect.width() * 0.22;
    p.add(Shape::convex_polygon(
        vec![
            pos2(c.x - s * 0.6, c.y - s),
            pos2(c.x - s * 0.6, c.y + s),
            pos2(c.x + s * 0.9, c.y),
        ],
        Color32::WHITE,
        Stroke::NONE,
    ));
}
