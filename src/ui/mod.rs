// ui/mod.rs
pub mod components;
pub mod detail;
pub mod home;
pub mod icons;
pub mod player;
pub mod search;

/// Shared dark palette and global egui style.
pub mod theme {
    use egui::{Color32, FontFamily, FontId, Rounding, Stroke, TextStyle, Visuals};

    pub const BG: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0c);
    pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x12, 0x16);
    pub const SURFACE_2: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x20);
    pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x22, 0x22, 0x2a);
    pub const BORDER: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x32);
    pub const ACCENT: Color32 = Color32::from_rgb(0xe5, 0x09, 0x14);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xff, 0x1a, 0x24);
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x2a, 0x0a, 0x0e);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf6);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xa1, 0xa1, 0xaa);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6b, 0x6b, 0x76);
    pub const GOLD: Color32 = Color32::from_rgb(0xf5, 0xc2, 0x42);

    pub const CARD_ROUNDING: Rounding = Rounding::same(10.0);
    pub const CHIP_ROUNDING: Rounding = Rounding::same(999.0);

    pub const CARD_W: f32 = 176.0;

    pub fn apply(ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();

        let mut visuals = Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = SURFACE;
        visuals.faint_bg_color = SURFACE;
        visuals.extreme_bg_color = Color32::from_rgb(0x07, 0x07, 0x09);
        visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.window_rounding = Rounding::same(12.0);
        visuals.menu_rounding = Rounding::same(10.0);
        visuals.popup_shadow = egui::epaint::Shadow {
            offset: egui::vec2(0.0, 6.0),
            blur: 16.0,
            spread: 0.0,
            color: Color32::from_black_alpha(140),
        };
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.hyperlink_color = ACCENT;

        visuals.widgets.noninteractive.bg_fill = SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

        visuals.widgets.inactive.bg_fill = SURFACE;
        visuals.widgets.inactive.weak_bg_fill = SURFACE;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.rounding = Rounding::same(8.0);

        visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
        visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
        visuals.widgets.hovered.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(0x3a, 0x3a, 0x44));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.hovered.rounding = Rounding::same(8.0);

        visuals.widgets.active.bg_fill = ACCENT;
        visuals.widgets.active.weak_bg_fill = ACCENT;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.active.rounding = Rounding::same(8.0);

        visuals.widgets.open.bg_fill = SURFACE_2;
        visuals.widgets.open.weak_bg_fill = SURFACE_2;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.open.rounding = Rounding::same(8.0);

        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size = egui::vec2(28.0, 26.0);
        style.spacing.slider_width = 110.0;
        style.spacing.combo_width = 110.0;

        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(24.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(11.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();

        ctx.set_style(style);
    }
}
