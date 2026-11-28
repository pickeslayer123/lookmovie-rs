// ui/components.rs
// Shared, hand-styled widgets for the dark UI.

use super::icons;
use super::theme;
use crate::cache::PosterCache;
use crate::types::MediaStub;
use egui::{pos2, vec2, Align2, Color32, Rect, Response, Sense, Shape, Stroke, Ui};

// ---------------------------------------------------------------------------
// Media card
// ---------------------------------------------------------------------------

/// A full-size poster card. Clicking it returns the click response.
pub fn media_card(ui: &mut Ui, stub: &MediaStub, cache: &PosterCache) -> Response {
    media_card_sized(ui, stub, cache, theme::CARD_W)
}

/// A poster card at a caller-chosen width, used by the recently watched strip.
pub fn media_card_sized(
    ui: &mut Ui,
    stub: &MediaStub,
    cache: &PosterCache,
    width: f32,
) -> Response {
    let poster_h = width * 1.5;
    let card_h = poster_h + 42.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, card_h), Sense::click());

    if !ui.is_rect_visible(rect) {
        return resp;
    }

    let painter = ui.painter();
    let poster = Rect::from_min_size(rect.min, vec2(width, poster_h));
    let hovered = resp.hovered();

    if hovered {
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(width, card_h)),
            theme::CARD_ROUNDING,
            theme::SURFACE,
        );
    }

    // Poster with rounded corners.
    if let Some(tex) = cache.get(&stub.slug) {
        egui::Image::new(egui::load::SizedTexture::new(tex.id(), poster.size()))
            .rounding(theme::CARD_ROUNDING)
            .paint_at(ui, poster);
    } else {
        painter.rect_filled(poster, theme::CARD_ROUNDING, theme::SURFACE_2);
        painter.text(
            poster.center(),
            Align2::CENTER_CENTER,
            "…",
            egui::FontId::proportional(26.0),
            theme::TEXT_MUTED,
        );
    }

    // Rating pill.
    if let Some(rating) = stub.rating {
        let badge = Rect::from_min_size(
            pos2(poster.min.x + 8.0, poster.min.y + 8.0),
            vec2(52.0, 22.0),
        );
        painter.rect_filled(badge, theme::CHIP_ROUNDING, Color32::from_black_alpha(180));
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            format!("★ {rating:.1}"),
            egui::FontId::proportional(11.0),
            theme::GOLD,
        );
    }

    // Hover play affordance.
    if hovered {
        painter.circle_filled(poster.center(), 24.0, Color32::from_black_alpha(170));
        icons::paint_play(
            painter,
            Rect::from_center_size(poster.center(), vec2(42.0, 42.0)),
            Color32::WHITE,
        );
        painter.rect_stroke(
            poster,
            theme::CARD_ROUNDING,
            Stroke::new(1.5_f32, theme::ACCENT),
        );
    }

    // Title + year below the poster.
    let title_pos = pos2(rect.min.x + 2.0, poster.max.y + 10.0);
    let title_chars = ((width / 7.2).floor() as usize).clamp(10, 26);
    painter.text(
        title_pos,
        Align2::LEFT_TOP,
        truncate(&stub.title, title_chars),
        egui::FontId::proportional(13.0),
        if hovered {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        },
    );

    let mut meta = Vec::new();
    if let Some(year) = stub.year {
        meta.push(year.to_string());
    }
    if !meta.is_empty() {
        painter.text(
            pos2(rect.min.x + 2.0, poster.max.y + 30.0),
            Align2::LEFT_TOP,
            meta.join("  ·  "),
            egui::FontId::proportional(11.0),
            theme::TEXT_MUTED,
        );
    }

    resp
}

// ---------------------------------------------------------------------------
// Pills
// ---------------------------------------------------------------------------

/// Main navigation pill (Movies / Shows).
pub fn nav_pill(ui: &mut Ui, label: &str, active: bool) -> Response {
    pill(ui, label, active, 30.0, 13.0)
}

/// A compact quality chip in the player control bar.
pub fn quality_chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    pill(ui, label, active, 26.0, 11.0)
}

fn pill(ui: &mut Ui, label: &str, active: bool, height: f32, font_size: f32) -> Response {
    let font = egui::FontId::proportional(font_size);
    let text_w = ui.fonts(|f| f.glyph_width(&font, 'x')) * label.chars().count() as f32;
    let width = text_w + 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());

    let (fill, text_color) = if active {
        (theme::ACCENT, theme::TEXT_PRIMARY)
    } else if resp.hovered() {
        (theme::SURFACE_HOVER, theme::TEXT_PRIMARY)
    } else {
        (theme::SURFACE, theme::TEXT_SECONDARY)
    };

    ui.painter().rect_filled(rect, theme::CHIP_ROUNDING, fill);
    if !active {
        ui.painter().rect_stroke(
            rect,
            theme::CHIP_ROUNDING,
            Stroke::new(1.0_f32, theme::BORDER),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        text_color,
    );

    resp
}

