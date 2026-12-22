//! Announcements.

use crate::app::App;
use crate::icons;
use crate::project::{Projected, TextSlide, TextStyle};
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, RichText};
use rp_core::{AnnounceSlide, Announcement, ScheduleItem};

impl App {
    pub fn announcements_tab(&mut self, ui: &mut egui::Ui) {
        let count = self.announcements.len();
        let has_selection = self.announcement_editor.is_some();
        let count_text = if count == 1 {
            "1 оголошення".to_string()
        } else {
            format!("{count} оголошень")
        };
        let subtitle = if has_selection {
            format!("{count_text} · вибране готове до проєкції")
        } else {
            format!("{count_text} · виберіть оголошення зі списку або створіть нове")
        };

        widgets::page_header(ui, "Оголошення", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                "Проєктувати",
                ButtonKind::Primary,
                has_selection,
            )
            .on_disabled_hover_text("Виберіть оголошення, щоб проєктувати його")
            .on_hover_text("Проєктувати оголошення з першого слайда")
            .clicked()
            {
                self.project_announcement_at(0);
            }
            if widgets::icon_button_enabled(
                ui,
                icons::CALENDAR,
                "До розкладу",
                ButtonKind::Secondary,
                has_selection,
            )
            .on_disabled_hover_text("Виберіть оголошення, щоб додати його до розкладу")
            .clicked()
            {
                if let Some(announcement) = self.announcement_editor.clone() {
                    self.schedule
                        .push(ScheduleItem::from_announcement(announcement));
                    self.selected_schedule = self.schedule.len().saturating_sub(1);
                    self.set_status("Оголошення додано до розкладу");
                }
            }
            if widgets::icon_button(ui, icons::ADD, "Нове", ButtonKind::Secondary)
                .on_hover_text("Створити нове оголошення")
                .clicked()
            {
                self.announcement_editor = Some(Announcement::new(0));
            }
        });

        ui.add_space(ui_theme::SPACE_3);

        let mut save = false;
        let mut delete = false;
        let mut project_slide: Option<(Announcement, usize)> = None;

        ui.columns(2, |columns| {
            columns[0].set_width(300.0);
            widgets::card(&mut columns[0], |ui| {
                ui.set_min_height(ui.available_height());
                widgets::section_header(ui, "Усі оголошення", &count.to_string());
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("announcements-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.announcements.is_empty() {
                            widgets::empty_state(
                                ui,
                                icons::MEGAPHONE,
                                "Оголошень ще немає",
                                "Натисніть «Нове», щоб створити перше оголошення.",
                            );
                        }
                        for announcement in &self.announcements {
                            let selected = self
                                .announcement_editor
                                .as_ref()
                                .is_some_and(|a| a.id == announcement.id);
                            let title = if announcement.title.trim().is_empty() {
                                "(без назви)"
                            } else {
                                announcement.title.trim()
                            };
                            let subtitle = if announcement.use_private_settings {
                                "Власні налаштування"
                            } else {
                                "Налаштування теми"
                            };
                            if widgets::list_row(
                                ui,
                                ("announcement-row", announcement.id),
                                Some(icons::MEGAPHONE),
                                title,
                                subtitle,
                                selected,
                                |_| {},
                            )
                            .clicked()
                            {
                                self.announcement_editor = Some(announcement.clone());
                            }
                        }
                    });
            });

            widgets::card(&mut columns[1], |ui| {
                ui.set_min_height(ui.available_height());
                let Some(editor) = self.announcement_editor.as_mut() else {
                    widgets::empty_state(
                        ui,
                        icons::MEGAPHONE,
                        "Оголошення не вибрано",
                        "Виберіть оголошення зі списку ліворуч або створіть нове.",
                    );
                    return;
                };
                let slide_count = editor.announce_list().len();
                widgets::section_header_with(
                    ui,
                    "Редактор оголошення",
                    &format!("{slide_count} слайдів"),
                    |ui| {
                        if widgets::icon_action(
                            ui,
                            icons::DELETE,
                            "Видалити оголошення",
                            false,
                            true,
                        )
                        .clicked()
                        {
                            delete = true;
                        }
                        if widgets::icon_button(ui, icons::SAVE, "Зберегти", ButtonKind::Secondary)
                            .clicked()
                        {
                            save = true;
                        }
                    },
                );
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("announcement-editor-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Назва")
                                .size(ui_theme::CAPTION_SIZE)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.title)
                                .desired_width(f32::INFINITY)
                                .hint_text("Показується у списку оголошень"),
                        );
                        ui.add_space(ui_theme::SPACE_2);
                        ui.label(
                            RichText::new("Текст")
                                .size(ui_theme::CAPTION_SIZE)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.label(
                    RichText::new(
                        "Новий слайд починайте з «Оголошення», «Слайд», «Announce», «Slide»…",
                    )
                    .size(ui_theme::CAPTION_SIZE)
                    .weak(),
                );
                        ui.add_space(2.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut editor.text)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY)
                                .code_editor(),
                        );

                        ui.add_space(ui_theme::SPACE_2);
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut editor.use_auto_next, "Автоматично наступний слайд");
                            ui.checkbox(&mut editor.loop_slides, "Повторювати слайди");
                            ui.add(
                                egui::DragValue::new(&mut editor.slide_timer)
                                    .range(1..=600)
                                    .suffix(" с"),
                            );
                        });

                        ui.add_space(ui_theme::SPACE_2);
                        ui.separator();
                        ui.add_space(ui_theme::SPACE_1);
                        ui.checkbox(
                            &mut editor.use_private_settings,
                            "Використовувати особисті налаштування для цього оголошення",
                        );
                        if editor.use_private_settings {
                            ui.add_space(ui_theme::SPACE_1);
                            widgets::font_edit(ui, "Шрифт", &mut editor.font);
                            widgets::color_edit(ui, "Колір тексту", &mut editor.color);
                            widgets::alignment_edit(
                                ui,
                                "Горизонтально",
                                &mut editor.alignment_h,
                                false,
                            );
                            widgets::alignment_edit(
                                ui,
                                "Вертикально",
                                &mut editor.alignment_v,
                                true,
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(&mut editor.use_background, "Фонове зображення");
                                if widgets::button(ui, "Вибрати…", ButtonKind::Secondary).clicked()
                                {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter(
                                            "Зображення",
                                            &[
                                                "jpg", "jpeg", "png", "bmp", "gif", "webp", "tif",
                                                "tiff",
                                            ],
                                        )
                                        .pick_file()
                                    {
                                        editor.background_path = path.to_string_lossy().to_string();
                                    }
                                }
                                ui.label(
                                    RichText::new(if editor.background_path.is_empty() {
                                        "файл не вибрано".to_string()
                                    } else {
                                        editor.background_path.clone()
                                    })
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                            });
                        }

                        ui.add_space(ui_theme::SPACE_2);
                        ui.separator();
                        ui.add_space(ui_theme::SPACE_2);
                        widgets::section_header(ui, "Слайди", &slide_count.to_string());
                        ui.add_space(ui_theme::SPACE_1);
                        let list = editor.announce_list();
                        if list.is_empty() {
                            ui.label(
                                RichText::new("Текст оголошення порожній.")
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                            );
                        }
                        for (index, slide) in list.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if widgets::icon_action(
                                    ui,
                                    icons::PLAY,
                                    "Проєктувати слайд",
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    project_slide = Some((editor.clone(), index));
                                }
                                widgets::badge(ui, &(index + 1).to_string());
                                ui.label(
                                    RichText::new(widgets::one_line(slide))
                                        .font(egui::FontId::proportional(ui_theme::BODY_SIZE)),
                                );
                            });
                        }
                    });
            });
        });

        if save {
            self.save_announcement_editor();
        }
        if delete {
            self.delete_announcement();
        }
        if let Some((announcement, index)) = project_slide {
            self.project_announcement(&announcement, index);
        }
    }

    pub fn save_announcement_editor(&mut self) {
        let Some(mut announcement) = self.announcement_editor.take() else {
            return;
        };
        match announcement.save(&self.db) {
            Ok(()) => {
                self.reload_announcements();
                self.announcement_editor = Some(announcement);
                self.set_status("Оголошення збережено");
            }
            Err(err) => {
                self.set_error("Не вдалося зберегти оголошення", err);
                self.announcement_editor = Some(announcement);
            }
        }
    }

    pub fn delete_announcement(&mut self) {
        let Some(announcement) = self.announcement_editor.as_ref() else {
            return;
        };
        if announcement.id <= 0 {
            self.announcement_editor = None;
            return;
        }
        match Announcement::delete(&self.db, announcement.id) {
            Ok(()) => {
                self.reload_announcements();
                self.announcement_editor = self.announcements.first().cloned();
                self.set_status("Оголошення видалено");
            }
            Err(err) => self.set_error("Не вдалося видалити оголошення", err),
        }
    }

    pub fn project_announcement_at(&mut self, index: usize) {
        if let Some(announcement) = self.announcement_editor.clone() {
            self.project_announcement(&announcement, index);
        } else {
            self.set_error("Нічого проєктувати", "оголошення не вибрано");
        }
    }

    pub fn project_announcement(&mut self, announcement: &Announcement, index: usize) {
        let list = announcement.announce_list();
        if list.is_empty() {
            self.set_error("Нічого проєктувати", "текст оголошення порожній");
            return;
        }

        let sets = &self.theme.announce;
        let mut style = TextStyle {
            font: sets.text_font.clone(),
            color: sets.text_color,
            align_h: sets.text_alignment_h,
            align_v: sets.text_alignment_v,
            screen_use: 100,
            screen_position: 1,
            shadow: sets.use_shadow,
            caption_font: sets.text_font.clone(),
            caption_color: sets.text_color,
            caption_align_h: sets.text_alignment_h,
            caption_at_top: true,
            info_font: sets.text_font.clone(),
            info_color: sets.text_color,
            info_at_top: true,
            ending_font: sets.text_font.clone(),
            ending_color: sets.text_color,
            ending_at_top: false,
            background: if sets.use_background {
                sets.background.clone()
            } else {
                None
            },
        };

        if announcement.use_private_settings {
            style.font = announcement.font.clone();
            style.color = announcement.color;
            style.align_h = announcement.alignment_h;
            style.align_v = announcement.alignment_v;
            if announcement.use_background {
                if let Ok(bytes) = std::fs::read(&announcement.background_path) {
                    style.background = Some(bytes);
                }
            }
        }

        let slides: Vec<Projected> = (0..list.len())
            .map(|index| {
                let slide: AnnounceSlide = announcement.announce_slide(index);
                Projected::Text(TextSlide {
                    text: slide.text,
                    caption: String::new(),
                    corner_left: String::new(),
                    corner_right: String::new(),
                    ending: String::new(),
                    style: style.clone(),
                    label: format!(
                        "{} — слайд {} з {}",
                        if announcement.title.is_empty() {
                            "Оголошення"
                        } else {
                            &announcement.title
                        },
                        index + 1,
                        list.len()
                    ),
                })
            })
            .collect();

        let source = if announcement.title.trim().is_empty() {
            "Оголошення".to_string()
        } else {
            format!("Оголошення — {}", announcement.title)
        };
        self.start_presentation(source, slides, index);
        self.presentation.auto_next = announcement.use_auto_next;
        self.presentation.loop_slides = announcement.loop_slides;
        self.presentation.slide_seconds = announcement.slide_timer.max(1) as f32;
        self.presentation.slide_shown_at = -1.0;
    }
}
