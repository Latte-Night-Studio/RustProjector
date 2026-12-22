//! Theme list and per-display theme editor.

use crate::app::{App, ThemeSection};
use crate::icons;
use crate::ui_theme;
use crate::widgets;
use eframe::egui::{self, Align, Layout, RichText, Ui};
use rp_core::import_export::{export_themes, import_themes};
use rp_core::theme::{AnnounceSettings, BibleSettings, PassiveSettings, SongSettings, Theme};

impl App {
    pub fn themes_page(&mut self, ui: &mut egui::Ui) {
        let visuals = ui.style().visuals.clone();
        let weak = visuals.weak_text_color();

        widgets::command_bar(ui, |ui| {
            if widgets::icon_button(ui, icons::ADD, "Нова тема", widgets::ButtonKind::Secondary)
                .on_hover_text("Створити нову тему")
                .clicked()
            {
                let mut new_theme = Theme {
                    name: "Нова тема".into(),
                    comments: String::new(),
                    ..Theme::default()
                };
                match new_theme.save_new(&self.db) {
                    Ok(()) => {
                        self.reload_themes();
                        self.load_theme(new_theme.theme_id);
                        self.set_status("Тему створено");
                    }
                    Err(err) => self.set_error("Не вдалося створити тему", err),
                }
            }
            if widgets::icon_button(ui, icons::COPY, "Дублювати", widgets::ButtonKind::Secondary)
                .on_hover_text("Створити копію поточної теми")
                .clicked()
            {
                let name = format!("{} — копія", self.theme.name);
                match self.theme.duplicate(&self.db, &name, &self.theme.comments) {
                    Ok(id) => {
                        self.reload_themes();
                        self.load_theme(id);
                        self.set_status("Тему продубльовано");
                    }
                    Err(err) => self.set_error("Не вдалося продублювати тему", err),
                }
            }
            if widgets::icon_button_enabled(
                ui,
                icons::DELETE,
                "Видалити",
                widgets::ButtonKind::Danger,
                self.theme_infos.len() > 1,
            )
            .on_hover_text("Видалити поточну тему")
            .on_disabled_hover_text("Потрібна принаймні одна тема")
            .clicked()
            {
                let id = self.theme.theme_id;
                match Theme::delete(&self.db, id) {
                    Ok(()) => {
                        self.reload_themes();
                        let next = self.theme_infos.first().map(|t| t.theme_id).unwrap_or(0);
                        self.load_theme(next);
                        self.set_status("Тему видалено");
                    }
                    Err(err) => self.set_error("Не вдалося видалити тему", err),
                }
            }
            if widgets::icon_button(
                ui,
                icons::DOWNLOAD,
                "Імпортувати…",
                widgets::ButtonKind::Secondary,
            )
            .on_hover_text("Імпортувати теми з файлу")
            .clicked()
            {
                self.import_themes_dialog();
            }
            if widgets::icon_button(
                ui,
                icons::UPLOAD,
                "Експортувати…",
                widgets::ButtonKind::Secondary,
            )
            .on_hover_text("Експортувати всі теми у файл")
            .clicked()
            {
                self.export_themes_dialog();
            }
            let count = self.theme_infos.len();
            widgets::badge(ui, &format!("Тем: {count}"));
        });

        ui.add_space(ui_theme::SPACE_2);

        widgets::command_bar(ui, |ui| {
            ui.label(
                RichText::new("Дисплей")
                    .size(ui_theme::CAPTION_SIZE)
                    .color(weak),
            );
            for number in 1..=2 {
                if widgets::toggle_chip(
                    ui,
                    Some(icons::DISPLAY),
                    &format!("Дисплей {number}"),
                    self.theme_display == number,
                    true,
                    "",
                )
                .clicked()
                {
                    self.theme_display = number;
                }
            }
            ui.add_space(ui_theme::SPACE_1);
            ui.label(
                RichText::new("Розділ")
                    .size(ui_theme::CAPTION_SIZE)
                    .color(weak),
            );
            for (value, label, icon) in [
                (ThemeSection::Bible, "Біблія", icons::LIBRARY),
                (ThemeSection::Song, "Пісні", icons::MUSIC),
                (ThemeSection::Announce, "Оголошення", icons::MEGAPHONE),
                (ThemeSection::Passive, "Фон", icons::PHOTO),
            ] {
                if widgets::toggle_chip(
                    ui,
                    Some(icon),
                    label,
                    self.theme_section == value,
                    true,
                    "",
                )
                .clicked()
                {
                    self.theme_section = value;
                }
            }
        });
        ui.add_space(ui_theme::SPACE_3);

        let infos = self.theme_infos.clone();
        let mut theme = self.theme.clone();
        let mut load_id: Option<i64> = None;
        let mut save = false;
        let display = self.theme_display;
        let section = self.theme_section;

        let available = ui.available_size();
        let viewport_height = available.y.max(120.0);
        let pane_height = available.y.max(340.0) - 2.0;
        let gap = 12.0;
        let left_width = 236.0_f32.min((available.x - gap) * 0.4);
        let right_width = (available.x - left_width - gap).max(260.0);

        egui::ScrollArea::vertical()
            .id_salt("themes-panes")
            .max_height(viewport_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_width, pane_height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(egui::vec2(left_width, pane_height));
                            widgets::card(ui, |ui| {
                                ui.set_min_width((left_width - 28.0).max(120.0));
                                ui.set_min_height((pane_height - 28.0).max(120.0));
                                widgets::section_header(
                                    ui,
                                    "Збережені теми",
                                    &infos.len().to_string(),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                let height = (ui.available_height() - 4.0).max(120.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("themes-list")
                                    .max_height(height)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for (index, info) in infos.iter().enumerate() {
                                            if widgets::list_row(
                                                ui,
                                                ("theme-row", index),
                                                Some(icons::COLOR),
                                                &info.name,
                                                "",
                                                info.theme_id == theme.theme_id,
                                                |_| {},
                                            )
                                            .clicked()
                                            {
                                                load_id = Some(info.theme_id);
                                            }
                                        }
                                    });
                            });
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_width, pane_height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(egui::vec2(right_width, pane_height));
                            widgets::card(ui, |ui| {
                                ui.set_min_width((right_width - 28.0).max(200.0));
                                ui.set_min_height((pane_height - 28.0).max(120.0));
                                widgets::section_header(
                                    ui,
                                    "Властивості теми",
                                    &format!("Тема #{} · дисплей {}", theme.theme_id, display),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                widgets::inset(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.columns(2, |columns| {
                                        columns[0].label(
                                            RichText::new("Назва")
                                                .size(ui_theme::CAPTION_SIZE)
                                                .color(weak),
                                        );
                                        columns[0].add(
                                            egui::TextEdit::singleline(&mut theme.name)
                                                .desired_width(f32::INFINITY),
                                        );
                                        columns[1].label(
                                            RichText::new("Коментар")
                                                .size(ui_theme::CAPTION_SIZE)
                                                .color(weak),
                                        );
                                        columns[1].add(
                                            egui::TextEdit::singleline(&mut theme.comments)
                                                .desired_width(f32::INFINITY)
                                                .hint_text("Необов'язково"),
                                        );
                                    });
                                });
                                ui.add_space(ui_theme::SPACE_2);
                                let editor_height = (ui.available_height() - 56.0).max(120.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("theme-editor")
                                    .max_height(editor_height)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| match (section, display) {
                                        (ThemeSection::Bible, 1) => {
                                            bible_editor(ui, &mut theme.bible)
                                        }
                                        (ThemeSection::Bible, _) => {
                                            bible_editor(ui, &mut theme.bible2)
                                        }
                                        (ThemeSection::Song, 1) => song_editor(ui, &mut theme.song),
                                        (ThemeSection::Song, _) => {
                                            song_editor(ui, &mut theme.song2)
                                        }
                                        (ThemeSection::Announce, 1) => {
                                            announce_editor(ui, &mut theme.announce)
                                        }
                                        (ThemeSection::Announce, _) => {
                                            announce_editor(ui, &mut theme.announce2)
                                        }
                                        (ThemeSection::Passive, 1) => {
                                            passive_editor(ui, &mut theme.passive)
                                        }
                                        (ThemeSection::Passive, _) => {
                                            passive_editor(ui, &mut theme.passive2)
                                        }
                                    });
                                ui.add_space(ui_theme::SPACE_2);
                                ui.separator();
                                ui.add_space(ui_theme::SPACE_2);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Зміни застосовуються до нових проєкцій.")
                                            .size(ui_theme::CAPTION_SIZE)
                                            .color(weak),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if widgets::icon_button_enabled(
                                            ui,
                                            icons::SAVE,
                                            "Зберегти тему",
                                            widgets::ButtonKind::Primary,
                                            !theme.name.trim().is_empty(),
                                        )
                                        .on_disabled_hover_text("Вкажіть назву теми")
                                        .clicked()
                                        {
                                            save = true;
                                        }
                                        if widgets::icon_button(
                                            ui,
                                            icons::REFRESH,
                                            "Перезавантажити",
                                            widgets::ButtonKind::Secondary,
                                        )
                                        .clicked()
                                        {
                                            load_id = Some(theme.theme_id);
                                        }
                                    });
                                });
                            });
                        },
                    );
                });
            });

        if let Some(id) = load_id {
            self.load_theme(id);
        } else {
            if save {
                match theme.save_update(&self.db) {
                    Ok(()) => {
                        self.settings.general.current_theme_id = theme.theme_id;
                        let _ = self.settings.save(&self.db);
                        self.images.clear();
                        self.reload_themes();
                        self.set_status("Тему збережено");
                    }
                    Err(err) => self.set_error("Не вдалося зберегти тему", err),
                }
            }
            self.theme = theme;
        }
    }

    pub fn import_themes_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Тема RustProjector", &[rp_core::THEME_EXTENSION])
            .add_filter("Усі файли", &["*"])
            .pick_file()
        else {
            return;
        };
        match import_themes(&self.db, &path) {
            Ok(count) => {
                self.reload_themes();
                self.set_status(format!("Імпортовано тем: {count}"));
            }
            Err(err) => self.set_error("Не вдалося імпортувати теми", err),
        }
    }

    pub fn export_themes_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Тема RustProjector", &[rp_core::THEME_EXTENSION])
            .set_file_name(format!("themes.{}", rp_core::THEME_EXTENSION))
            .save_file()
        else {
            return;
        };
        match export_themes(&self.db, &path, None) {
            Ok(()) => self.set_status(format!("Теми експортовано до {}", path.display())),
            Err(err) => self.set_error("Не вдалося експортувати теми", err),
        }
    }
}

