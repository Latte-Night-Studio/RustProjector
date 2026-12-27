//! Small UI helpers and platform integration.

use crate::icons::{self, Icon};
use crate::ui_theme;
use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, CornerRadius, CursorIcon, DragValue, FontId,
    Frame, Layout, Margin, Response, RichText, Sense, Stroke, StrokeKind, Ui,
};
use rp_core::{FontSpec, RgbColor};

/// Colour picker bound to an [`RgbColor`].
pub fn color_edit(ui: &mut Ui, label: &str, color: &mut RgbColor) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut rgb = [color.r, color.g, color.b];
        let response = ui.color_edit_button_srgb(&mut rgb);
        // A white swatch is otherwise invisible on the light card background.
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(ui_theme::RADIUS_SM),
            Stroke::new(1.0_f32, ui_theme::card_stroke(&ui.style().visuals)),
            StrokeKind::Inside,
        );
        if response.changed() {
            *color = RgbColor::new(rgb[0], rgb[1], rgb[2]);
        }
    });
}

/// Font family + point size editor.
pub fn font_edit(ui: &mut Ui, label: &str, font: &mut FontSpec) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(label);
        ui.add(
            egui::TextEdit::singleline(&mut font.family)
                .desired_width(100.0)
                .hint_text("шрифт"),
        );
        ui.add(
            DragValue::new(&mut font.point_size)
                .range(6..=300)
                .suffix(" pt"),
        );
        ui.checkbox(&mut font.italic, "курсив");
        ui.checkbox(&mut font.underline, "підкреслення");
    });
}

/// Horizontal/vertical alignment chooser. `0` is left/top, `1` centre and `2`
/// right/bottom, matching the values stored in the database.
pub fn alignment_edit(ui: &mut Ui, label: &str, value: &mut i32, vertical: bool) {
    let names: [&str; 3] = if vertical {
        ["Вгорі", "По центру", "Внизу"]
    } else {
        ["Ліворуч", "По центру", "Праворуч"]
    };
    ui.horizontal(|ui| {
        ui.label(label);
        ComboBox::from_id_salt(("alignment", label, vertical))
            .selected_text(names[(*value).clamp(0, 2) as usize])
            .show_ui(ui, |ui| {
                for (index, name) in names.iter().enumerate() {
                    ui.selectable_value(value, index as i32, *name);
                }
            });
    });
}

/// Pick a background image and store its bytes.
pub fn background_edit(
    ui: &mut Ui,
    use_background: &mut bool,
    name: &mut String,
    bytes: &mut Option<Vec<u8>>,
) {
    ui.checkbox(use_background, "Використовувати фонове зображення");
    ui.add_space(ui_theme::SPACE_1);
    ui.horizontal_wrapped(|ui| {
        if icon_button(
            ui,
            icons::FOLDER_OPEN,
            "Вибрати фон…",
            ButtonKind::Secondary,
        )
        .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Зображення",
                    &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff"],
                )
                .pick_file()
            {
                match std::fs::read(&path) {
                    Ok(data) => {
                        *bytes = Some(data);
                        *name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.to_string_lossy().to_string());
                    }
                    Err(err) => {
                        eprintln!("failed to read background: {err}");
                    }
                }
            }
        }
        if icon_button_enabled(
            ui,
            icons::DELETE,
            "Очистити",
            ButtonKind::Subtle,
            bytes.is_some() || !name.is_empty(),
        )
        .clicked()
        {
            *bytes = None;
            name.clear();
        }
        if name.is_empty() {
            ui.label(
                RichText::new("без зображення")
                    .size(ui_theme::CAPTION_SIZE)
                    .weak(),
            );
        } else {
            badge(ui, name);
        }
    });
}

/// Rounded card used by modal dialogs.
pub fn dialog_frame(ctx: &egui::Context) -> Frame {
    let visuals = ctx.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::card_fill(&visuals))
        .stroke(egui::Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(egui::CornerRadius::same(ui_theme::RADIUS_XL))
        .shadow(visuals.window_shadow)
        .inner_margin(egui::Margin::ZERO)
}

