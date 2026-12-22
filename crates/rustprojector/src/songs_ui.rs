//! Songs, songbooks and the song editor.

use crate::app::{App, Tab};
use crate::icons;
use crate::project::{song_ending, Projected, TextStyle};
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, RichText};
use rp_core::import_export::{export_songbook, import_songbook};
use rp_core::song::{stanza_marker, CATEGORIES_UK};
use rp_core::theme::Theme;
use rp_core::{song_blocks_to_text, FontSpec, ScheduleItem, Song, SongBlock, Songbook, StanzaKind};

pub struct SongEditor {
    pub song: Song,
    pub is_new: bool,
    pub blocks: Vec<SongBlock>,
    pub error: Option<String>,
    pub confirm_delete: bool,
}

impl App {
    pub fn songs_tab(&mut self, ui: &mut egui::Ui) {
        let total = self.songs.len();
        let query = self.song_search.trim().to_lowercase();
        let filtered: Vec<Song> = self
            .songs
            .iter()
            .filter(|song| {
                self.songbook_filter == 0 || song.songbook_id == self.songbook_filter.to_string()
            })
            .filter(|song| {
                query.is_empty()
                    || song.title.to_lowercase().contains(&query)
                    || song.number.to_string().contains(&query)
                    || song.song_text.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let selected = self.selected_song().cloned();
        let subtitle = match &selected {
            Some(song) => format!(
                "Показано {} із {} · вибрано: {} — {}",
                filtered.len(),
                total,
                song.number,
                song.title
            ),
            None => format!(
                "Показано {} із {} · виберіть пісню, щоб переглянути текст",
                filtered.len(),
                total
            ),
        };

        widgets::page_header(ui, "Пісні", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                "Проєктувати",
                ButtonKind::Primary,
                selected.is_some(),
            )
            .on_disabled_hover_text("Виберіть пісню зі списку, щоб проєктувати її")
            .on_hover_text("Проєктувати вибрану пісню з першого слайда")
            .clicked()
            {
                if let Some(song) = selected.as_ref() {
                    self.project_song(song, 0);
                }
            }
            if widgets::icon_button_enabled(
                ui,
                icons::CALENDAR,
                "До розкладу",
                ButtonKind::Secondary,
                selected.is_some(),
            )
            .on_disabled_hover_text("Виберіть пісню, щоб додати її до розкладу")
            .clicked()
            {
                if let Some(song) = selected.as_ref() {
                    self.add_song_to_schedule(song);
                }
            }
            if widgets::icon_button(ui, icons::ADD, "Нова пісня", ButtonKind::Secondary).clicked()
            {
                self.new_song();
            }
            widgets::overflow_menu(ui, |ui| {
                if ui.button("Збірники…").clicked() {
                    ui.close_menu();
                    self.selected_songbook = if self.songbook_filter > 0 {
                        self.songbook_filter
                    } else {
                        0
                    };
                    self.songbook_edit = None;
                    self.show_songbooks = true;
                }
                if ui.button("Імпортувати збірник…").clicked() {
                    ui.close_menu();
                    self.import_songbook_dialog();
                }
                let has_book = self.songbook_filter > 0;
                if ui
                    .add_enabled(
                        has_book,
                        egui::Button::new("Експортувати вибраний збірник…"),
                    )
                    .on_disabled_hover_text("Виберіть збірник у фільтрі нижче")
                    .clicked()
                {
                    ui.close_menu();
                    self.export_songbook_dialog(self.songbook_filter);
                }
            });
        });

        ui.add_space(ui_theme::SPACE_3);

        widgets::command_bar(ui, |ui| {
            ui.label(RichText::new("Пошук").weak());
            widgets::search_field(ui, &mut self.song_search, "назва, номер або текст", 280.0);
            ui.add_space(4.0);
            ui.label(RichText::new("Збірник").weak());
            let selected_name = if self.songbook_filter == 0 {
                "Усі збірники".to_string()
            } else {
                self.songbooks
                    .iter()
                    .find(|b| b.id == self.songbook_filter)
                    .map(|b| b.name.clone())
                    .unwrap_or_else(|| "Усі збірники".into())
            };
            egui::ComboBox::from_id_salt("songbook-filter")
                .width(210.0)
                .selected_text(selected_name)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.songbook_filter, 0, "Усі збірники");
                    for book in &self.songbooks {
                        ui.selectable_value(&mut self.songbook_filter, book.id, &book.name);
                    }
                });
            if self.songbook_filter != 0 {
                if widgets::icon_action(ui, icons::CLOSE, "Скинути фільтр збірника", false, true)
                    .clicked()
                {
                    self.songbook_filter = 0;
                }
            }
            widgets::badge(ui, &format!("{} із {}", filtered.len(), total));
        });

        ui.add_space(ui_theme::SPACE_3);

        ui.columns(2, |columns| {
            columns[0].set_width(320.0);
            widgets::card(&mut columns[0], |ui| {
                ui.set_min_height(ui.available_height());
                widgets::section_header(ui, "Пісні", &format!("{} із {}", filtered.len(), total));
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("songs-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            if self.songs.is_empty() {
                                widgets::empty_state(
                                    ui,
                                    icons::MUSIC,
                                    "Пісень немає",
                                    "Натисніть «Нова пісня» або імпортуйте збірник через «⋯».",
                                );
                            } else {
                                widgets::empty_state(
                                    ui,
                                    icons::SEARCH,
                                    "Нічого не знайдено",
                                    "Спробуйте змінити пошуковий запит або фільтр збірника.",
                                );
                            }
                        }
                        for song in &filtered {
                            let book = if song.songbook_name.is_empty() {
                                "Без збірника"
                            } else {
                                song.songbook_name.as_str()
                            };
                            let response = widgets::list_row(
                                ui,
                                ("song-row", song.song_id),
                                Some(icons::MUSIC),
                                &format!("{:>3}. {}", song.number, song.title),
                                book,
                                song.song_id == self.selected_song,
                                |_| {},
                            )
                            .on_hover_text(format!(
                                "{} · {} · тональність {}",
                                book,
                                song.category_name_uk(),
                                if song.tune.is_empty() {
                                    "—"
                                } else {
                                    &song.tune
                                }
                            ));
                            if response.clicked() {
                                self.selected_song = song.song_id;
                            }
                            if response.double_clicked() {
                                self.project_song(song, 0);
                            }
                        }
                    });
            });

            widgets::card(&mut columns[1], |ui| {
                ui.set_min_height(ui.available_height());
                let Some(song) = selected.clone() else {
                    widgets::empty_state(
                        ui,
                        icons::MUSIC,
                        "Пісню не вибрано",
                        "Виберіть пісню зі списку ліворуч, щоб переглянути текст і слайди.",
                    );
                    return;
                };
                let stanzas = song.text_list();
                widgets::section_header_with(
                    ui,
                    &format!("{}  {}", song.number, song.title),
                    &format!("{} слайдів", stanzas.len()),
                    |ui| {
                        if widgets::icon_action(ui, icons::DELETE, "Видалити пісню", false, true)
                            .clicked()
                        {
                            match Song::delete(&self.db, song.song_id) {
                                Ok(()) => {
                                    self.reload_songs();
                                    self.set_status("Пісню видалено");
                                }
                                Err(err) => self.set_error("Не вдалося видалити пісню", err),
                            }
                        }
                        if widgets::icon_button(
                            ui,
                            icons::EDIT,
                            "Редагувати",
                            ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            self.song_editor = Some(SongEditor {
                                blocks: song.blocks(),
                                song: song.clone(),
                                is_new: false,
                                error: None,
                                confirm_delete: false,
                            });
                        }
                    },
                );
                egui::ScrollArea::vertical()
                    .id_salt("song-detail-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {}  ·  тональність {}",
                                if song.songbook_name.is_empty() {
                                    "Без збірника"
                                } else {
                                    &song.songbook_name
                                },
                                song.category_name_uk(),
                                if song.tune.is_empty() {
                                    "—"
                                } else {
                                    &song.tune
                                }
                            ))
                            .size(ui_theme::CAPTION_SIZE)
                            .weak(),
                        );
                        if !song.words_by.is_empty() || !song.music_by.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "Слова: {}   ·   Музика: {}",
                                    if song.words_by.is_empty() {
                                        "—"
                                    } else {
                                        &song.words_by
                                    },
                                    if song.music_by.is_empty() {
                                        "—"
                                    } else {
                                        &song.music_by
                                    }
                                ))
                                .size(ui_theme::CAPTION_SIZE)
                                .weak(),
                            );
                        }
                        ui.add_space(ui_theme::SPACE_2);
                        ui.separator();
                        ui.add_space(ui_theme::SPACE_2);

                        paintable_song_preview(ui, &song, &stanzas, self);
                    });
            });
        });
    }

    fn new_song(&mut self) {
        if self.songbooks.is_empty() {
            match Songbook::add(&self.db, "Пісні", "") {
                Ok(id) => {
                    self.songbook_filter = id;
                    self.reload_songs();
                }
                Err(err) => {
                    self.set_error("Не вдалося створити збірник", err);
                    return;
                }
            }
        }
        let songbook_id = self
            .songbooks
            .iter()
            .find(|b| b.id == self.songbook_filter)
            .or_else(|| self.songbooks.first())
            .map(|b| b.id)
            .unwrap_or(0);
        let number = Song::last_number(&self.db, &songbook_id.to_string()).unwrap_or(1);
        let mut song = Song::new(0);
        song.songbook_id = songbook_id.to_string();
        song.songbook_name = self
            .songbooks
            .iter()
            .find(|b| b.id == songbook_id)
            .map(|b| b.name.clone())
            .unwrap_or_default();
        song.number = number;
        song.font = FontSpec::new("Arial", 48);
        self.song_editor = Some(SongEditor {
            song,
            is_new: true,
            blocks: vec![SongBlock::new(StanzaKind::Verse)],
            error: None,
            confirm_delete: false,
        });
    }

    pub fn song_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.song_editor.take() else {
            return;
        };
        let mut save = false;
        let mut delete = false;
        let mut cancel = false;
        let visuals = ctx.style().visuals.clone();
        let width = widgets::dialog_width(ctx, 1040.0);
        let height = widgets::dialog_height(ctx, 820.0);

        egui::Modal::new(egui::Id::new("song-editor-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);

                let title = if editor.is_new {
                    "Нова пісня"
                } else {
                    "Редагування пісні"
                };
                let subtitle = if editor.is_new {
                    "Заповніть блоки тексту — позначки додаються автоматично".to_string()
                } else {
                    format!(
                        "{} блоків · {} · {}",
                        editor.blocks.len(),
                        editor.song.songbook_name,
                        editor.song.category_name_uk()
                    )
                };
                if widgets::dialog_header(ui, icons::MUSIC, title, &subtitle) {
                    cancel = true;
                }

                let body_height = (height - 132.0).max(160.0);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_height(body_height);
                        egui::ScrollArea::vertical()
                            .id_salt("song-editor-scroll")
                            .max_height(body_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                song_properties_editor(ui, &mut editor.song, &self.songbooks);
                                ui.add_space(ui_theme::SPACE_4);
                                widgets::section_header_with(
                                    ui,
                                    "Текст пісні блоками",
                                    &format!("{}", editor.blocks.len()),
                                    |ui| {
                                        widgets::icon_action(
                                            ui,
                                            icons::INFO,
                                            "Додавайте куплети, приспіви та слайди окремими \
                                             блоками. Приспів автоматично повторюється після \
                                             наступних куплетів згідно з правилами проєкції.",
                                            false,
                                            false,
                                        );
                                    },
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(
                                        "Позначки «Куплет», «Приспів» і «Слайд» більше не потрібно \
                                         вводити вручну.",
                                    )
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                                ui.add_space(ui_theme::SPACE_2);

                                let mut move_up = None;
                                let mut move_down = None;
                                let mut remove = None;
                                let mut duplicate = None;
                                let block_count = editor.blocks.len();
                                for (index, block) in editor.blocks.iter_mut().enumerate() {
                                    if let Some(action) =
                                        song_block_editor(ui, block, index, block_count, &visuals)
                                    {
                                        match action {
                                            BlockAction::MoveUp => move_up = Some(index),
                                            BlockAction::MoveDown => move_down = Some(index),
                                            BlockAction::Remove => remove = Some(index),
                                            BlockAction::Duplicate => duplicate = Some(index),
                                        }
                                    }
                                }
                                if let Some(index) = move_up {
                                    if index > 0 {
                                        editor.blocks.swap(index, index - 1);
                                    }
                                }
                                if let Some(index) = move_down {
                                    if index + 1 < editor.blocks.len() {
                                        editor.blocks.swap(index, index + 1);
                                    }
                                }
                                if let Some(index) = duplicate {
                                    if let Some(block) = editor.blocks.get(index).cloned() {
                                        editor.blocks.insert(index + 1, block);
                                    }
                                }
                                if let Some(index) = remove {
                                    editor.blocks.remove(index);
                                }

                                ui.add_space(ui_theme::SPACE_2);
                                let mut add_kind = None;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Додати блок:").weak());
                                    if widgets::icon_button(
                                        ui,
                                        icons::ADD,
                                        "Куплет",
                                        ButtonKind::Secondary,
                                    )
                                    .clicked()
                                    {
                                        add_kind = Some(StanzaKind::Verse);
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        icons::ADD,
                                        "Приспів",
                                        ButtonKind::Secondary,
                                    )
                                    .clicked()
                                    {
                                        add_kind = Some(StanzaKind::Chorus);
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        icons::ADD,
                                        "Слайд",
                                        ButtonKind::Secondary,
                                    )
                                    .clicked()
                                    {
                                        add_kind = Some(StanzaKind::Slide);
                                    }
                                });
                                if let Some(kind) = add_kind {
                                    let mut block = SongBlock::new(kind);
                                    if kind == StanzaKind::Verse {
                                        let number = editor
                                            .blocks
                                            .iter()
                                            .filter(|block| {
                                                matches!(
                                                    block.kind,
                                                    StanzaKind::Verse
                                                        | StanzaKind::VerseWithChorus
                                                )
                                            })
                                            .count()
                                            + 1;
                                        block.title = number.to_string();
                                    }
                                    editor.blocks.push(block);
                                }

                                if editor.blocks.is_empty() {
                                    ui.add_space(ui_theme::SPACE_2);
                                    ui.label(
                                        RichText::new(
                                            "Текст порожній. Додайте перший блок, щоб почати.",
                                        )
                                        .weak(),
                                    );
                                }

                                ui.add_space(ui_theme::SPACE_3);
                                egui::CollapsingHeader::new(
                                    RichText::new("Нотатки").strong().size(14.5),
                                )
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut editor.song.notes)
                                            .desired_rows(3)
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                                ui.add_space(ui_theme::SPACE_1);
                                egui::CollapsingHeader::new(
                                    RichText::new("Особисті налаштування показу")
                                        .strong()
                                        .size(14.5),
                                )
                                .show(ui, |ui| {
                                    ui.checkbox(
                                        &mut editor.song.use_private_settings,
                                        "Використовувати особисті налаштування показу для цієї пісні",
                                    );
                                    widgets::font_edit(ui, "Шрифт тексту", &mut editor.song.font);
                                    widgets::color_edit(
                                        ui,
                                        "Колір тексту",
                                        &mut editor.song.color,
                                    );
                                    widgets::alignment_edit(
                                        ui,
                                        "Горизонтальне вирівнювання",
                                        &mut editor.song.alignment_h,
                                        false,
                                    );
                                    widgets::alignment_edit(
                                        ui,
                                        "Вертикальне вирівнювання",
                                        &mut editor.song.alignment_v,
                                        true,
                                    );
                                    widgets::font_edit(
                                        ui,
                                        "Шрифт інформації",
                                        &mut editor.song.info_font,
                                    );
                                    widgets::color_edit(
                                        ui,
                                        "Колір інформації",
                                        &mut editor.song.info_color,
                                    );
                                    widgets::font_edit(
                                        ui,
                                        "Шрифт закінчення",
                                        &mut editor.song.ending_font,
                                    );
                                    widgets::color_edit(
                                        ui,
                                        "Колір закінчення",
                                        &mut editor.song.ending_color,
                                    );
                                    widgets::background_edit(
                                        ui,
                                        &mut editor.song.use_background,
                                        &mut editor.song.background_name,
                                        &mut editor.song.background,
                                    );
                                });
                            });
                    });

                if editor.confirm_delete {
                    widgets::dialog_footer_split(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new("Видалити пісню без можливості відновлення?")
                                    .color(ui_theme::danger(&visuals)),
                            );
                        },
                        |ui| {
                            if widgets::icon_button(
                                ui,
                                icons::DELETE,
                                "Так, видалити",
                                ButtonKind::Danger,
                            )
                            .clicked()
                            {
                                delete = true;
                            }
                            if widgets::button(ui, "Скасувати", ButtonKind::Secondary).clicked() {
                                editor.confirm_delete = false;
                            }
                        },
                    );
                } else {
                    widgets::dialog_footer_split(
                        ui,
                        |ui| {
                            if let Some(error) = editor.error.as_deref() {
                                ui.label(
                                    RichText::new(error)
                                        .color(ui_theme::danger(&visuals))
                                        .size(ui_theme::CAPTION_SIZE),
                                );
                            }
                        },
                        |ui| {
                            if widgets::icon_button(
                                ui,
                                icons::SAVE,
                                "Зберегти",
                                ButtonKind::Primary,
                            )
                            .clicked()
                            {
                                save = true;
                            }
                            if widgets::button(ui, "Скасувати", ButtonKind::Secondary).clicked() {
                                cancel = true;
                            }
                            if !editor.is_new
                                && widgets::icon_button(
                                    ui,
                                    icons::DELETE,
                                    "Видалити",
                                    ButtonKind::Danger,
                                )
                                .clicked()
                            {
                                editor.confirm_delete = true;
                            }
                        },
                    );
                }
            });

        if delete {
            match Song::delete(&self.db, editor.song.song_id) {
                Ok(()) => {
                    self.reload_songs();
                    self.set_status("Пісню видалено");
                }
                Err(err) => {
                    editor.error = Some(format!("Не вдалося видалити пісню: {err}"));
                    self.song_editor = Some(editor);
                }
            }
            return;
        }

        if save {
            if editor.song.title.trim().is_empty() {
                editor.error = Some("Вкажіть назву пісні.".into());
                self.song_editor = Some(editor);
                return;
            }
            let text = song_blocks_to_text(&editor.blocks);
            if text.trim().is_empty() {
                editor.error = Some("Додайте текст хоча б до одного блоку.".into());
                self.song_editor = Some(editor);
                return;
            }
            for block in &editor.blocks {
                if !block.marker.trim().is_empty() && block.text.trim().is_empty() {
                    editor.error = Some(format!(
                        "Блок «{}» порожній. Заповніть його або видаліть.",
                        block.kind.label_uk()
                    ));
                    self.song_editor = Some(editor);
                    return;
                }
            }
            editor.song.set_blocks(&editor.blocks);
            match editor.song.save(&self.db) {
                Ok(()) => {
                    let id = editor.song.song_id;
                    self.selected_song = id;
                    self.reload_songs();
                    self.set_status("Пісню збережено");
                }
                Err(err) => {
                    editor.error = Some(format!("Не вдалося зберегти пісню: {err}"));
                    self.song_editor = Some(editor);
                }
            }
            return;
        }

        if !cancel {
            self.song_editor = Some(editor);
        }
    }

    pub fn project_song(&mut self, song: &Song, start: usize) {
        let slides = build_song_slides(&self.theme, song);
        self.start_presentation(format!("{} — {}", song.number, song.title), slides, start);
    }

    pub fn add_song_to_schedule(&mut self, song: &Song) {
        self.schedule.push(ScheduleItem::from_song(song.clone()));
        self.selected_schedule = self.schedule.len().saturating_sub(1);
        self.set_status(format!("«{}» додано до розкладу", song.title));
    }

    pub fn songbook_window(&mut self, ctx: &egui::Context) {
        if !self.show_songbooks {
            return;
        }
        let mut open = self.show_songbooks;
        let mut import = false;
        let mut export = false;
        let visuals = ctx.style().visuals.clone();
        let width = widgets::dialog_width(ctx, 860.0);
        let height = widgets::dialog_height(ctx, 660.0);
        let books: Vec<(Songbook, usize)> = self
            .songbooks
            .iter()
            .cloned()
            .map(|book| {
                let count = self.count_songs(book.id);
                (book, count)
            })
            .collect();
        let query = self.songbook_manage_search.trim().to_lowercase();
        let selected = self.selected_songbook;

        egui::Modal::new(egui::Id::new("songbooks-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                if widgets::dialog_header(
                    ui,
                    icons::LIBRARY,
                    "Збірники",
                    &format!(
                        "{} збірників · виберіть збірник для редагування та експорту",
                        books.len()
                    ),
                ) {
                    open = false;
                }

                let body_height = (height - 132.0).max(160.0);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_height(body_height);
                        ui.columns(2, |columns| {
                            columns[0].set_width(300.0);
                            widgets::inset(&mut columns[0], |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height(body_height - 24.0);
                                widgets::search_field(
                                    ui,
                                    &mut self.songbook_manage_search,
                                    "Пошук збірника",
                                    ui.available_width(),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                egui::ScrollArea::vertical()
                                    .id_salt("songbooks-list")
                                    .max_height((body_height - 150.0).max(120.0))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let mut shown = 0;
                                        for (book, count) in &books {
                                            if !query.is_empty()
                                                && !book.name.to_lowercase().contains(&query)
                                            {
                                                continue;
                                            }
                                            shown += 1;
                                            if widgets::list_row(
                                                ui,
                                                ("songbook-row", book.id),
                                                Some(icons::LIBRARY),
                                                &book.name,
                                                &format!("{} пісень", count),
                                                book.id == selected,
                                                |_| {},
                                            )
                                            .clicked()
                                            {
                                                self.selected_songbook = book.id;
                                                self.songbook_confirm_delete = 0;
                                                if self
                                                    .songbook_edit
                                                    .as_ref()
                                                    .is_some_and(|(id, _, _)| *id != book.id)
                                                {
                                                    self.songbook_edit = None;
                                                }
                                            }
                                        }
                                        if shown == 0 {
                                            widgets::empty_state(
                                                ui,
                                                icons::LIBRARY,
                                                if books.is_empty() {
                                                    "Збірників ще немає"
                                                } else {
                                                    "Нічого не знайдено"
                                                },
                                                if books.is_empty() {
                                                    "Створіть перший збірник у формі нижче."
                                                } else {
                                                    "Спробуйте змінити пошуковий запит."
                                                },
                                            );
                                        }
                                    });
                                ui.add_space(ui_theme::SPACE_1);
                                ui.separator();
                                ui.add_space(ui_theme::SPACE_1);
                                egui::CollapsingHeader::new(
                                    RichText::new("Створити збірник").strong().size(14.5),
                                )
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_songbook_name)
                                            .hint_text("Назва")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(ui_theme::SPACE_1);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_songbook_info)
                                            .hint_text("Опис (необов'язково)")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(ui_theme::SPACE_2);
                                    if widgets::icon_button_enabled(
                                        ui,
                                        icons::ADD,
                                        "Створити",
                                        ButtonKind::Secondary,
                                        !self.new_songbook_name.trim().is_empty(),
                                    )
                                    .clicked()
                                    {
                                        match Songbook::add(
                                            &self.db,
                                            &self.new_songbook_name,
                                            &self.new_songbook_info,
                                        ) {
                                            Ok(id) => {
                                                self.new_songbook_name.clear();
                                                self.new_songbook_info.clear();
                                                self.selected_songbook = id;
                                                self.reload_songs();
                                                self.set_status("Збірник створено");
                                            }
                                            Err(err) => self.set_error(
                                                "Не вдалося створити збірник",
                                                err,
                                            ),
                                        }
                                    }
                                });
                            });

                            let selected_book = books
                                .iter()
                                .find(|(book, _)| book.id == self.selected_songbook)
                                .cloned();
                            widgets::card(&mut columns[1], |ui| {
                                ui.set_min_height(body_height - 24.0);
                                let Some((book, count)) = selected_book else {
                                    widgets::empty_state(
                                        ui,
                                        icons::LIBRARY,
                                        "Збірник не вибрано",
                                        "Виберіть збірник у списку ліворуч, щоб редагувати його або експортувати.",
                                    );
                                    return;
                                };
                                widgets::section_header(
                                    ui,
                                    &book.name,
                                    &format!("{} пісень", count),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(if book.info.trim().is_empty() {
                                        "Опис не вказано."
                                    } else {
                                        book.info.trim()
                                    })
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                ui.separator();
                                ui.add_space(ui_theme::SPACE_2);

                                let editing = self
                                    .songbook_edit
                                    .as_ref()
                                    .is_some_and(|(id, _, _)| *id == book.id);
                                if editing {
                                    let (id, mut name, mut info) =
                                        self.songbook_edit.take().unwrap();
                                    let mut keep_editing = true;
                                    widgets::section_header(ui, "Редагування", "");
                                    ui.add_space(ui_theme::SPACE_2);
                                    ui.label(
                                        RichText::new("Назва")
                                            .size(ui_theme::CAPTION_SIZE)
                                            .weak(),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut name)
                                            .hint_text("Назва")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(ui_theme::SPACE_1);
                                    ui.label(
                                        RichText::new("Опис")
                                            .size(ui_theme::CAPTION_SIZE)
                                            .weak(),
                                    );
                                    ui.add(
                                        egui::TextEdit::multiline(&mut info)
                                            .hint_text("Опис")
                                            .desired_rows(4)
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(ui_theme::SPACE_2);
                                    ui.horizontal(|ui| {
                                        if widgets::icon_button(
                                            ui,
                                            icons::CHECK,
                                            "Зберегти",
                                            ButtonKind::Primary,
                                        )
                                        .clicked()
                                        {
                                            match Songbook::update(&self.db, id, &name, &info) {
                                                Ok(()) => {
                                                    keep_editing = false;
                                                    self.songbook_edit = None;
                                                    self.reload_songs();
                                                    self.set_status("Збірник збережено");
                                                }
                                                Err(err) => {
                                                    self.set_error(
                                                        "Не вдалося зберегти збірник",
                                                        err,
                                                    );
                                                }
                                            }
                                        }
                                        if widgets::button(ui, "Скасувати", ButtonKind::Secondary)
                                            .clicked()
                                        {
                                            keep_editing = false;
                                            self.songbook_edit = None;
                                        }
                                    });
                                    if keep_editing {
                                        self.songbook_edit = Some((id, name, info));
                                    }
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        if widgets::icon_button(
                                            ui,
                                            icons::EDIT,
                                            "Редагувати",
                                            ButtonKind::Secondary,
                                        )
                                        .clicked()
                                        {
                                            self.songbook_edit = Some((
                                                book.id,
                                                book.name.clone(),
                                                book.info.clone(),
                                            ));
                                            self.songbook_confirm_delete = 0;
                                        }
                                        if widgets::icon_button(
                                            ui,
                                            icons::UPLOAD,
                                            "Експортувати…",
                                            ButtonKind::Secondary,
                                        )
                                        .clicked()
                                        {
                                            self.selected_songbook = book.id;
                                            export = true;
                                        }
                                        if widgets::icon_button(
                                            ui,
                                            icons::DELETE,
                                            "Видалити",
                                            ButtonKind::Danger,
                                        )
                                        .clicked()
                                        {
                                            self.songbook_confirm_delete = book.id;
                                        }
                                    });
                                    ui.add_space(ui_theme::SPACE_2);
                                    if self.songbook_confirm_delete == book.id {
                                        egui::Frame::new()
                                            .fill(visuals.error_fg_color.gamma_multiply(0.10))
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                visuals.error_fg_color.gamma_multiply(0.5),
                                            ))
                                            .corner_radius(egui::CornerRadius::same(
                                                ui_theme::RADIUS_LG,
                                            ))
                                            .inner_margin(egui::Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Видалити «{}» разом із {} піснями?",
                                                        book.name, count
                                                    ))
                                                    .color(visuals.error_fg_color),
                                                );
                                                ui.add_space(ui_theme::SPACE_2);
                                                ui.horizontal(|ui| {
                                                    if widgets::icon_button(
                                                        ui,
                                                        icons::DELETE,
                                                        "Так, видалити",
                                                        ButtonKind::Danger,
                                                    )
                                                    .clicked()
                                                    {
                                                        match Songbook::delete(&self.db, book.id) {
                                                            Ok(()) => {
                                                                self.selected_songbook = 0;
                                                                self.songbook_confirm_delete = 0;
                                                                self.songbook_edit = None;
                                                                self.reload_songs();
                                                                self.set_status("Збірник видалено");
                                                            }
                                                            Err(err) => self.set_error(
                                                                "Не вдалося видалити збірник",
                                                                err,
                                                            ),
                                                        }
                                                    }
                                                    if widgets::button(
                                                        ui,
                                                        "Скасувати",
                                                        ButtonKind::Secondary,
                                                    )
                                                    .clicked()
                                                    {
                                                        self.songbook_confirm_delete = 0;
                                                    }
                                                });
                                            });
                                    }
                                    ui.add_space(ui_theme::SPACE_3);
                                    ui.label(
                                        RichText::new(
                                            "Експорт створює файл .rpsong з усіма піснями \
                                             вибраного збірника.",
                                        )
                                        .size(ui_theme::CAPTION_SIZE)
                                        .weak(),
                                    );
                                }
                            });
                        });
                    });

                widgets::dialog_footer_split(
                    ui,
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::DOWNLOAD,
                            "Імпортувати…",
                            ButtonKind::Subtle,
                        )
                        .clicked()
                        {
                            import = true;
                        }
                        if widgets::icon_button_enabled(
                            ui,
                            icons::UPLOAD,
                            "Експортувати вибране…",
                            ButtonKind::Subtle,
                            self.selected_songbook > 0,
                        )
                        .on_disabled_hover_text("Спершу виберіть збірник у списку")
                        .clicked()
                        {
                            export = true;
                        }
                    },
                    |ui| {
                        let editing = self.songbook_edit.is_some();
                        if widgets::icon_button(
                            ui,
                            icons::CHECK,
                            "Закрити",
                            if editing {
                                ButtonKind::Secondary
                            } else {
                                ButtonKind::Primary
                            },
                        )
                        .clicked()
                        {
                            open = false;
                        }
                    },
                );
            });

        if export {
            self.export_songbook_dialog(self.selected_songbook);
        }
        if import {
            self.import_songbook_dialog();
        }
        self.show_songbooks = open;
    }

    fn count_songs(&self, songbook_id: i64) -> usize {
        self.songs
            .iter()
            .filter(|song| song.songbook_id == songbook_id.to_string())
            .count()
    }

    pub fn import_songbook_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Збірник RustProjector", &[rp_core::SONGBOOK_EXTENSION])
            .add_filter("Усі файли", &["*"])
            .pick_file()
        else {
            return;
        };
        match import_songbook(&self.db, &path) {
            Ok(id) => {
                self.reload_songs();
                self.songbook_filter = id;
                self.set_status(format!("Імпортовано збірник {}", path.display()));
            }
            Err(err) => self.set_error("Не вдалося імпортувати збірник", err),
        }
    }

    pub fn export_songbook_dialog(&mut self, id: i64) {
        if id <= 0 {
            self.set_error(
                "Не вдалося експортувати збірник",
                "спершу виберіть збірник у списку",
            );
            return;
        }
        let default_name = self
            .songbooks
            .iter()
            .find(|b| b.id == id)
            .map(|b| format!("{}.{}", b.name, rp_core::SONGBOOK_EXTENSION))
            .unwrap_or_else(|| format!("songbook.{}", rp_core::SONGBOOK_EXTENSION));
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Збірник RustProjector", &[rp_core::SONGBOOK_EXTENSION])
            .set_file_name(default_name)
            .save_file()
        else {
            return;
        };
        match export_songbook(&self.db, id, &path) {
            Ok(()) => self.set_status(format!("Збірник експортовано до {}", path.display())),
            Err(err) => self.set_error("Не вдалося експортувати збірник", err),
        }
    }
}

