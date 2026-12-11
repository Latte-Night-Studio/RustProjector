//! Songs, songbooks and the song editor.

use crate::app::{App, Tab};
use crate::project::{song_ending, Projected, TextStyle};
use crate::ui_theme;
use crate::widgets;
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
        ui.horizontal_wrapped(|ui| {
            ui.heading("Пісні");
            ui.add_space(4.0);
            if ui.button("➕ Нова пісня").clicked() {
                self.new_song();
            }
            if ui.button("📚 Збірники...").clicked() {
                self.selected_songbook = if self.songbook_filter > 0 {
                    self.songbook_filter
                } else {
                    0
                };
                self.songbook_edit = None;
                self.show_songbooks = true;
            }
            if ui.button("📥 Імпортувати збірник...").clicked() {
                self.import_songbook_dialog();
            }
            if let Some(song) = self.selected_song().cloned() {
                ui.separator();
                if ui.button("▶ Проєктувати").clicked() {
                    self.project_song(&song, 0);
                }
                if ui.button("＋ До розкладу").clicked() {
                    self.add_song_to_schedule(&song);
                }
            }
        });
        ui.separator();

        ui.horizontal_wrapped(|ui| {
            ui.label("Пошук");
            ui.add(
                egui::TextEdit::singleline(&mut self.song_search)
                    .desired_width(240.0)
                    .hint_text("назва, номер або текст"),
            );
            if !self.song_search.is_empty() && ui.small_button("Очистити").clicked() {
                self.song_search.clear();
            }
            ui.separator();
            ui.label("Збірник");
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
        });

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

        let style = ui.style().clone();
        ui.columns(2, |columns| {
            columns[0].set_width(320.0);
            egui::Frame::group(&style).show(&mut columns[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Пісні").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} із {}", filtered.len(), self.songs.len()))
                                .small()
                                .weak(),
                        );
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("songs-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(if self.songs.is_empty() {
                                    "Пісень немає. Створіть пісню або імпортуйте збірник."
                                } else {
                                    "За цим запитом пісень не знайдено."
                                })
                                .weak(),
                            );
                        }
                        for song in &filtered {
                            let selected = song.song_id == self.selected_song;
                            let label = format!("{:>3}. {}", song.number, song.title);
                            let mut response = ui.selectable_label(selected, label);
                            if !song.songbook_name.is_empty() {
                                response = response.on_hover_text(&song.songbook_name);
                            }
                            if response.clicked() {
                                self.selected_song = song.song_id;
                            }
                            if response.double_clicked() {
                                self.project_song(song, 0);
                            }
                        }
                    });
            });

            egui::Frame::group(&style).show(&mut columns[1], |ui| {
                let Some(song) = self.selected_song().cloned() else {
                    ui.add_space(12.0);
                    ui.label(RichText::new("Виберіть пісню, щоб переглянути текст.").weak());
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    ui.heading(format!("{}  {}", song.number, song.title));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("🗑 Видалити").clicked() {
                            match Song::delete(&self.db, song.song_id) {
                                Ok(()) => {
                                    self.reload_songs();
                                    self.set_status("Пісню видалено");
                                }
                                Err(err) => self.set_error("Не вдалося видалити пісню", err),
                            }
                        }
                        if ui.button("✏ Редагувати").clicked() {
                            self.song_editor = Some(SongEditor {
                                blocks: song.blocks(),
                                song: song.clone(),
                                is_new: false,
                                error: None,
                                confirm_delete: false,
                            });
                        }
                        if ui.button("▶ Проєктувати").clicked() {
                            self.project_song(&song, 0);
                        }
                    });
                });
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
                    .weak(),
                );
                if !song.words_by.is_empty() || !song.music_by.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Слова: {}   Музика: {}",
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
                        .weak(),
                    );
                }
                ui.separator();

                let stanzas = song.text_list();
                paintable_song_preview(ui, &song, &stanzas, self);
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
                if widgets::dialog_header(ui, "♪", title, &subtitle) {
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
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Текст пісні блоками").strong().size(15.0),
                                    );
                                    if ui
                                        .small_button("?")
                                        .on_hover_text(
                                            "Додавайте куплети, приспіви та слайди окремими блоками. \
                                             Приспів автоматично повторюється після наступних куплетів \
                                             згідно з правилами проєкції.",
                                        )
                                        .clicked()
                                    {}
                                });
                                ui.label(
                                    RichText::new(
                                        "Позначки «Куплет», «Приспів» і «Слайд» більше не потрібно \
                                         вводити вручну.",
                                    )
                                    .small()
                                    .weak(),
                                );
                                ui.add_space(6.0);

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

                                ui.add_space(4.0);
                                let mut add_kind = None;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Додати блок:").weak());
                                    if ui.button("＋ Куплет").clicked() {
                                        add_kind = Some(StanzaKind::Verse);
                                    }
                                    if ui.button("＋ Приспів").clicked() {
                                        add_kind = Some(StanzaKind::Chorus);
                                    }
                                    if ui.button("＋ Слайд").clicked() {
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
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(
                                            "Текст порожній. Додайте перший блок, щоб почати.",
                                        )
                                        .weak(),
                                    );
                                }

                                ui.add_space(10.0);
                                ui.collapsing("Нотатки", |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut editor.song.notes)
                                            .desired_rows(3)
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.collapsing("Особисті налаштування показу", |ui| {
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

                widgets::dialog_footer(ui, |ui| {
                    if editor.confirm_delete {
                        ui.label(
                            RichText::new("Видалити пісню без можливості відновлення?")
                                .color(visuals.error_fg_color),
                        );
                        ui.add_space(8.0);
                        if ui.button("Так, видалити").clicked() {
                            delete = true;
                        }
                        if ui.button("Скасувати").clicked() {
                            editor.confirm_delete = false;
                        }
                    } else {
                        if ui
                            .add(widgets::accent_button("💾 Зберегти", &visuals))
                            .clicked()
                        {
                            save = true;
                        }
                        if ui.button("Скасувати").clicked() {
                            cancel = true;
                        }
                        if !editor.is_new {
                            ui.separator();
                            if ui.button("🗑 Видалити").clicked() {
                                editor.confirm_delete = true;
                            }
                        }
                        if let Some(error) = editor.error.as_deref() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(error)
                                    .color(visuals.error_fg_color)
                                    .size(12.0),
                            );
                        }
                    }
                });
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
                    "📚",
                    "Збірники",
                    &format!("{} збірників · виберіть збірник для редагування та експорту", books.len()),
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
                            egui::Frame::new()
                                .fill(visuals.faint_bg_color)
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    ui_theme::card_stroke(&visuals),
                                ))
                                .corner_radius(egui::CornerRadius::same(9))
                                .inner_margin(egui::Margin::same(10))
                                .show(&mut columns[0], |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.songbook_manage_search,
                                        )
                                        .hint_text("Пошук збірника")
                                        .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(4.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("songbooks-list")
                                        .max_height(body_height - 84.0)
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
                                                let is_selected = book.id == selected;
                                                if ui
                                                    .selectable_label(
                                                        is_selected,
                                                        format!("{}  ({})", book.name, count),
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
                                                ui.label(
                                                    RichText::new(if books.is_empty() {
                                                        "Збірників ще немає."
                                                    } else {
                                                        "Нічого не знайдено."
                                                    })
                                                    .weak(),
                                                );
                                            }
                                        });
                                    ui.add_space(4.0);
                                    ui.collapsing("＋ Створити збірник", |ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.new_songbook_name,
                                            )
                                            .hint_text("Назва")
                                            .desired_width(f32::INFINITY),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.new_songbook_info,
                                            )
                                            .hint_text("Опис (необов'язково)")
                                            .desired_width(f32::INFINITY),
                                        );
                                        if ui
                                            .add_enabled(
                                                !self.new_songbook_name.trim().is_empty(),
                                                widgets::accent_button(
                                                    "Створити збірник",
                                                    &visuals,
                                                ),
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
                            egui::Frame::new()
                                .inner_margin(egui::Margin::same(4))
                                .show(&mut columns[1], |ui| {
                                    if let Some((book, count)) = selected_book {
                                        ui.horizontal(|ui| {
                                            ui.heading(&book.name);
                                            ui.label(
                                                RichText::new(format!("{count} пісень")).weak(),
                                            );
                                        });
                                        if book.info.trim().is_empty() {
                                            ui.label(RichText::new("Опис не вказано.").weak());
                                        } else {
                                            ui.label(&book.info);
                                        }
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.add_space(8.0);

                                        let editing = self
                                            .songbook_edit
                                            .as_ref()
                                            .is_some_and(|(id, _, _)| *id == book.id);
                                        if editing {
                                            let (id, mut name, mut info) =
                                                self.songbook_edit.take().unwrap();
                                            let mut keep_editing = true;
                                            ui.label(RichText::new("Редагування").strong());
                                            ui.add(
                                                egui::TextEdit::singleline(&mut name)
                                                    .hint_text("Назва")
                                                    .desired_width(f32::INFINITY),
                                            );
                                            ui.add(
                                                egui::TextEdit::multiline(&mut info)
                                                    .hint_text("Опис")
                                                    .desired_rows(4)
                                                    .desired_width(f32::INFINITY),
                                            );
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(widgets::accent_button(
                                                        "Зберегти",
                                                        &visuals,
                                                    ))
                                                    .clicked()
                                                {
                                                    match Songbook::update(
                                                        &self.db, id, &name, &info,
                                                    ) {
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
                                                if ui.button("Скасувати").clicked() {
                                                    keep_editing = false;
                                                    self.songbook_edit = None;
                                                }
                                            });
                                            if keep_editing {
                                                self.songbook_edit =
                                                    Some((id, name, info));
                                            }
                                        } else {
                                            ui.horizontal_wrapped(|ui| {
                                                if ui.button("✏ Редагувати").clicked() {
                                                    self.songbook_edit = Some((
                                                        book.id,
                                                        book.name.clone(),
                                                        book.info.clone(),
                                                    ));
                                                    self.songbook_confirm_delete = 0;
                                                }
                                                if ui
                                                    .button("📤 Експортувати вибране...")
                                                    .clicked()
                                                {
                                                    self.selected_songbook = book.id;
                                                    export = true;
                                                }
                                                if ui.button("🗑 Видалити").clicked() {
                                                    self.songbook_confirm_delete = book.id;
                                                }
                                            });
                                            ui.add_space(10.0);
                                            if self.songbook_confirm_delete == book.id {
                                                egui::Frame::new()
                                                    .fill(visuals.error_fg_color.gamma_multiply(0.10))
                                                    .stroke(egui::Stroke::new(
                                                        1.0_f32,
                                                        visuals.error_fg_color.gamma_multiply(0.5),
                                                    ))
                                                    .corner_radius(egui::CornerRadius::same(8))
                                                    .inner_margin(egui::Margin::same(10))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Видалити «{}» разом із {} піснями?",
                                                                book.name, count
                                                            ))
                                                            .color(visuals.error_fg_color),
                                                        );
                                                        ui.horizontal(|ui| {
                                                            if ui
                                                                .button("Так, видалити")
                                                                .clicked()
                                                            {
                                                                match Songbook::delete(
                                                                    &self.db, book.id,
                                                                ) {
                                                                    Ok(()) => {
                                                                        self.selected_songbook = 0;
                                                                        self.songbook_confirm_delete = 0;
                                                                        self.songbook_edit = None;
                                                                        self.reload_songs();
                                                                        self.set_status(
                                                                            "Збірник видалено",
                                                                        );
                                                                    }
                                                                    Err(err) => self
                                                                        .set_error(
                                                                            "Не вдалося видалити збірник",
                                                                            err,
                                                                        ),
                                                                }
                                                            }
                                                            if ui.button("Скасувати").clicked() {
                                                                self.songbook_confirm_delete = 0;
                                                            }
                                                        });
                                                    });
                                            }
                                            ui.add_space(12.0);
                                            ui.label(
                                                RichText::new(
                                                    "Експорт створює файл .rpsong з усіма піснями \
                                                     вибраного збірника.",
                                                )
                                                .small()
                                                .weak(),
                                            );
                                        }
                                    } else {
                                        ui.add_space(16.0);
                                        ui.label(
                                            RichText::new("Виберіть збірник у списку ліворуч.")
                                                .weak(),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Тут з'являться його опис, експорт і редагування.",
                                            )
                                            .small()
                                            .weak(),
                                        );
                                    }
                                });
                        });
                    });

                widgets::dialog_footer(ui, |ui| {
                    if ui.button("📥 Імпортувати...").clicked() {
                        import = true;
                    }
                    if ui
                        .add_enabled(
                            self.selected_songbook > 0,
                            egui::Button::new("📤 Експортувати вибране..."),
                        )
                        .on_disabled_hover_text("Спершу виберіть збірник у списку")
                        .clicked()
                    {
                        export = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Закрити").clicked() {
                            open = false;
                        }
                    });
                });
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
    let visuals = ui.style().visuals.clone();
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Основні дані").strong());
            ui.add_space(6.0);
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
                            ui.selectable_value(
                                &mut song.songbook_id,
                                String::new(),
                                "Без збірника",
                            );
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
        ui.add_sized([94.0, 22.0], egui::Label::new(label));
        add(ui);
    });
    ui.add_space(2.0);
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
    let fill = if visuals.dark_mode {
        egui::Color32::from_rgb(34, 34, 34)
    } else {
        egui::Color32::from_rgb(249, 249, 249)
    };
    let mut action = None;

    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, ui_theme::card_stroke(visuals)))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.push_id(("song-block", index), |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (badge, _) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        badge,
                        egui::CornerRadius::same(6),
                        kind_color.gamma_multiply(0.18),
                    );
                    ui.painter().text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        match block.kind {
                            StanzaKind::Chorus | StanzaKind::ChorusWithVerse => "↻",
                            StanzaKind::Slide => "▣",
                            _ => "♪",
                        },
                        egui::FontId::proportional(14.0),
                        kind_color,
                    );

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
                        if ui
                            .small_button("🗑")
                            .on_hover_text("Видалити блок")
                            .clicked()
                        {
                            action = Some(BlockAction::Remove);
                        }
                        if ui
                            .small_button("Копія")
                            .on_hover_text("Дублювати блок")
                            .clicked()
                        {
                            action = Some(BlockAction::Duplicate);
                        }
                        if ui
                            .add_enabled(index + 1 < count, egui::Button::new("↓").small())
                            .on_hover_text("Перемістити нижче")
                            .clicked()
                        {
                            action = Some(BlockAction::MoveDown);
                        }
                        if ui
                            .add_enabled(index > 0, egui::Button::new("↑").small())
                            .on_hover_text("Перемістити вище")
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
                            .small()
                            .weak(),
                    );
                }
            });
        });
    ui.add_space(2.0);
    action
}