/// Width that keeps a dialog inside the application window with a generous
/// margin at every DPI scale.
pub fn dialog_width(ctx: &egui::Context, max: f32) -> f32 {
    (ctx.screen_rect().width() - 56.0).clamp(320.0, max)
}

/// Height that keeps a dialog inside the application window.
pub fn dialog_height(ctx: &egui::Context, max: f32) -> f32 {
    (ctx.screen_rect().height() - 56.0).clamp(280.0, max)
}

/// Visual weight of a standard application button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Subtle,
    Danger,
}

/// A button with the shared height, radius and hover states.
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind) -> Response {
    styled_button(ui, None, label, kind, true)
}

/// A standard button that is disabled without changing its label.
pub fn button_enabled(ui: &mut Ui, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    styled_button(ui, None, label, kind, enabled)
}

fn label_width(ui: &Ui, label: &str, size: f32) -> f32 {
    let font = FontId::proportional(size);
    let color = ui.visuals().text_color();
    ui.fonts(|fonts| fonts.layout_no_wrap(label.to_owned(), font, color).size().x)
}

/// Width that `icon_button` (or `button` when `icon` is `None`) will occupy,
/// so rows of controls can be laid out without wrapping.
pub fn button_width(ui: &Ui, icon: Option<Icon>, label: &str) -> f32 {
    let pad_x = 12.0;
    let icon_width = if icon.is_some() { 15.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        7.0
    } else {
        0.0
    };
    let text_width = label_width(ui, label, ui_theme::BODY_SIZE);
    let min_width = if icon.is_some() && label.is_empty() {
        ui_theme::CONTROL_HEIGHT
    } else {
        0.0
    };
    (pad_x * 2.0 + icon_width + gap + text_width).max(min_width)
}

/// Width that `toggle_chip` will occupy with the given icon and label.
pub fn toggle_chip_width(ui: &Ui, icon: Option<Icon>, label: &str) -> f32 {
    let pad_x = 10.0;
    let icon_width = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    pad_x * 2.0 + icon_width + gap + label_width(ui, label, 13.0)
}

/// Width that `badge` will occupy with the given text.
pub fn badge_width(ui: &Ui, text: &str) -> f32 {
    (label_width(ui, text, 11.5) + 14.0).max(24.0)
}

/// A button with a Fluent icon before the label.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, kind: ButtonKind) -> Response {
    styled_button(ui, Some(icon), label, kind, true)
}

/// An icon+label button with an explicit enabled state.
pub fn icon_button_enabled(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    styled_button(ui, Some(icon), label, kind, enabled)
}