fn song_properties_editor(ui: &mut egui::Ui, song: &mut Song, songbooks: &[Songbook]) {
    widgets::inset(ui, |ui| {
        ui.set_width(ui.available_width());
        widgets::section_header(ui, "Основні дані", "");
        ui.add_space(ui_theme::SPACE_2);
        ui.columns(2, |columns| {
            song_property_row(&mut columns[0], "Назва", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut song.title)
                        .desired_width(300.0)
                        .hint_text("Назва пісні"),
                );
            });
            let book_name = songbooks
                .iter()
                .find(|book| book.id.to_string() == song.songbook_id)
                .map(|book| book.name.clone())
                .unwrap_or_else(|| "—".into());
            song_property_row(&mut columns[1], "Збірник", |ui| {
                egui::ComboBox::from_id_salt("song-editor-book")
                    .width(240.0)
                    .selected_text(book_name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut song.songbook_id, String::new(), "Без збірника");
                        for book in songbooks {
                            let id = book.id.to_string();
                            ui.selectable_value(&mut song.songbook_id, id, &book.name);
                        }
                    });
            });

            song_property_row(&mut columns[0], "Номер", |ui| {
                ui.add(egui::DragValue::new(&mut song.number).range(1..=9999));
            });
            song_property_row(&mut columns[1], "Категорія", |ui| {
                egui::ComboBox::from_id_salt("song-category")
                    .width(240.0)
                    .selected_text(song.category_name_uk())
                    .show_ui(ui, |ui| {
                        for (index, name) in CATEGORIES_UK.iter().enumerate() {
                            ui.selectable_value(&mut song.category, index as i32, *name);
                        }
                    });
            });

            song_property_row(&mut columns[0], "Тональність", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut song.tune)
                        .desired_width(140.0)
                        .hint_text("напр. G"),
                );
            });
            song_property_row(&mut columns[1], "Дата", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut song.date)
                        .desired_width(140.0)
                        .hint_text("РРРР-ММ-ДД"),
                );
            });

            song_property_row(&mut columns[0], "Слова", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut song.words_by)
                        .desired_width(300.0)
                        .hint_text("автор слів"),
                );
            });
            song_property_row(&mut columns[1], "Музика", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut song.music_by)
                        .desired_width(300.0)
                        .hint_text("автор музики"),
                );
            });
        });
    });
}