fn editor_heading(ui: &mut Ui, title: &str) {
    widgets::section_header(ui, title, "");
    ui.add_space(ui_theme::SPACE_2);
}

fn editor_divider(ui: &mut Ui) {
    ui.add_space(ui_theme::SPACE_3);
    ui.separator();
    ui.add_space(ui_theme::SPACE_3);
}

fn bible_editor(ui: &mut egui::Ui, s: &mut BibleSettings) {
    editor_heading(ui, "Текст Біблії");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.checkbox(&mut s.use_shadow, "Тінь тексту");
        ui.checkbox(&mut s.use_fading, "Плавний перехід");
        ui.checkbox(&mut s.use_blur_shadow, "Розмита тінь");
    });
    widgets::font_edit(ui, "Шрифт тексту", &mut s.text_font);
    widgets::color_edit(ui, "Колір тексту", &mut s.text_color);
    widgets::alignment_edit(
        ui,
        "Горизонтальне вирівнювання",
        &mut s.text_alignment_h,
        false,
    );
    widgets::alignment_edit(
        ui,
        "Вертикальне вирівнювання",
        &mut s.text_alignment_v,
        true,
    );

    editor_divider(ui);
    editor_heading(ui, "Підпис");
    widgets::font_edit(ui, "Шрифт підпису", &mut s.caption_font);
    widgets::color_edit(ui, "Колір підпису", &mut s.caption_color);
    widgets::alignment_edit(ui, "Вирівнювання підпису", &mut s.caption_alignment, false);
    ui.horizontal_wrapped(|ui| {
        ui.label("Позиція підпису");
        egui::ComboBox::from_id_salt("bible-caption-position")
            .selected_text(if s.caption_position == 0 {
                "Вгорі"
            } else {
                "Внизу"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.caption_position, 0, "Вгорі");
                ui.selectable_value(&mut s.caption_position, 1, "Внизу");
            });
        ui.checkbox(&mut s.use_abbriviations, "Використовувати скорочення");
    });

    editor_divider(ui);
    editor_heading(ui, "Використання екрана");
    ui.add(
        egui::Slider::new(&mut s.screen_use, 25..=100)
            .text("Заповнення екрана (%)")
            .suffix("%"),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Вертикальна позиція");
        egui::ComboBox::from_id_salt("bible-screen-position")
            .selected_text(match s.screen_position {
                0 => "Вгорі",
                2 => "Внизу",
                _ => "По центру",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.screen_position, 0, "Вгорі");
                ui.selectable_value(&mut s.screen_position, 1, "По центру");
                ui.selectable_value(&mut s.screen_position, 2, "Внизу");
            });
    });

    editor_divider(ui);
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