fn styled_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let visuals = ui.style().visuals.clone();
    let font = FontId::proportional(ui_theme::BODY_SIZE);
    let text_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), visuals.text_color())
            .size()
            .x
    });
    let icon_size = 15.0;
    let icon_width = if icon.is_some() { icon_size } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        7.0
    } else {
        0.0
    };
    let width = button_width(ui, icon, label);
    let height = ui_theme::CONTROL_HEIGHT;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let accent = ui_theme::accent(&visuals);
    let border = ui_theme::card_stroke(&visuals);
    let danger = ui_theme::danger(&visuals);
    let weak = visuals.weak_text_color();

    let (fill, stroke_color, content) = if !enabled {
        let fill = match kind {
            ButtonKind::Primary | ButtonKind::Secondary | ButtonKind::Danger => {
                visuals.widgets.inactive.weak_bg_fill
            }
            ButtonKind::Subtle => Color32::TRANSPARENT,
        };
        let stroke = match kind {
            ButtonKind::Subtle => Color32::TRANSPARENT,
            _ => border,
        };
        (fill, stroke, weak)
    } else {
        match kind {
            ButtonKind::Primary => {
                let fill = if hovered {
                    ui_theme::accent_hover(&visuals)
                } else {
                    accent
                };
                (fill, Color32::TRANSPARENT, ui_theme::on_accent(&visuals))
            }
            ButtonKind::Secondary => {
                let fill = if pressed {
                    visuals.widgets.active.weak_bg_fill
                } else if hovered {
                    visuals.widgets.hovered.weak_bg_fill
                } else {
                    visuals.widgets.inactive.weak_bg_fill
                };
                let stroke = if hovered || pressed {
                    visuals.widgets.hovered.bg_stroke.color
                } else {
                    border
                };
                (fill, stroke, visuals.text_color())
            }
            ButtonKind::Subtle => {
                let fill = if pressed {
                    visuals.widgets.active.weak_bg_fill
                } else if hovered {
                    ui_theme::sidebar_hover(&visuals)
                } else {
                    Color32::TRANSPARENT
                };
                let content = if hovered || response.has_focus() {
                    visuals.text_color()
                } else {
                    weak
                };
                (fill, Color32::TRANSPARENT, content)
            }
            ButtonKind::Danger => {
                let fill = if pressed {
                    visuals.widgets.active.weak_bg_fill
                } else if hovered {
                    visuals.widgets.hovered.weak_bg_fill
                } else {
                    visuals.widgets.inactive.weak_bg_fill
                };
                let stroke = if hovered || pressed { danger } else { border };
                (fill, stroke, danger)
            }
        }
    };

    let radius = CornerRadius::same(ui_theme::RADIUS_MD);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, radius, fill);
    }
    if stroke_color != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2.0_f32, accent),
            StrokeKind::Inside,
        );
    }

    let content_width = icon_width + gap + text_width;
    let start_x = rect.center().x - content_width / 2.0;
    if let Some(icon) = icon {
        ui.painter().text(
            egui::pos2(start_x + icon_size / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon.glyph(),
            icon.font(icon_size),
            content,
        );
    }
    if !label.is_empty() {
        ui.painter().text(
            egui::pos2(start_x + icon_width + gap, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            content,
        );
    }

    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A compact icon-only action used in dense rows and headers.
pub fn icon_action(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    icon_action_colored(ui, icon, tooltip, active, enabled, false)
}

/// A compact destructive icon action (delete, clear, remove).
pub fn danger_icon_action(ui: &mut Ui, icon: Icon, tooltip: &str, enabled: bool) -> Response {
    icon_action_colored(ui, icon, tooltip, false, enabled, true)
}

fn icon_action_colored(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    enabled: bool,
    danger: bool,
) -> Response {
    let visuals = ui.style().visuals.clone();
    let size = 30.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let hovered = enabled && response.hovered();
    let accent = ui_theme::accent(&visuals);
    let fill = if active {
        accent
    } else if hovered {
        ui_theme::sidebar_hover(&visuals)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ui_theme::RADIUS_MD), fill);
    }
    let color = if !enabled {
        visuals.weak_text_color().gamma_multiply(0.6)
    } else if active {
        ui_theme::on_accent(&visuals)
    } else if danger {
        ui_theme::danger(&visuals)
    } else if hovered {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon.glyph(),
        icon.font(16.0),
        color,
    );
    let response = if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    };
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A pill-shaped toggle used for filters and display modes.
pub fn toggle_chip(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> Response {
    let visuals = ui.style().visuals.clone();
    let font = FontId::proportional(13.0);
    let text_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), visuals.text_color())
            .size()
            .x
    });
    let icon_size = 14.0;
    let icon_width = if icon.is_some() { icon_size } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let pad_x = 10.0;
    let width = pad_x * 2.0 + icon_width + gap + text_width;
    let height = ui_theme::CONTROL_HEIGHT_SM;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);
    let hovered = enabled && response.hovered();
    let accent = ui_theme::accent(&visuals);
    let border = ui_theme::card_stroke(&visuals);
    let (fill, stroke, content) = if !enabled {
        (
            visuals.widgets.inactive.weak_bg_fill,
            border,
            visuals.weak_text_color().gamma_multiply(0.7),
        )
    } else if selected {
        (accent, Color32::TRANSPARENT, ui_theme::on_accent(&visuals))
    } else if hovered {
        (
            visuals.widgets.hovered.weak_bg_fill,
            visuals.widgets.hovered.bg_stroke.color,
            visuals.text_color(),
        )
    } else {
        (
            visuals.widgets.inactive.weak_bg_fill,
            border,
            visuals.text_color(),
        )
    };
    let radius = CornerRadius::same(ui_theme::RADIUS_MD);
    ui.painter().rect_filled(rect, radius, fill);
    if stroke != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, stroke),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2.0_f32, accent),
            StrokeKind::Inside,
        );
    }
    let content_width = icon_width + gap + text_width;
    let start_x = rect.center().x - content_width / 2.0;
    if let Some(icon) = icon {
        ui.painter().text(
            egui::pos2(start_x + icon_size / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon.glyph(),
            icon.font(icon_size),
            content,
        );
    }
    ui.painter().text(
        egui::pos2(start_x + icon_width + gap, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        content,
    );
    let response = if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    };
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A small rounded count/status pill.
pub fn badge(ui: &mut Ui, text: &str) -> Response {
    let visuals = ui.style().visuals.clone();
    let font = FontId::proportional(11.5);
    let text_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), visuals.text_color())
            .size()
            .x
    });
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2((text_width + 14.0).max(24.0), 21.0),
        Sense::hover(),
    );
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(10),
        visuals.widgets.inactive.weak_bg_fill,
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        visuals.weak_text_color(),
    );
    response
}