fn song_property_row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [96.0, 22.0],
            egui::Label::new(
                RichText::new(label)
                    .size(ui_theme::CAPTION_SIZE)
                    .color(ui.style().visuals.weak_text_color()),
            ),
        );
        add(ui);
    });
    ui.add_space(4.0);
}

#[derive(Clone, Copy)]
enum BlockAction {
    MoveUp,
    MoveDown,
    Duplicate,
    Remove,
}

fn song_block_editor(
    ui: &mut egui::Ui,
    block: &mut SongBlock,
    index: usize,
    count: usize,
    visuals: &egui::Visuals,
) -> Option<BlockAction> {
    let accent = if visuals.dark_mode {
        ui_theme::ACCENT_DARK
    } else {
        ui_theme::ACCENT
    };
    let kind_color = match block.kind {
        StanzaKind::Verse | StanzaKind::VerseWithChorus => accent,
        StanzaKind::Chorus | StanzaKind::ChorusWithVerse => {
            if visuals.dark_mode {
                egui::Color32::from_rgb(204, 153, 255)
            } else {
                egui::Color32::from_rgb(122, 68, 183)
            }
        }
        StanzaKind::Slide => {
            if visuals.dark_mode {
                egui::Color32::from_rgb(102, 215, 190)
            } else {
                egui::Color32::from_rgb(18, 128, 104)
            }
        }
    };
    let mut action = None;

    widgets::inset(ui, |ui| {
        ui.push_id(("song-block", index), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (badge, _) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                ui.painter().rect_filled(
                    badge,
                    egui::CornerRadius::same(ui_theme::RADIUS_MD),
                    kind_color.gamma_multiply(0.18),
                );
                let kind_icon = match block.kind {
                    StanzaKind::Chorus | StanzaKind::ChorusWithVerse => icons::REFRESH,
                    StanzaKind::Slide => icons::SLIDESHOW,
                    _ => icons::MUSIC,
                };
                ui.painter().text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    kind_icon.glyph(),
                    kind_icon.font(14.0),
                    kind_color,
                );
                ui.add_space(2.0);

                let mut selected = block.kind;
                egui::ComboBox::from_id_salt(("song-block-kind", index))
                    .width(170.0)
                    .selected_text(block.kind.label_uk())
                    .show_ui(ui, |ui| {
                        for kind in [
                            StanzaKind::Verse,
                            StanzaKind::Chorus,
                            StanzaKind::Slide,
                            StanzaKind::VerseWithChorus,
                            StanzaKind::ChorusWithVerse,
                        ] {
                            ui.selectable_value(&mut selected, kind, kind.label_uk());
                        }
                    });
                if selected != block.kind {
                    block.kind = selected;
                    block.marker = selected.default_marker().to_string();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut block.title)
                        .desired_width(110.0)
                        .hint_text("підпис"),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if widgets::danger_icon_action(ui, icons::DELETE, "Видалити блок", true)
                        .clicked()
                    {
                        action = Some(BlockAction::Remove);
                    }
                    if widgets::icon_action(ui, icons::COPY, "Дублювати блок", false, true)
                        .clicked()
                    {
                        action = Some(BlockAction::Duplicate);
                    }
                    if widgets::icon_action(
                        ui,
                        icons::CHEVRON_DOWN,
                        "Перемістити нижче",
                        false,
                        index + 1 < count,
                    )
                    .clicked()
                    {
                        action = Some(BlockAction::MoveDown);
                    }
                    if widgets::icon_action(
                        ui,
                        icons::CHEVRON_UP,
                        "Перемістити вище",
                        false,
                        index > 0,
                    )
                    .clicked()
                    {
                        action = Some(BlockAction::MoveUp);
                    }
                });
            });
            ui.add_space(2.0);
            let rows = block.text.lines().count().clamp(3, 10);
            let hint = match block.kind {
                StanzaKind::Chorus | StanzaKind::ChorusWithVerse => "Текст приспіву",
                StanzaKind::Slide => "Текст слайда або вставки",
                _ => "Текст куплета",
            };
            ui.add(
                egui::TextEdit::multiline(&mut block.text)
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .hint_text(hint),
            );
            if !block.marker.is_empty() {
                ui.label(
                    RichText::new(format!("Позначка у файлі: {}", block.marker_line()))
                        .size(ui_theme::CAPTION_SIZE)
                        .weak(),
                );
            }
        });
    });
    ui.add_space(ui_theme::SPACE_2);
    action
}

