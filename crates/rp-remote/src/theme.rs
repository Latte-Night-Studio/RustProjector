//! Fluent-inspired theme for the phone application.
//!
//! The layout is designed for touch: large controls, rounded cards and a
//! clear accent colour in both light and dark mode.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals,
};

pub const LIGHT_ACCENT: Color32 = Color32::from_rgb(0, 103, 192);
pub const DARK_ACCENT: Color32 = Color32::from_rgb(96, 205, 255);

pub fn accent(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        DARK_ACCENT
    } else {
        LIGHT_ACCENT
    }
}

pub fn on_accent(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn card_stroke(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(58, 58, 58)
    } else {
        Color32::from_rgb(229, 229, 229)
    }
}

pub fn muted(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(170, 170, 170)
    } else {
        Color32::from_rgb(96, 96, 96)
    }
}

pub fn danger(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(255, 153, 164)
    } else {
        Color32::from_rgb(196, 43, 28)
    }
}

pub fn success(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(108, 203, 95)
    } else {
        Color32::from_rgb(16, 124, 16)
    }
}

fn base_style(style: &mut egui::Style) {
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(24.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(16.5, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(16.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(13.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(15.0, FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 9.0);
    style.spacing.interact_size.y = 42.0;
    style.spacing.scroll.bar_width = 7.0;
    style.visuals.window_corner_radius = CornerRadius::same(14);
    style.visuals.menu_corner_radius = CornerRadius::same(10);
}

fn light_visuals() -> Visuals {
    let mut visuals = Visuals::light();
    visuals.panel_fill = Color32::from_rgb(243, 243, 243);
    visuals.window_fill = Color32::from_rgb(255, 255, 255);
    visuals.faint_bg_color = Color32::from_rgb(250, 250, 250);
    visuals.extreme_bg_color = Color32::from_rgb(237, 237, 237);
    visuals.override_text_color = None;
    visuals.hyperlink_color = LIGHT_ACCENT;
    visuals.selection.bg_fill = LIGHT_ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.widgets.noninteractive.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(229, 229, 229));
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(27, 27, 27));
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(10);
        widget.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(27, 27, 27));
        widget.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(229, 229, 229));
    }
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(249, 249, 249);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(249, 249, 249);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(214, 214, 214));
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(240, 240, 240);
    visuals.widgets.active.bg_fill = Color32::from_rgb(240, 240, 240);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(243, 243, 243);
    visuals
}

fn dark_visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(32, 32, 32);
    visuals.window_fill = Color32::from_rgb(39, 39, 39);
    visuals.faint_bg_color = Color32::from_rgb(45, 45, 45);
    visuals.extreme_bg_color = Color32::from_rgb(26, 26, 26);
    visuals.override_text_color = None;
    visuals.hyperlink_color = DARK_ACCENT;
    visuals.selection.bg_fill = Color32::from_rgb(0, 95, 184);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(45, 45, 45);
    visuals.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(45, 45, 45);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(58, 58, 58));
    visuals.widgets.noninteractive.fg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(243, 243, 243));
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(10);
        widget.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(243, 243, 243));
        widget.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(58, 58, 58));
    }
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(45, 45, 45);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(45, 45, 45);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(53, 53, 53);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(53, 53, 53);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(72, 72, 72));
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(39, 39, 39);
    visuals.widgets.active.bg_fill = Color32::from_rgb(39, 39, 39);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(51, 51, 51);
    visuals
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::System);
    ctx.all_styles_mut(base_style);
    ctx.set_visuals_of(Theme::Light, light_visuals());
    ctx.set_visuals_of(Theme::Dark, dark_visuals());
}