/// Consistent page heading with a muted subtitle and right-aligned actions.
/// Actions are added in a right-to-left layout, so add the primary action first.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    let visuals = ui.style().visuals.clone();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .size(ui_theme::PAGE_TITLE_SIZE)
                    .strong()
                    .color(visuals.text_color()),
            );
            if !subtitle.is_empty() {
                ui.add_space(1.0);
                ui.label(
                    RichText::new(subtitle)
                        .size(ui_theme::CAPTION_SIZE)
                        .color(visuals.weak_text_color()),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = ui_theme::SPACE_2;
            actions(ui);
        });
    });
}

/// A slim rounded surface for filters, navigation and secondary toolbars.
pub fn command_bar(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let visuals = ui.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::card_fill(&visuals))
        .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_LG))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(ui_theme::SPACE_2, 6.0);
                add(ui);
            });
        });
}

/// A rounded content card with the shared surface and border colours.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let visuals = ui.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::card_fill(&visuals))
        .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_LG))
        .inner_margin(Margin::same(14))
        .show(ui, add)
}

/// A card title row with an optional count badge and right-aligned actions.
/// Long titles are truncated so they never collide with the actions.
pub fn section_header_with(ui: &mut Ui, title: &str, meta: &str, actions: impl FnOnce(&mut Ui)) {
    let visuals = ui.style().visuals.clone();
    let full_width = ui.available_width();
    let row_height = ui_theme::CONTROL_HEIGHT;
    let top_left = ui.cursor().min;
    let row_rect = egui::Rect::from_min_size(top_left, egui::vec2(full_width, row_height));

    // Lay out the actions first so we know how much room is left for the title.
    let action_width = {
        let mut actions_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("section-header-actions")
                .max_rect(row_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        actions_ui.spacing_mut().item_spacing.x = ui_theme::SPACE_1;
        actions(&mut actions_ui);
        actions_ui.min_rect().width()
    };

    let title_font = FontId::proportional(ui_theme::SECTION_TITLE_SIZE);
    let title_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(title.to_owned(), title_font, visuals.text_color())
            .size()
            .x
    });
    let meta_reserve = if meta.is_empty() {
        0.0
    } else {
        let meta_font = FontId::proportional(11.5);
        let text_width = ui.fonts(|fonts| {
            fonts
                .layout_no_wrap(meta.to_owned(), meta_font, visuals.text_color())
                .size()
                .x
        });
        2.0 + (text_width + 14.0).max(24.0)
    };
    let gap = if action_width > 0.0 {
        ui_theme::SPACE_2
    } else {
        0.0
    };
    let left_width = (full_width - action_width - gap).max(0.0);
    let title_cell = title_width.min((left_width - meta_reserve).max(0.0));

    if title_cell > 0.5 {
        let title_rect = egui::Rect::from_min_size(top_left, egui::vec2(title_cell, row_height));
        let mut title_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("section-header-title")
                .max_rect(title_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let response = title_ui.add(
            egui::Label::new(
                RichText::new(title)
                    .size(ui_theme::SECTION_TITLE_SIZE)
                    .strong()
                    .color(visuals.text_color()),
            )
            .truncate(),
        );
        if title_width > title_cell + 0.5 {
            response.on_hover_text(title);
        }
    }
    if !meta.is_empty() && left_width >= title_cell + meta_reserve {
        let meta_left = top_left.x + title_cell + 2.0;
        let meta_rect = egui::Rect::from_min_size(
            egui::pos2(meta_left, top_left.y),
            egui::vec2(left_width - title_cell - 2.0, row_height),
        );
        let mut meta_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("section-header-meta")
                .max_rect(meta_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        badge(&mut meta_ui, meta);
    }

    ui.advance_cursor_after_rect(row_rect);
}

/// A card title row without actions.
pub fn section_header(ui: &mut Ui, title: &str, meta: &str) {
    section_header_with(ui, title, meta, |_| {});
}

/// Friendly empty-state message used inside cards and pages.
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, hint: &str) {
    let visuals = ui.style().visuals.clone();
    ui.add_space(ui_theme::SPACE_5);
    ui.vertical_centered(|ui| {
        ui.label(icon.rich(26.0).color(visuals.weak_text_color()));
        ui.add_space(6.0);
        ui.label(
            RichText::new(title)
                .size(15.0)
                .strong()
                .color(visuals.text_color()),
        );
        if !hint.is_empty() {
            ui.add_space(2.0);
            ui.label(
                RichText::new(hint)
                    .size(12.5)
                    .color(visuals.weak_text_color()),
            );
        }
    });
    ui.add_space(ui_theme::SPACE_5);
}