fn paintable_song_preview(ui: &mut egui::Ui, song: &Song, stanzas: &[String], app: &mut App) {
    let mut project_index: Option<usize> = None;
    widgets::section_header(ui, "Слайди проєкції", &format!("{}", stanzas.len()));
    ui.add_space(2.0);
    ui.label(
        RichText::new("Натисніть значок відтворення, щоб показати слайд із цього місця.")
            .size(ui_theme::CAPTION_SIZE)
            .weak(),
    );
    ui.add_space(ui_theme::SPACE_2);
    if stanzas.is_empty() {
        widgets::empty_state(
            ui,
            icons::MUSIC,
            "Текст порожній",
            "У пісні ще немає тексту.",
        );
    }
    for (index, stanza) in stanzas.iter().enumerate() {
        let mut lines = stanza.lines();
        let first = lines.next().unwrap_or_default();
        let (title, body) = if stanza_marker(first).is_some() {
            (first.to_string(), lines.collect::<Vec<_>>().join("\n"))
        } else {
            (format!("Слайд {}", index + 1), stanza.clone())
        };
        let _ = widgets::inset(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::badge(ui, &(index + 1).to_string());
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).strong().size(13.5));
                    if !body.trim().is_empty() {
                        ui.label(
                            RichText::new(body.trim())
                                .font(egui::FontId::proportional(ui_theme::BODY_SIZE)),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::icon_action(ui, icons::PLAY, "Проєктувати цей слайд", false, true)
                        .clicked()
                    {
                        project_index = Some(index);
                    }
                });
            });
        });
        ui.add_space(ui_theme::SPACE_2);
    }
    if let Some(index) = project_index {
        app.project_song(song, index);
        app.tab = Tab::Songs;
    }
}

