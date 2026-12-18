//! RustProjector — a church projection application for Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod announcements_ui;
mod app;
mod bible_catalog;
mod bible_ui;
mod icons;
mod media_ui;
mod presentation_import;
mod project;
mod remote;
mod remote_ui;
mod schedule_ui;
mod settings_ui;
mod slideshows_ui;
mod songs_ui;
mod themes_ui;
mod ui_theme;
mod updater;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    updater::migrate_legacy_executable();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("RustProjector")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([960.0, 600.0])
        .with_app_id("rustprojector");
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "RustProjector",
        options,
        Box::new(|cc| {
            let app =
                app::App::new(cc).map_err(|err| -> Box<dyn std::error::Error + Send + Sync> {
                    Box::new(std::io::Error::other(format!(
                        "Не вдалося відкрити базу даних RustProjector: {err}"
                    )))
                })?;
            Ok(Box::new(app))
        }),
    )
}

fn load_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/icon.png"
    ));
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(egui::IconData {
        rgba: image.as_raw().clone(),
        width: image.width(),
        height: image.height(),
    })
}