/// A nested surface used inside cards and dialogs for lists, editors and previews.
pub fn inset<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let visuals = ui.style().visuals.clone();
    Frame::new()
        .fill(visuals.faint_bg_color)
        .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_LG))
        .inner_margin(Margin::same(12))
        .show(ui, add)
}

/// Semantic tone for inline notices and banners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Warning,
    Error,
    Success,
}

/// An inline rounded notice/banner with semantic colours.
pub fn notice(ui: &mut Ui, kind: NoticeKind, message: &str) -> Response {
    let visuals = ui.style().visuals.clone();
    let fg = match kind {
        NoticeKind::Info => ui_theme::accent(&visuals),
        NoticeKind::Warning => visuals.warn_fg_color,
        NoticeKind::Error => ui_theme::danger(&visuals),
        NoticeKind::Success => ui_theme::success(&visuals),
    };
    let fill_alpha = if kind == NoticeKind::Warning {
        0.08
    } else {
        0.10
    };
    let text_color = if kind == NoticeKind::Warning {
        visuals.text_color()
    } else {
        fg
    };
    Frame::new()
        .fill(fg.gamma_multiply(fill_alpha))
        .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_LG))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(message)
                    .size(ui_theme::CAPTION_SIZE)
                    .color(text_color),
            )
        })
        .inner
}

/// A compact `⋯` button that opens a menu of secondary actions.
pub fn overflow_menu(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let button = Button::new(icons::MORE.rich(16.0))
        .frame(false)
        .min_size(egui::vec2(30.0, 30.0));
    let response = egui::menu::menu_custom_button(ui, button, |ui| {
        ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.set_min_width(230.0);
        add(ui);
    });
    response.response.on_hover_text("Більше дій");
}

