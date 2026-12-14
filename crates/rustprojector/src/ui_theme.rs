//! Windows 11 inspired look and feel.
//!
//! The palette follows the Fluent design language: soft neutral surfaces,
//! eight-pixel rounded corners, thin outlines and a single blue accent.  Both
//! the light and dark variants are configured so that the application follows
//! the Windows theme setting.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle,
    Theme, Visuals,
};

/// Fluent accent used for selected items and focus rings.
pub const ACCENT: Color32 = Color32::from_rgb(0, 95, 184);
/// Accent used for links in dark mode.
pub const ACCENT_DARK: Color32 = Color32::from_rgb(76, 194, 255);

/// Install the RustProjector style for both Windows themes.
pub fn install(ctx: &egui::Context) {
    let preference = match std::env::var("RUSTPROJECTOR_THEME") {
        Ok(value) if value.eq_ignore_ascii_case("light") => egui::ThemePreference::Light,
        Ok(value) if value.eq_ignore_ascii_case("dark") => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    ctx.set_theme(preference);
    ctx.style_mut_of(Theme::Light, |style| apply(style, false));
    ctx.style_mut_of(Theme::Dark, |style| apply(style, true));
}

/// Text colour that contrasts with the accent surface.
pub fn on_accent(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// The Fluent accent suitable for the active theme.
pub fn accent(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        ACCENT_DARK
    } else {
        ACCENT
    }
}

/// Background of the selected row in the settings navigation.
pub fn sidebar_selected(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(58, 58, 58)
    } else {
        Color32::from_rgb(234, 234, 234)
    }
}

/// Background of a hovered settings navigation row.
pub fn sidebar_hover(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(45, 45, 45)
    } else {
        Color32::from_rgb(240, 240, 240)
    }
}

/// The surface colour used by the application header and status bar.
pub fn chrome_fill(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(31, 31, 31)
    } else {
        Color32::from_rgb(249, 249, 249)
    }
}

/// The surface colour used by cards and grouped sections.
pub fn card_fill(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(39, 39, 39)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

/// The outline colour used around cards and the header.
pub fn card_stroke(visuals: &Visuals) -> Color32 {
    if visuals.dark_mode {
        Color32::from_rgb(58, 58, 58)
    } else {
        Color32::from_rgb(226, 226, 226)
    }
}

fn apply(style: &mut Style, dark: bool) {
    let visuals = &mut style.visuals;

    let text = if dark {
        Color32::from_rgb(242, 242, 242)
    } else {
        Color32::from_rgb(27, 27, 27)
    };
    let panel = if dark {
        Color32::from_rgb(32, 32, 32)
    } else {
        Color32::from_rgb(243, 243, 243)
    };
    let card = if dark {
        Color32::from_rgb(39, 39, 39)
    } else {
        Color32::from_rgb(255, 255, 255)
    };
    let control = if dark {
        Color32::from_rgb(45, 45, 45)
    } else {
        Color32::from_rgb(253, 253, 253)
    };
    let control_hover = if dark {
        Color32::from_rgb(52, 52, 52)
    } else {
        Color32::from_rgb(247, 247, 247)
    };
    let control_active = if dark {
        Color32::from_rgb(41, 41, 41)
    } else {
        Color32::from_rgb(240, 240, 240)
    };
    let border = if dark {
        Color32::from_rgb(61, 61, 61)
    } else {
        Color32::from_rgb(216, 216, 216)
    };
    let border_hover = if dark {
        Color32::from_rgb(78, 78, 78)
    } else {
        Color32::from_rgb(197, 197, 197)
    };
    let border_active = if dark {
        Color32::from_rgb(96, 96, 96)
    } else {
        Color32::from_rgb(173, 173, 173)
    };

    visuals.dark_mode = dark;
    visuals.override_text_color = None;
    visuals.panel_fill = panel;
    visuals.window_fill = card;
    visuals.window_stroke = Stroke::new(1.0_f32, border);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_highlight_topmost = false;
    visuals.window_shadow = Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 38 }),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 3],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 80 } else { 30 }),
    };
    visuals.faint_bg_color = if dark {
        Color32::from_rgb(38, 38, 38)
    } else {
        Color32::from_rgb(247, 247, 247)
    };
    visuals.extreme_bg_color = if dark {
        Color32::from_rgb(27, 27, 27)
    } else {
        Color32::from_rgb(255, 255, 255)
    };
    visuals.code_bg_color = if dark {
        Color32::from_rgb(30, 30, 30)
    } else {
        Color32::from_rgb(240, 240, 240)
    };
    visuals.hyperlink_color = if dark { ACCENT_DARK } else { ACCENT };
    visuals.warn_fg_color = if dark {
        Color32::from_rgb(252, 225, 0)
    } else {
        Color32::from_rgb(157, 93, 0)
    };
    visuals.error_fg_color = if dark {
        Color32::from_rgb(255, 153, 164)
    } else {
        Color32::from_rgb(196, 43, 28)
    };
    visuals.striped = true;
    visuals.slider_trailing_fill = true;
    visuals.button_frame = true;
    visuals.collapsing_header_frame = false;
    visuals.indent_has_left_vline = false;
    visuals.selection.bg_fill = if dark { ACCENT_DARK } else { ACCENT };
    visuals.selection.stroke =
        Stroke::new(1.0_f32, if dark { Color32::BLACK } else { Color32::WHITE });

    visuals.widgets.noninteractive = widget(card, card, border, text, 6);
    visuals.widgets.inactive = widget(control, control, border, text, 6);
    visuals.widgets.hovered = widget(control_hover, control_hover, border_hover, text, 6);
    visuals.widgets.active = widget(control_active, control_active, border_active, text, 6);
    visuals.widgets.open = widget(control_hover, control_hover, border_hover, text, 6);
    visuals.widgets.noninteractive.expansion = 0.0;
    visuals.widgets.inactive.expansion = 0.0;
    visuals.widgets.hovered.expansion = 0.0;
    visuals.widgets.active.expansion = 0.0;

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.menu_margin = Margin::symmetric(6, 6);
    style.spacing.interact_size = egui::vec2(40.0, 30.0);
    style.spacing.indent = 18.0;
    style.spacing.slider_width = 160.0;
    style.spacing.combo_width = 140.0;
    style.spacing.text_edit_width = 240.0;
    style.spacing.icon_width = 18.0;
    style.spacing.icon_width_inner = 10.0;
    style.spacing.icon_spacing = 8.0;
    style.spacing.combo_height = 280.0;
    let mut scroll = egui::style::ScrollStyle::thin();
    scroll.bar_width = 8.0;
    scroll.floating_allocated_width = 6.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.dormant_handle_opacity = 0.0;
    scroll.active_background_opacity = 0.25;
    scroll.active_handle_opacity = 0.7;
    style.spacing.scroll = scroll;

    style.animation_time = 0.12;
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(22.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        ),
    ]
    .into();
}

fn widget(
    bg_fill: Color32,
    weak_bg_fill: Color32,
    border: Color32,
    text: Color32,
    radius: u8,
) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill,
        weak_bg_fill,
        bg_stroke: Stroke::new(1.0_f32, border),
        corner_radius: CornerRadius::same(radius),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    }
}