fn song_editor(ui: &mut egui::Ui, s: &mut SongSettings) {
    editor_heading(ui, "Текст пісні");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.checkbox(&mut s.use_shadow, "Тінь тексту");
        ui.checkbox(&mut s.use_fading, "Плавний перехід");
        ui.checkbox(&mut s.use_blur_shadow, "Розмита тінь");
    });
    widgets::font_edit(ui, "Шрифт тексту", &mut s.text_font);
    widgets::color_edit(ui, "Колір тексту", &mut s.text_color);
    widgets::alignment_edit(
        ui,
        "Горизонтальне вирівнювання",
        &mut s.text_alignment_h,
        false,
    );
    widgets::alignment_edit(
        ui,
        "Вертикальне вирівнювання",
        &mut s.text_alignment_v,
        true,
    );
    ui.add(egui::Slider::new(&mut s.screen_use, 25..=100).text("Заповнення екрана (%)"));

    editor_divider(ui);
    editor_heading(ui, "Інформація про пісню");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.checkbox(&mut s.show_stanza_title, "Показувати назву куплету");
        ui.checkbox(&mut s.show_song_number, "Показувати номер пісні");
        ui.checkbox(&mut s.show_song_key, "Показувати тональність");
    });
    widgets::font_edit(ui, "Шрифт інформації", &mut s.info_font);
    widgets::color_edit(ui, "Колір інформації", &mut s.info_color);
    ui.horizontal_wrapped(|ui| {
        ui.label("Позиція інформації");
        egui::ComboBox::from_id_salt("song-info-position")
            .selected_text(if s.info_align == 0 {
                "Вгорі"
            } else {
                "Внизу"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.info_align, 0, "Вгорі");
                ui.selectable_value(&mut s.info_align, 1, "Внизу");
            });
    });

    editor_divider(ui);
    editor_heading(ui, "Закінчення пісні");
    ui.checkbox(
        &mut s.show_song_ending,
        "Показувати закінчення на останньому куплеті",
    );
    widgets::font_edit(ui, "Шрифт закінчення", &mut s.ending_font);
    widgets::color_edit(ui, "Колір закінчення", &mut s.ending_color);
    ui.horizontal_wrapped(|ui| {
        ui.label("Закінчення");
        egui::ComboBox::from_id_salt("song-ending-type")
            .selected_text(ENDING_NAMES[s.ending_type.clamp(0, 7) as usize])
            .show_ui(ui, |ui| {
                for (index, name) in ENDING_NAMES.iter().enumerate() {
                    ui.selectable_value(&mut s.ending_type, index as i32, *name);
                }
            });
        ui.label("Позиція");
        egui::ComboBox::from_id_salt("song-ending-position")
            .selected_text(if s.ending_position == 0 {
                "Вгорі"
            } else {
                "Внизу"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.ending_position, 0, "Вгорі");
                ui.selectable_value(&mut s.ending_position, 1, "Внизу");
            });
    });

    editor_divider(ui);
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