/// A selectable row used by lists in cards (announcements, media, schedule).
/// Clicks anywhere on the row select it; trailing actions keep their own clicks.
pub fn list_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    icon: Option<Icon>,
    title: &str,
    subtitle: &str,
    selected: bool,
    trailing: impl FnOnce(&mut Ui),
) -> Response {
    let visuals = ui.style().visuals.clone();
    let accent = ui_theme::accent(&visuals);
    let full_width = ui.available_width();
    let height = if subtitle.is_empty() { 36.0 } else { 46.0 };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(full_width, height), Sense::hover());
    let id = ui.make_persistent_id(id_salt);
    let response = ui.interact(rect, id, Sense::click());
    let fill = if selected {
        ui_theme::sidebar_selected(&visuals)
    } else if response.hovered() {
        ui_theme::sidebar_hover(&visuals)
    } else {
        Color32::TRANSPARENT
    };
    let radius = CornerRadius::same(ui_theme::RADIUS_MD);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, radius, fill);
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + 7.0),
                egui::vec2(3.0, rect.height() - 14.0),
            ),
            CornerRadius::same(2),
            accent,
        );
    }
    let inner = rect.shrink2(egui::vec2(10.0, 4.0));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            // Row labels must not steal clicks or text selection from the row itself.
            ui.style_mut().interaction.selectable_labels = false;
            if let Some(icon) = icon {
                let color = if selected {
                    accent
                } else {
                    visuals.weak_text_color()
                };
                let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), Sense::hover());
                ui.painter().text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    icon.glyph(),
                    icon.font(15.0),
                    color,
                );
                ui.add_space(4.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(if subtitle.is_empty() { 0.0 } else { 4.0 });
                ui.label(
                    RichText::new(title)
                        .size(ui_theme::BODY_SIZE)
                        .color(visuals.text_color()),
                );
                if !subtitle.is_empty() {
                    ui.label(
                        RichText::new(subtitle)
                            .size(ui_theme::CAPTION_SIZE)
                            .color(visuals.weak_text_color()),
                    );
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                trailing(ui);
            });
        },
    );
    if response.hovered() {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A search input with a leading icon and an inline clear button.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let visuals = ui.style().visuals.clone();
    let outer = Frame::new()
        .fill(visuals.extreme_bg_color)
        .stroke(Stroke::new(
            1.0_f32,
            visuals.widgets.inactive.bg_stroke.color,
        ))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_MD))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icons::SEARCH.rich(14.0).color(visuals.weak_text_color()));
                let edit_width = (width - 60.0).max(80.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(text)
                        .frame(false)
                        .hint_text(hint)
                        .desired_width(edit_width),
                );
                if !text.is_empty()
                    && ui
                        .add(
                            Button::new(icons::CLOSE.rich(11.0).color(visuals.weak_text_color()))
                                .frame(false),
                        )
                        .on_hover_text("Очистити")
                        .clicked()
                {
                    text.clear();
                }
                edit
            })
            .inner
        });
    outer.inner
}

/// Rounded dialog header. Returns `true` when the close button was clicked.
pub fn dialog_header(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) -> bool {
    let visuals = ui.style().visuals.clone();
    let accent = ui_theme::accent(&visuals);
    let on_accent = ui_theme::on_accent(&visuals);
    let mut close = false;

    Frame::new()
        .fill(ui_theme::chrome_fill(&visuals))
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (mark, _) =
                    ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(mark, egui::CornerRadius::same(10), accent);
                ui.painter().text(
                    mark.center(),
                    egui::Align2::CENTER_CENTER,
                    icon.glyph(),
                    icon.font(18.0),
                    on_accent,
                );
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(18.0).strong());
                    if !subtitle.is_empty() {
                        ui.label(
                            RichText::new(subtitle)
                                .size(ui_theme::CAPTION_SIZE)
                                .color(visuals.weak_text_color()),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_action(ui, icons::CLOSE, "Закрити", false, true).clicked() {
                        close = true;
                    }
                });
            });
        });
    close
}

/// A standard dialog footer with right-aligned actions.
/// Actions are added in a right-to-left layout, so add the primary action first.
pub fn dialog_footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    dialog_footer_split(ui, |_| {}, add);
}

/// A dialog footer with a left-hand area (hints, secondary links) and
/// right-aligned actions.
pub fn dialog_footer_split(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let visuals = ui.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::chrome_fill(&visuals))
        .inner_margin(egui::Margin::symmetric(18, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                left(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = ui_theme::SPACE_2;
                    right(ui);
                });
            });
        });
}

/// A flat 30 px icon button for the application header.
pub fn header_icon_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    badge: Option<egui::Color32>,
) -> egui::Response {
    let response = icon_action(ui, icon, tooltip, active, true);
    if let Some(color) = badge {
        if response.rect.is_positive() {
            ui.painter().circle_filled(
                egui::pos2(response.rect.right() - 6.0, response.rect.top() + 6.0),
                3.0,
                color,
            );
        }
    }
    response
}

