//! Small UI helpers and platform integration.

use crate::ui_theme;
use eframe::egui::{self, Button, ComboBox, DragValue, FontId, Frame, RichText, Ui};
use rp_core::{FontSpec, RgbColor};

/// Colour picker bound to an [`RgbColor`].
pub fn color_edit(ui: &mut Ui, label: &str, color: &mut RgbColor) {
    ui.label(label);
    let mut rgb = [color.r, color.g, color.b];
    if ui.color_edit_button_srgb(&mut rgb).changed() {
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