const ENDING_NAMES: [&str; 8] = [
    "Зірочки",
    "Рисочки",
    "Ноти",
    "Сердечка",
    "Хрест",
    "Православний хрест",
    "Орнамент",
    "Слова / музика",
];

fn announce_editor(ui: &mut egui::Ui, s: &mut AnnounceSettings) {
    editor_heading(ui, "Текст оголошення");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.checkbox(&mut s.use_shadow, "Тінь тексту");
        ui.checkbox(&mut s.use_fading, "Плавний перехід");
        ui.checkbox(&mut s.use_blur_shadow, "Розмита тінь");
    });
    widgets::font_edit(ui, "Шрифт тексту", &mut s.text_font);
    widgets::color_edit(ui, "Колір тексту", &mut s.text_color);
    widgets::alignment_edit(
        ui,
        "Горизонтальне вирівнювання",
        &mut s.text_alignment_h,
        false,
    );
    widgets::alignment_edit(
        ui,
        "Вертикальне вирівнювання",
        &mut s.text_alignment_v,
        true,
    );
    editor_divider(ui);
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

fn passive_editor(ui: &mut egui::Ui, s: &mut PassiveSettings) {
    editor_heading(ui, "Пасивний показ");
    ui.label(
        RichText::new(
            "Пасивний показ відображається, коли нічого не проєктується. Зазвичай це логотип або вітальний фон.",
        )
        .size(ui_theme::CAPTION_SIZE)
        .weak(),
    );
    editor_divider(ui);
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}