/// Genre chip, kept as a named alias for the home screen.
pub fn genre_chip(ui: &mut Ui, label: &str, active: bool) -> bool {
    nav_pill(ui, label, active).clicked()
}

// ---------------------------------------------------------------------------
// Section header / dividers
// ---------------------------------------------------------------------------

pub fn section_header(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(19.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        if let Some(subtitle) = subtitle {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(subtitle)
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            );
        }
    });
}

pub fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0_f32, theme::BORDER),
    );
    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// Seek bar
// ---------------------------------------------------------------------------

/// Minimal draggable seek bar. Returns the response and a new value when the
/// user clicks or drags it.
pub fn seek_bar(ui: &mut Ui, value: f32, max: f32, width: f32) -> (Response, Option<f32>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(80.0), 22.0), Sense::click_and_drag());
    let p = ui.painter();
    let max = max.max(0.001);
    let ratio = (value / max).clamp(0.0, 1.0);

    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 8.0, 4.0));
    p.rect_filled(track, 2.0, theme::SURFACE_2);

    let filled = Rect::from_min_size(track.min, vec2(track.width() * ratio, track.height()));
    if ratio > 0.0 {
        p.rect_filled(filled, 2.0, theme::ACCENT);
    }

    let knob_x = track.min.x + track.width() * ratio;
    let knob_r = if resp.hovered() || resp.dragged() {
        6.5
    } else {
        4.5
    };
    p.circle_filled(pos2(knob_x, track.center().y), knob_r, theme::TEXT_PRIMARY);

    let new_value = if resp.clicked() || resp.dragged() {
        ui.input(|input| input.pointer.interact_pos())
            .map(|pointer| {
                let t = ((pointer.x - track.min.x) / track.width()).clamp(0.0, 1.0);
                t * max
            })
    } else {
        None
    };

    (resp, new_value)
}

/// Compact volume bar, so the main control row stays clean.
pub fn volume_bar(ui: &mut Ui, value: f32, width: f32) -> Option<f32> {
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(54.0), 20.0), Sense::click_and_drag());
    let p = ui.painter();
    let max = 100.0_f32;
    let ratio = (value / max).clamp(0.0, 1.0);

    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 6.0, 3.0));
    p.rect_filled(track, 1.5, theme::SURFACE_2);
    let filled = Rect::from_min_size(track.min, vec2(track.width() * ratio, track.height()));
    p.rect_filled(filled, 1.5, theme::TEXT_SECONDARY);

    let knob_x = track.min.x + track.width() * ratio;
    p.circle_filled(pos2(knob_x, track.center().y), 3.5, theme::TEXT_PRIMARY);

    if resp.clicked() || resp.dragged() {
        ui.input(|input| input.pointer.interact_pos())
            .map(|pointer| {
                let t = ((pointer.x - track.min.x) / track.width()).clamp(0.0, 1.0);
                t * max
            })
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Pagination
// ---------------------------------------------------------------------------

/// Returns the page the user wants to jump to, if any.
pub fn pagination(ui: &mut Ui, page: u32, loading: bool) -> Option<u32> {
    let mut target = None;

    ui.horizontal(|ui| {
        ui.add_enabled_ui(page > 1 && !loading, |ui| {
            if ui.button("<  Previous").clicked() {
                target = Some(page.saturating_sub(1).max(1));
            }
        });

        ui.colored_label(theme::TEXT_MUTED, format!("Page {page}"));

        ui.add_enabled_ui(!loading, |ui| {
            if ui.button("Next  >").clicked() {
                target = Some(page + 1);
            }
        });
    });

    target
}

// ---------------------------------------------------------------------------
// Loading / errors
// ---------------------------------------------------------------------------

pub fn loading_spinner(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = 7.0;
    let start = ui.input(|i| i.time) as f32 * 4.0;
    let mut points = Vec::with_capacity(20);
    for i in 0..=16 {
        let a = start + i as f32 / 16.0 * std::f32::consts::TAU;
        points.push(pos2(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    p.add(Shape::line(points, Stroke::new(2.0_f32, theme::ACCENT)));
    ui.ctx().request_repaint();
}

pub fn error_banner(ui: &mut Ui, msg: &str) {
    egui::Frame::none()
        .fill(theme::ACCENT_SOFT)
        .stroke(Stroke::new(1.0_f32, theme::ACCENT))
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .rounding(8.0)
        .show(ui, |ui| {
            ui.colored_label(theme::TEXT_PRIMARY, format!("⚠  {msg}"));
        });
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        format!(
            "{}…",
            s.chars()
                .take(max_chars.saturating_sub(1))
                .collect::<String>()
        )
    }
}