/// The phone-remote status chip in the application header.
pub fn remote_chip(ui: &mut Ui, running: bool, clients: usize, tooltip: &str) -> egui::Response {
    let visuals = ui.style().visuals.clone();
    let label = if clients > 0 {
        format!("Пульт · {clients}")
    } else {
        "Пульт".to_owned()
    };
    let font = FontId::proportional(13.0);
    let text_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.clone(), font.clone(), visuals.text_color())
            .size()
            .x
    });
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(54.0 + text_width, 30.0), egui::Sense::click());
    let fill = if response.hovered() {
        ui_theme::sidebar_hover(&visuals)
    } else {
        ui_theme::card_fill(&visuals)
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(15), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(15),
        egui::Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)),
        egui::StrokeKind::Inside,
    );

    let dot = if running {
        egui::Color32::from_rgb(16, 185, 129)
    } else {
        visuals.weak_text_color()
    };
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 13.0, rect.center().y), 3.5, dot);
    let foreground = if running {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        egui::pos2(rect.left() + 27.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        icons::PHONE.glyph(),
        icons::PHONE.font(14.0),
        foreground,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &label,
        font,
        foreground,
    );
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A Fluent-style content tab with an icon and an accent underline.
pub fn tab_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    visuals: &egui::Visuals,
    accent: egui::Color32,
) -> egui::Response {
    let font = FontId::proportional(13.0);
    let text_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), visuals.text_color())
            .size()
            .x
    });
    let padding = 10.0;
    let icon_size = 15.0;
    let gap = 7.0;
    let width = padding * 2.0 + icon_size + gap + text_width;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::click());
    let hovered = response.hovered();

    if hovered {
        let hover_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 1.0, rect.top() + 5.0),
            egui::pos2(rect.right() - 1.0, rect.bottom() - 3.0),
        );
        ui.painter().rect_filled(
            hover_rect,
            egui::CornerRadius::same(6),
            ui_theme::sidebar_hover(visuals),
        );
    }
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + padding, rect.bottom() - 2.0),
            egui::vec2(rect.width() - padding * 2.0, 2.0),
        );
        ui.painter()
            .rect_filled(bar, egui::CornerRadius::same(1), accent);
    }

    let icon_color = if selected {
        accent
    } else if hovered {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        egui::pos2(rect.left() + padding, rect.center().y - 1.0),
        egui::Align2::LEFT_CENTER,
        icon.glyph(),
        icon.font(icon_size),
        icon_color,
    );
    let label_color = if selected || hovered {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        egui::pos2(
            rect.left() + padding + icon_size + gap,
            rect.center().y - 1.0,
        ),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        label_color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Monitor rectangles `(x, y, width, height)` ordered as Windows reports them.
#[cfg(windows)]
pub fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };

    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> windows_sys::Win32::Foundation::BOOL {
        let list = &mut *(data as *mut Vec<(i32, i32, i32, i32)>);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            list.push((r.left, r.top, r.right - r.left, r.bottom - r.top));
        }
        TRUE
    }

    let mut list = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(callback),
            &mut list as *mut _ as LPARAM,
        );
    }
    list
}

#[cfg(not(windows))]
pub fn monitor_rects() -> Vec<(i32, i32, i32, i32)> {
    Vec::new()
}

/// Open a file or URL with the operating system default application.
#[cfg(windows)]
pub fn open_external(path: &str) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let operation: Vec<u16> = "open\0".encode_utf16().collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(not(windows))]
pub fn open_external(path: &str) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Show a short single-line version of a multi-line text.
pub fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Apply the Windows 11 rounded corners and dark title bar to a window.
#[cfg(windows)]
pub fn apply_window_chrome(window: &impl raw_window_handle::HasWindowHandle, dark: bool) {
    use raw_window_handle::RawWindowHandle;
    use std::ffi::c_void;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };

    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as *mut c_void;
    let dark_flag: i32 = if dark { 1 } else { 0 };
    let corner: i32 = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_flag as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_window_chrome(_window: &impl raw_window_handle::HasWindowHandle, _dark: bool) {}