fn paintable_song_preview(ui: &mut egui::Ui, song: &Song, stanzas: &[String], app: &mut App) {
    let mut project_index: Option<usize> = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Слайди проєкції").strong());
        ui.label(
            RichText::new(format!("{} · натисніть ▶, щоб показати", stanzas.len()))
                .small()
                .weak(),
        );
    });
    egui::ScrollArea::vertical()
        .id_salt("song-preview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if stanzas.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("У пісні ще немає тексту.").weak());
            }
            for (index, stanza) in stanzas.iter().enumerate() {
                let mut lines = stanza.lines();
                let first = lines.next().unwrap_or_default();
                let (title, body) = if stanza_marker(first).is_some() {
                    (first.to_string(), lines.collect::<Vec<_>>().join("\n"))
                } else {
                    (format!("Слайд {}", index + 1), stanza.clone())
                };
                let response = egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        ui_theme::card_stroke(&ui.style().visuals),
                    ))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (badge, _) = ui
                                .allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                badge,
                                egui::CornerRadius::same(7),
                                ui.visuals().selection.bg_fill.gamma_multiply(0.18),
                            );
                            ui.painter().text(
                                badge.center(),
                                egui::Align2::CENTER_CENTER,
                                (index + 1).to_string(),
                                egui::FontId::proportional(12.0),
                                ui.visuals().selection.bg_fill,
                            );
                            ui.vertical(|ui| {
                                ui.label(RichText::new(title).strong().size(13.5));
                                if !body.trim().is_empty() {
                                    ui.label(
                                        RichText::new(body.trim())
                                            .font(egui::FontId::proportional(14.0)),
                                    );
                                }
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("▶")
                                        .on_hover_text("Проєктувати цей слайд")
                                        .clicked()
                                    {
                                        project_index = Some(index);
                                    }
                                },
                            );
                        });
                    })
                    .response;
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.add_space(2.0);
            }
        });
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
