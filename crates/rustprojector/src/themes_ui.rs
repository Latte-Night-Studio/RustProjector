//! Theme list and per-display theme editor.

use crate::app::{App, ThemeSection};
use crate::icons;
use crate::ui_theme;
use crate::widgets;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Response, RichText,
    Sense, Stroke, Ui,
};
use rp_core::import_export::{export_themes, import_themes};
use rp_core::theme::{AnnounceSettings, BibleSettings, PassiveSettings, SongSettings, Theme};

impl App {
    pub fn themes_page(&mut self, ui: &mut egui::Ui) {
        let visuals = ui.style().visuals.clone();
        let weak = visuals.weak_text_color();

        ui.horizontal_wrapped(|ui| {
            if ui
                .add(widgets::accent_button("Нове", &visuals))
                .on_hover_text("Створити нову тему")
                .clicked()
            {
                let mut theme = Theme {
                    name: "Нова тема".into(),
                    comments: String::new(),
                    ..Theme::default()
                };
                match theme.save_new(&self.db) {
                    Ok(()) => {
                        self.reload_themes();
                        self.load_theme(theme.theme_id);
                        self.set_status("Тему створено");
                    }
                    Err(err) => self.set_error("Не вдалося створити тему", err),
                }
            }
            if ui
                .button("Дублювати")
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
            if ui
                .add_enabled(self.theme_infos.len() > 1, egui::Button::new("Видалити"))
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
            ui.separator();
            if ui
                .button("Імпортувати…")
                .on_hover_text("Імпортувати теми з файлу")
                .clicked()
            {
                self.import_themes_dialog();
            }
            if ui
                .button("Експортувати…")
                .on_hover_text("Експортувати всі теми у файл")
                .clicked()
            {
                self.export_themes_dialog();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Тем: {}", self.theme_infos.len()))
                        .size(11.5)
                        .color(weak),
                );
            });
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Дисплей").size(12.0).color(weak));
            theme_choice(ui, &mut self.theme_display, 1, "Дисплей 1");
            theme_choice(ui, &mut self.theme_display, 2, "Дисплей 2");
            ui.add_space(12.0);
            ui.label(RichText::new("Розділ").size(12.0).color(weak));
            theme_choice(ui, &mut self.theme_section, ThemeSection::Bible, "Біблія");
            theme_choice(ui, &mut self.theme_section, ThemeSection::Song, "Пісні");
            theme_choice(
                ui,
                &mut self.theme_section,
                ThemeSection::Announce,
                "Оголошення",
            );
            theme_choice(ui, &mut self.theme_section, ThemeSection::Passive, "Фон");
        });
        ui.add_space(10.0);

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
                            Frame::new()
                                .fill(ui_theme::card_fill(&visuals))
                                .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(8, 10))
                                .show(ui, |ui| {
                                    ui.set_min_width(left_width - 16.0);
                                    ui.set_min_height(pane_height - 20.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Збережені теми").size(12.5).strong(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(infos.len().to_string())
                                                        .size(11.5)
                                                        .color(weak),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    let height = (ui.available_height() - 6.0).max(120.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("themes-list")
                                        .max_height(height)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for info in &infos {
                                                if theme_row(
                                                    ui,
                                                    &info.name,
                                                    info.theme_id == theme.theme_id,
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
                            Frame::new()
                                .fill(ui_theme::card_fill(&visuals))
                                .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.set_min_width(right_width - 28.0);
                                    ui.set_min_height(pane_height - 24.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Властивості теми").size(12.5).strong(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Тема #{} · дисплей {}",
                                                        theme.theme_id, display
                                                    ))
                                                    .size(11.0)
                                                    .color(weak),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [72.0, 22.0],
                                            egui::Label::new(RichText::new("Назва").size(12.5)),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut theme.name)
                                                .desired_width(ui.available_width()),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            [72.0, 22.0],
                                            egui::Label::new(RichText::new("Коментар").size(12.5)),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut theme.comments)
                                                .desired_width(ui.available_width())
                                                .hint_text("Необов'язково"),
                                        );
                                    });
                                    ui.add_space(8.0);
                                    let editor_height = (ui.available_height() - 40.0).max(120.0);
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
                                            (ThemeSection::Song, 1) => {
                                                song_editor(ui, &mut theme.song)
                                            }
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
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(widgets::accent_button("Зберегти тему", &visuals))
                                            .clicked()
                                        {
                                            save = true;
                                        }
                                        if ui.button("Перезавантажити").clicked() {
                                            load_id = Some(theme.theme_id);
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(
                                                        "Зміни застосовуються до нових проєкцій.",
                                                    )
                                                    .size(11.0)
                                                    .color(weak),
                                                );
                                            },
                                        );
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

