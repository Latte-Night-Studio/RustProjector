//! Service schedule: ordering, saving and projecting.

use crate::app::App;
use crate::icons;
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui;
use rp_core::media::is_video_path;
use rp_core::schedule::{open_schedule, save_schedule};
use rp_core::ScheduleKind;

impl App {
    pub fn schedule_tab(&mut self, ui: &mut egui::Ui) {
        let count = self.schedule.len();
        let has_items = count > 0;
        let selected_valid = self.selected_schedule < count;
        let count_text = if count == 1 {
            "1 елемент".to_string()
        } else {
            format!("{count} елементів")
        };
        let subtitle = if has_items {
            format!("{count_text} · виберіть елемент, щоб проєктувати його або змінити порядок")
        } else {
            format!("{count_text} · додавайте пісні, вірші, оголошення, слайд-шоу та медіа з інших вкладок")
        };

        widgets::page_header(ui, "Розклад", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                "Проєктувати",
                ButtonKind::Primary,
                has_items && selected_valid,
            )
            .on_disabled_hover_text("Додайте елементи до розкладу та виберіть один із них")
            .on_hover_text("Проєктувати вибраний елемент розкладу")
            .clicked()
            {
                self.project_schedule_item(self.selected_schedule);
            }
            if widgets::icon_button(ui, icons::FOLDER_OPEN, "Відкрити…", ButtonKind::Secondary)
                .on_hover_text("Відкрити збережений розклад")
                .clicked()
            {
                self.open_schedule_dialog();
            }
            if widgets::icon_button_enabled(
                ui,
                icons::SAVE,
                "Зберегти як…",
                ButtonKind::Secondary,
                has_items,
            )
            .on_disabled_hover_text("Розклад порожній — немає що зберігати")
            .clicked()
            {
                self.save_schedule_dialog();
            }
            if widgets::icon_button_enabled(
                ui,
                icons::DELETE,
                "Очистити",
                ButtonKind::Danger,
                has_items,
            )
            .on_disabled_hover_text("Розклад уже порожній")
            .on_hover_text("Прибрати всі елементи з розкладу")
            .clicked()
            {
                self.schedule.clear();
                self.selected_schedule = 0;
                self.set_status("Розклад очищено");
            }
        });

        ui.add_space(ui_theme::SPACE_3);

        widgets::card(ui, |ui| {
            ui.set_min_height(ui.available_height());
            widgets::section_header(ui, "Черга проєкції", &count.to_string());
            ui.add_space(ui_theme::SPACE_2);
            if self.schedule.is_empty() {
                widgets::empty_state(
                    ui,
                    icons::CALENDAR,
                    "Розклад порожній",
                    "Додавайте пісні, вірші Біблії, оголошення, слайд-шоу або медіа з відповідних вкладок.",
                );
                return;
            }

            let mut move_up: Option<usize> = None;
            let mut move_down: Option<usize> = None;
            let mut remove: Option<usize> = None;
            let mut project: Option<usize> = None;
            let mut select: Option<usize> = None;
            let selected = self.selected_schedule;
            let last = self.schedule.len().saturating_sub(1);

            egui::ScrollArea::vertical()
                .id_salt("schedule-list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (index, item) in self.schedule.iter().enumerate() {
                        let (icon, kind) = match &item.kind {
                            ScheduleKind::Bible(_) => (icons::LIBRARY, "Біблія"),
                            ScheduleKind::Song(_) => (icons::MUSIC, "Пісня"),
                            ScheduleKind::SlideShow(_) => (icons::SLIDESHOW, "Слайд-шоу"),
                            ScheduleKind::Media(media) => {
                                if is_video_path(&media.long_path) {
                                    (icons::VIDEO, "Відео")
                                } else {
                                    (icons::PHOTO, "Зображення")
                                }
                            }
                            ScheduleKind::Announce(_) => (icons::MEGAPHONE, "Оголошення"),
                        };
                        let title = match &item.kind {
                            ScheduleKind::Song(song) if !song.title.trim().is_empty() => {
                                format!("{}. {}", index + 1, song.title)
                            }
                            _ => format!("{}. {}", index + 1, item.name),
                        };
                        let subtitle = match &item.kind {
                            ScheduleKind::Song(song) if song.number > 0 => {
                                format!("{kind} · №{}", song.number)
                            }
                            _ => kind.to_string(),
                        };
                        let row = widgets::list_row(
                            ui,
                            ("schedule-row", index),
                            Some(icon),
                            &title,
                            &subtitle,
                            index == selected,
                            |ui| {
                                if widgets::icon_action(
                                    ui,
                                    icons::CLOSE,
                                    "Прибрати з розкладу",
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    remove = Some(index);
                                }
                                if widgets::icon_action(
                                    ui,
                                    icons::CHEVRON_DOWN,
                                    "Перемістити вниз",
                                    false,
                                    index < last,
                                )
                                .clicked()
                                {
                                    move_down = Some(index);
                                }
                                if widgets::icon_action(
                                    ui,
                                    icons::CHEVRON_UP,
                                    "Перемістити вгору",
                                    false,
                                    index > 0,
                                )
                                .clicked()
                                {
                                    move_up = Some(index);
                                }
                                if widgets::icon_action(
                                    ui,
                                    icons::PLAY,
                                    "Проєктувати елемент",
                                    index == selected,
                                    true,
                                )
                                .clicked()
                                {
                                    project = Some(index);
                                }
                            },
                        );
                        if row.clicked() {
                            select = Some(index);
                        }
                    }
                });

            if let Some(index) = select {
                self.selected_schedule = index;
            }
            if let Some(index) = project {
                self.selected_schedule = index;
                self.project_schedule_item(index);
            }
            if let Some(index) = move_up {
                if index > 0 {
                    self.schedule.swap(index, index - 1);
                    self.selected_schedule = index - 1;
                }
            }
            if let Some(index) = move_down {
                if index + 1 < self.schedule.len() {
                    self.schedule.swap(index, index + 1);
                    self.selected_schedule = index + 1;
                }
            }
            if let Some(index) = remove {
                self.schedule.remove(index);
                self.selected_schedule = self
                    .selected_schedule
                    .min(self.schedule.len().saturating_sub(1));
            }
        });
    }

    pub fn project_schedule_item(&mut self, index: usize) {
        let Some(item) = self.schedule.get(index).cloned() else {
            return;
        };
        let name = item.name.clone();
        match item.kind {
            ScheduleKind::Song(song) => self.project_song(&song, 0),
            ScheduleKind::SlideShow(show) => self.project_slideshow(&show, 0),
            ScheduleKind::Announce(announcement) => self.project_announcement(&announcement, 0),
            ScheduleKind::Media(media) => self.project_media(&media),
            ScheduleKind::Bible(history) => {
                self.project_bible_ids(&history.verse_ids, &name);
            }
        }
    }

    pub fn open_schedule_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Розклад RustProjector", &[rp_core::SCHEDULE_EXTENSION])
            .add_filter("Усі файли", &["*"])
            .pick_file()
        else {
            return;
        };
        match open_schedule(&path) {
            Ok(items) => {
                self.schedule = items;
                self.selected_schedule = 0;
                self.set_status(format!(
                    "Розклад відкрито: {} (елементів: {})",
                    path.display(),
                    self.schedule.len()
                ));
            }
            Err(err) => self.set_error("Не вдалося відкрити розклад", err),
        }
    }

    pub fn save_schedule_dialog(&mut self) {
        if self.schedule.is_empty() {
            self.set_error("Не вдалося зберегти розклад", "розклад порожній");
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Розклад RustProjector", &[rp_core::SCHEDULE_EXTENSION])
            .set_file_name(format!("service.{}", rp_core::SCHEDULE_EXTENSION))
            .save_file()
        else {
            return;
        };
        let mut items = self.schedule.clone();
        match save_schedule(&path, &mut items) {
            Ok(()) => {
                self.schedule = items;
                self.set_status(format!("Розклад збережено до {}", path.display()));
            }
            Err(err) => self.set_error("Не вдалося зберегти розклад", err),
        }
    }
}
