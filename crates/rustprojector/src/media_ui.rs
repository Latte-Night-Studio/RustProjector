//! Media library: images and videos used during a service.

use crate::app::App;
use crate::icons;
use crate::project::Projected;
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, RichText};
use rp_core::media::{is_image_path, is_video_path};
use rp_core::{MediaItem, ScheduleItem};

impl App {
    pub fn media_tab(&mut self, ui: &mut egui::Ui) {
        let count = self.media.len();
        let selected_item = self.media.get(self.selected_media).cloned();
        let can_project = selected_item.as_ref().is_some_and(MediaItem::exists);
        let has_selection = selected_item.is_some();
        let count_text = if count == 1 {
            "1 медіафайл".to_string()
        } else {
            format!("{count} медіафайлів")
        };
        let subtitle = match &selected_item {
            Some(item) => format!("{count_text} · вибрано: {}", item.short_path),
            None => format!("{count_text} · виберіть файл, щоб переглянути його дані"),
        };

        widgets::page_header(ui, "Медіа", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                "Проєктувати",
                ButtonKind::Primary,
                can_project,
            )
            .on_disabled_hover_text(if has_selection {
                "Файл відсутній на диску"
            } else {
                "Виберіть медіафайл у бібліотеці"
            })
            .on_hover_text("Проєктувати вибраний медіафайл")
            .clicked()
            {
                if let Some(item) = selected_item.as_ref() {
                    self.project_media(item);
                }
            }
            if widgets::icon_button_enabled(
                ui,
                icons::CALENDAR,
                "До розкладу",
                ButtonKind::Secondary,
                has_selection,
            )
            .on_disabled_hover_text("Виберіть медіафайл, щоб додати його до розкладу")
            .clicked()
            {
                if let Some(item) = selected_item.clone() {
                    self.schedule.push(ScheduleItem::from_media(item));
                    self.selected_schedule = self.schedule.len().saturating_sub(1);
                    self.set_status("Медіа додано до розкладу");
                }
            }
            if widgets::icon_button(ui, icons::ADD, "Додати файли…", ButtonKind::Secondary)
                .on_hover_text("Додати зображення або відео до бібліотеки")
                .clicked()
            {
                if let Some(paths) = rfd::FileDialog::new()
                    .add_filter(
                        "Медіа",
                        &[
                            "mp4", "m4v", "avi", "mkv", "wmv", "mov", "mpg", "mpeg", "webm", "flv",
                            "ts", "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff",
                        ],
                    )
                    .pick_files()
                {
                    for path in paths {
                        let text = path.to_string_lossy().to_string();
                        if let Err(err) = MediaItem::add(&self.db, &text) {
                            self.set_error("Не вдалося додати медіа", err);
                        }
                    }
                    self.reload_media();
                    self.set_status("Медіафайли додано");
                }
            }
            if widgets::icon_action(ui, icons::REFRESH, "Оновити бібліотеку", false, true).clicked()
            {
                self.reload_media();
                self.set_status("Бібліотеку медіа оновлено");
            }
        });

        ui.add_space(ui_theme::SPACE_3);

        ui.columns(2, |columns| {
            columns[0].set_width(340.0);
            widgets::card(&mut columns[0], |ui| {
                ui.set_min_height(ui.available_height());
                widgets::section_header(ui, "Бібліотека", &count.to_string());
                ui.add_space(ui_theme::SPACE_2);
                let mut selected = self.selected_media;
                egui::ScrollArea::vertical()
                    .id_salt("media-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.media.is_empty() {
                            widgets::empty_state(
                                ui,
                                icons::PHOTO,
                                "Медіа ще немає",
                                "Натисніть «Додати файли…», щоб поповнити бібліотеку зображень і відео.",
                            );
                        }
                        for (index, item) in self.media.iter().enumerate() {
                            let video = is_video_path(&item.long_path);
                            let kind = if video { "Відео" } else { "Зображення" };
                            let subtitle = if item.exists() {
                                kind.to_string()
                            } else {
                                format!("{kind} · файл відсутній")
                            };
                            let icon = if video { icons::VIDEO } else { icons::PHOTO };
                            if widgets::list_row(
                                ui,
                                ("media-row", index),
                                Some(icon),
                                &item.short_path,
                                &subtitle,
                                index == selected,
                                |_| {},
                            )
                            .clicked()
                            {
                                selected = index;
                            }
                        }
                    });
                self.selected_media = selected;
            });

            widgets::card(&mut columns[1], |ui| {
                ui.set_min_height(ui.available_height());
                let Some(item) = self.media.get(self.selected_media).cloned() else {
                    widgets::empty_state(
                        ui,
                        icons::PHOTO,
                        "Медіафайл не вибрано",
                        "Виберіть файл зі списку ліворуч, щоб переглянути його дані.",
                    );
                    return;
                };
                let video = is_video_path(&item.long_path);
                let kind = if video {
                    "Відео"
                } else if is_image_path(&item.long_path) {
                    "Зображення"
                } else {
                    "Невідомий тип"
                };
                widgets::section_header_with(
                    ui,
                    &item.short_path,
                    if item.exists() {
                        "Доступний"
                    } else {
                        "Відсутній"
                    },
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::LINK,
                            "Відкрити у плеєрі",
                            ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            if item.exists() {
                                widgets::open_external(&item.long_path);
                            } else {
                                self.set_error("Не вдалося відкрити медіа", "файл не існує");
                            }
                        }
                        if widgets::icon_button(
                            ui,
                            icons::DELETE,
                            "Видалити",
                            ButtonKind::Danger,
                        )
                        .on_hover_text("Видалити з бібліотеки (файл на диску залишиться)")
                        .clicked()
                        {
                            match MediaItem::delete_path(&self.db, &item.long_path) {
                                Ok(()) => {
                                    self.reload_media();
                                    self.set_status("Медіа видалено з бібліотеки");
                                }
                                Err(err) => self.set_error("Не вдалося видалити медіа", err),
                            }
                        }
                    },
                );
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("media-detail-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.label(
                    RichText::new(&item.long_path)
                        .size(ui_theme::CAPTION_SIZE)
                        .weak(),
                );
                ui.add_space(ui_theme::SPACE_2);
                ui.horizontal_wrapped(|ui| {
                    widgets::badge(ui, kind);
                    if !self.media.is_empty() {
                        widgets::badge(
                            ui,
                            &format!("Позиція {} з {}", self.selected_media + 1, self.media.len()),
                        );
                    }
                });
                ui.add_space(ui_theme::SPACE_2);
                ui.separator();
                ui.add_space(ui_theme::SPACE_2);

                if is_image_path(&item.long_path) {
                    if !item.exists() {
                        widgets::empty_state(
                            ui,
                            icons::PHOTO,
                            "Файл відсутній",
                            "Зображення не знайдено на диску.",
                        );
                    } else if let Ok(bytes) = std::fs::read(&item.long_path) {
                        if let Some(texture) =
                            self.images.texture(ui.ctx(), "media-preview", &bytes)
                        {
                            let size = texture.size_vec2();
                            let scale = (ui.available_width() / size.x)
                                .min((ui.available_height() - 12.0).max(40.0) / size.y)
                                .max(0.01);
                            ui.add_space(4.0);
                            ui.image((texture.id(), size * scale));
                        } else {
                            widgets::empty_state(
                                ui,
                                icons::PHOTO,
                                "Попередній перегляд недоступний",
                                "Не вдалося декодувати зображення.",
                            );
                        }
                    }
                } else {
                    widgets::empty_state(
                        ui,
                        icons::VIDEO,
                        "Відео",
                        "Відеофайли відтворюються у стандартному медіаплеєрі системи під час проєкції.",
                    );
                }
                    });
            });
        });
    }

    pub fn project_media(&mut self, item: &MediaItem) {
        if !item.exists() {
            self.set_error("Не вдалося спроєктувати медіа", "файл не існує");
            return;
        }
        let slide = if is_video_path(&item.long_path) {
            Projected::Video {
                path: item.long_path.clone(),
                label: item.short_path.clone(),
            }
        } else if is_image_path(&item.long_path) {
            match std::fs::read(&item.long_path) {
                Ok(bytes) => Projected::Image {
                    bytes,
                    label: item.short_path.clone(),
                },
                Err(err) => {
                    self.set_error("Не вдалося прочитати зображення", err);
                    return;
                }
            }
        } else {
            self.set_error("Не вдалося спроєктувати медіа", "непідтримуваний тип файлу");
            return;
        };
        self.start_presentation(format!("Медіа — {}", item.short_path), vec![slide], 0);
    }
}