fn bible_editor(ui: &mut egui::Ui, s: &mut BibleSettings) {
    ui.heading("Текст Біблії");
    ui.horizontal(|ui| {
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

    ui.separator();
    ui.heading("Підпис");
    widgets::font_edit(ui, "Шрифт підпису", &mut s.caption_font);
    widgets::color_edit(ui, "Колір підпису", &mut s.caption_color);
    widgets::alignment_edit(ui, "Вирівнювання підпису", &mut s.caption_alignment, false);
    ui.horizontal(|ui| {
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

    ui.separator();
    ui.heading("Використання екрана");
    ui.add(
        egui::Slider::new(&mut s.screen_use, 25..=100)
            .text("Заповнення екрана (%)")
            .suffix("%"),
    );
    ui.horizontal(|ui| {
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

    ui.separator();
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

fn song_editor(ui: &mut egui::Ui, s: &mut SongSettings) {
    ui.heading("Текст пісні");
    ui.horizontal(|ui| {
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

    ui.separator();
    ui.heading("Інформація про пісню");
    ui.horizontal(|ui| {
        ui.checkbox(&mut s.show_stanza_title, "Показувати назву куплету");
        ui.checkbox(&mut s.show_song_number, "Показувати номер пісні");
        ui.checkbox(&mut s.show_song_key, "Показувати тональність");
    });
    widgets::font_edit(ui, "Шрифт інформації", &mut s.info_font);
    widgets::color_edit(ui, "Колір інформації", &mut s.info_color);
    ui.horizontal(|ui| {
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

    ui.separator();
    ui.heading("Закінчення пісні");
    ui.checkbox(
        &mut s.show_song_ending,
        "Показувати закінчення на останньому куплеті",
    );
    widgets::font_edit(ui, "Шрифт закінчення", &mut s.ending_font);
    widgets::color_edit(ui, "Колір закінчення", &mut s.ending_color);
    ui.horizontal(|ui| {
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

    ui.separator();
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
    ui.heading("Текст оголошення");
    ui.horizontal(|ui| {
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
    ui.separator();
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

fn passive_editor(ui: &mut egui::Ui, s: &mut PassiveSettings) {
    ui.heading("Пасивний показ");
    ui.label(
        RichText::new(
            "Пасивний показ відображається, коли нічого не проєктується. Зазвичай це логотип або вітальний фон.",
        )
        .weak(),
    );
    ui.separator();
    widgets::background_edit(
        ui,
        &mut s.use_background,
        &mut s.background_name,
        &mut s.background,
    );
}

/// Compact underlined selector used for the display and section options.
fn theme_choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    choice: T,
    label: &str,
) -> Response {
    let visuals = ui.style().visuals.clone();
    let accent = ui_theme::accent(&visuals);
    let selected = *value == choice;
    let font = FontId::proportional(12.5);
    let width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), visuals.text_color())
            .size()
            .x
    }) + 20.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            ui_theme::sidebar_hover(&visuals),
        );
    }
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 6.0, rect.bottom() - 2.0),
            egui::vec2(rect.width() - 12.0, 2.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(1), accent);
    }
    ui.painter().text(
        rect.center() - egui::vec2(0.0, 1.0),
        Align2::CENTER_CENTER,
        label,
        font,
        if selected {
            visuals.text_color()
        } else {
            visuals.weak_text_color()
        },
    );
    if response.clicked() {
        *value = choice;
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One theme in the list on the left of the theme editor.
fn theme_row(ui: &mut Ui, name: &str, selected: bool) -> Response {
    let visuals = ui.style().visuals.clone();
    let accent = ui_theme::accent(&visuals);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::click());
    let fill = if selected {
        ui_theme::sidebar_selected(&visuals)
    } else if response.hovered() {
        ui_theme::sidebar_hover(&visuals)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    }
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 2.0, rect.center().y - 8.0),
            egui::vec2(3.0, 16.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
        ui.painter().text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            icons::CHECK.glyph(),
            icons::CHECK.font(13.0),
            accent,
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.0),
        if selected {
            visuals.text_color()
        } else {
            visuals.weak_text_color()
        },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
