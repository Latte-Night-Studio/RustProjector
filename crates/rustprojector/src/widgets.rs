//! Small UI helpers and platform integration.

use crate::icons::{self, Icon};
use crate::ui_theme;
use eframe::egui::{self, Button, ComboBox, DragValue, FontId, Frame, RichText, Ui};
use rp_core::{FontSpec, RgbColor};

/// Colour picker bound to an [`RgbColor`].
pub fn color_edit(ui: &mut Ui, label: &str, color: &mut RgbColor) {
    ui.label(label);
    let mut rgb = [color.r, color.g, color.b];
    let response = ui.color_edit_button_srgb(&mut rgb);
    // A white swatch is otherwise invisible on the light card background.
    ui.painter().rect_stroke(
        response.rect,
        egui::CornerRadius::same(2),
        egui::Stroke::new(1.0_f32, ui_theme::card_stroke(&ui.style().visuals)),
        egui::StrokeKind::Inside,
    );
    if response.changed() {
        *color = RgbColor::new(rgb[0], rgb[1], rgb[2]);
    }
}

/// Font family + point size editor.
pub fn font_edit(ui: &mut Ui, label: &str, font: &mut FontSpec) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::TextEdit::singleline(&mut font.family)
                .desired_width(120.0)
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
    ui.horizontal(|ui| {
        if ui.button("Вибрати фон...").clicked() {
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
        if ui.button("Очистити").clicked() {
            *bytes = None;
            name.clear();
        }
        ui.label(if name.is_empty() {
            "без зображення".to_string()
        } else {
            name.clone()
        });
    });
}

/// Rounded card used by modal dialogs.
pub fn dialog_frame(ctx: &egui::Context) -> Frame {
    let visuals = ctx.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::card_fill(&visuals))
        .stroke(egui::Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(egui::CornerRadius::same(14))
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

/// Filled accent button used for the primary action in a dialog.
pub fn accent_button(text: impl Into<String>, visuals: &egui::Visuals) -> Button<'static> {
    let accent = if visuals.dark_mode {
        ui_theme::ACCENT_DARK
    } else {
        ui_theme::ACCENT
    };
    Button::new(RichText::new(text).color(ui_theme::on_accent(visuals)))
        .fill(accent)
        .stroke(egui::Stroke::NONE)
        .corner_radius(7)
}

/// Rounded dialog header. Returns `true` when the close button was clicked.
pub fn dialog_header(ui: &mut Ui, icon: &str, title: &str, subtitle: &str) -> bool {
    let visuals = ui.style().visuals.clone();
    let accent = if visuals.dark_mode {
        ui_theme::ACCENT_DARK
    } else {
        ui_theme::ACCENT
    };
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
                    icon,
                    FontId::proportional(19.0),
                    on_accent,
                );
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(18.0).strong());
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).size(12.0).weak());
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(Button::new(RichText::new("✕").size(15.0)).frame(false))
                        .on_hover_text("Закрити")
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });
    close
}

/// A standard dialog footer row with a top divider.
pub fn dialog_footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let visuals = ui.style().visuals.clone();
    Frame::new()
        .fill(ui_theme::chrome_fill(&visuals))
        .inner_margin(egui::Margin::symmetric(18, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| add(ui));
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
    let visuals = ui.style().visuals.clone();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    if active {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(6),
            ui_theme::sidebar_selected(&visuals),
        );
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(6),
            ui_theme::sidebar_hover(&visuals),
        );
    }
    let color = if active {
        ui_theme::accent(&visuals)
    } else if response.hovered() {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon.glyph(),
        icon.font(16.0),
        color,
    );
    if let Some(color) = badge {
        ui.painter()
            .circle_filled(egui::pos2(rect.right() - 6.0, rect.top() + 6.0), 3.0, color);
    }
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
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