/// Build the projection slides for a song using the current theme.
pub fn build_song_slides(theme: &Theme, song: &Song) -> Vec<Projected> {
    let sets = &theme.song;
    let mut style = TextStyle {
        font: sets.text_font.clone(),
        color: sets.text_color,
        align_h: sets.text_alignment_h,
        align_v: sets.text_alignment_v,
        screen_use: sets.screen_use,
        screen_position: sets.screen_position,
        shadow: sets.use_shadow,
        caption_font: sets.info_font.clone(),
        caption_color: sets.info_color,
        caption_align_h: 1,
        caption_at_top: sets.info_align == 0,
        info_font: sets.info_font.clone(),
        info_color: sets.info_color,
        info_at_top: sets.info_align == 0,
        ending_font: sets.ending_font.clone(),
        ending_color: sets.ending_color,
        ending_at_top: sets.ending_position == 0,
        background: if sets.use_background {
            sets.background.clone()
        } else {
            None
        },
    };

    if song.use_private_settings {
        style.font = song.font.clone();
        style.color = song.color;
        style.align_h = song.alignment_h;
        style.align_v = song.alignment_v;
        style.info_font = song.info_font.clone();
        style.info_color = song.info_color;
        style.ending_font = song.ending_font.clone();
        style.ending_color = song.ending_color;
        if song.use_background {
            style.background = song.background.clone();
        }
    }

    let stanzas = song.text_list();
    let count = stanzas.len();
    let mut slides = Vec::with_capacity(count);

    for index in 0..count {
        let stanza = song.stanza(index);
        let mut corner_left = String::new();
        if sets.show_stanza_title && !stanza.stanza_title.is_empty() {
            corner_left = stanza.stanza_title.clone();
        }
        let mut corner_right = String::new();
        if sets.show_song_number {
            corner_right.push_str(&song.number.to_string());
        }
        if sets.show_song_key && !song.tune.is_empty() {
            if !corner_right.is_empty() {
                corner_right.push_str("   ");
            }
            corner_right.push_str(&song.tune);
        }

        let ending = if stanza.is_last && sets.show_song_ending {
            song_ending(sets.ending_type, &song.words_by, &song.music_by)
        } else {
            String::new()
        };

        slides.push(Projected::Text(crate::project::TextSlide {
            text: stanza.stanza.clone(),
            caption: String::new(),
            corner_left,
            corner_right,
            ending,
            style: style.clone(),
            label: format!("{} — куплет {} з {}", song.title, index + 1, count),
        }));
    }

    slides
}
