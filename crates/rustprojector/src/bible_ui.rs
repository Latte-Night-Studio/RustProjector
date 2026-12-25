//! Bible browsing, search and projection.

use crate::app::{App, Tab};
use crate::bible_catalog::CatalogTranslation;
use crate::icons;
use crate::project::{Projected, TextSlide, TextStyle};
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, RichText};
use rp_core::bible::{build_verse_and_caption, BibleHistory};
use rp_core::import_export::{export_bible, import_bible};
use rp_core::{BibleSession, ScheduleItem};

impl App {
    pub fn bible_tab(&mut self, ui: &mut egui::Ui) {
        let version_name = self
            .bible_versions
            .iter()
            .find(|v| v.id == self.bible_version_id)
            .map(|v| v.name.clone())
            .unwrap_or_else(|| "Біблію не завантажено".into());
        let selected_count = self.bible_selection.len();
        let has_selection = selected_count > 0;
        let subtitle = if self.bible_versions.is_empty() {
            "Не встановлено жодного перекладу".to_string()
        } else {
            format!("{version_name} · вибрано віршів: {selected_count}")
        };

        let mut chosen_version = None;
        widgets::page_header(ui, "Біблія", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                &format!("Проєктувати ({selected_count})"),
                ButtonKind::Primary,
                has_selection,
            )
            .on_disabled_hover_text("Виберіть вірші або натисніть «Вибрати розділ»")
            .on_hover_text("Проєктувати вибрані вірші")
            .clicked()
            {
                self.project_bible_selection();
            }
            if widgets::icon_button_enabled(
                ui,
                icons::CALENDAR,
                "До розкладу",
                ButtonKind::Secondary,
                has_selection,
            )
            .on_disabled_hover_text("Виберіть вірші, щоб додати їх до розкладу")
            .clicked()
            {
                self.add_bible_to_schedule();
            }
            if widgets::icon_button(ui, icons::GLOBE, "Каталог", ButtonKind::Secondary)
                .on_hover_text("Каталог перекладів Біблії")
                .clicked()
            {
                self.bible_catalog.open = true;
                self.bible_catalog.ensure_loaded();
            }
            if !self.bible_versions.is_empty() {
                ui.add_space(4.0);
                if widgets::icon_button(ui, icons::SETTINGS, "", ButtonKind::Secondary)
                    .on_hover_text("Керування версіями Біблії")
                    .clicked()
                {
                    self.selected_bible_version = self.bible_version_id;
                    self.bible_confirm_delete = 0;
                    self.show_bible_manager = true;
                }
                if widgets::icon_button(ui, icons::DOWNLOAD, "", ButtonKind::Secondary)
                    .on_hover_text("Імпортувати файл .rpbible")
                    .clicked()
                {
                    self.import_bible_dialog();
                }
                egui::ComboBox::from_id_salt("bible-version")
                    .selected_text(version_name.clone())
                    .width(280.0)
                    .show_ui(ui, |ui| {
                        for version in &self.bible_versions {
                            if ui
                                .selectable_value(
                                    &mut self.bible_version_id,
                                    version.id,
                                    format!("{} ({})", version.name, version.abbreviation),
                                )
                                .changed()
                            {
                                chosen_version = Some(version.id);
                                self.bible_extra_sessions.clear();
                            }
                        }
                    });
                ui.label(RichText::new("Версія").weak());
            }
        });
        if let Some(id) = chosen_version {
            self.activate_bible_version(id);
        }

        ui.add_space(ui_theme::SPACE_3);

        if self.bible_versions.is_empty() {
            widgets::card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                widgets::empty_state(
                    ui,
                    icons::LIBRARY,
                    "Біблію не встановлено",
                    "Відкрийте каталог перекладів, щоб завантажити переклад, або імпортуйте файл .rpbible.",
                );
                ui.vertical_centered(|ui| {
                    if widgets::icon_button(
                        ui,
                        icons::GLOBE,
                        "Відкрити каталог перекладів...",
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        self.bible_catalog.open = true;
                        self.bible_catalog.ensure_loaded();
                    }
                    if widgets::icon_button(
                        ui,
                        icons::DOWNLOAD,
                        "Імпортувати .rpbible...",
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        self.import_bible_dialog();
                    }
                });
                ui.add_space(14.0);
            });
            return;
        }

        let Some(session) = self.bible_session.as_ref() else {
            widgets::card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add_space(ui_theme::SPACE_6);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.add_space(ui_theme::SPACE_2);
                    ui.label("Завантаження Біблії...");
                });
                ui.add_space(ui_theme::SPACE_6);
            });
            return;
        };

        let books = session.books.clone();
        let current_book_name = books
            .iter()
            .find(|b| b.book_id == self.bible_book)
            .map(|b| b.book.clone())
            .unwrap_or_else(|| "—".into());
        let max_chapter = books
            .iter()
            .find(|b| b.book_id == self.bible_book)
            .map(|b| b.chapter_count.max(1))
            .unwrap_or(1);
        let chapter = self.bible_chapter;
        let book_id = self.bible_book;

        widgets::command_bar(ui, |ui| {
            ui.label(RichText::new("Книга").weak());
            egui::ComboBox::from_id_salt("bible-book")
                .selected_text(current_book_name)
                .width(200.0)
                .show_ui(ui, |ui| {
                    for book in &books {
                        if ui
                            .selectable_value(
                                &mut self.bible_book,
                                book.book_id,
                                format!("{} (розд.: {})", book.book, book.chapter_count),
                            )
                            .clicked()
                        {
                            self.bible_chapter = 1;
                        }
                    }
                });
            ui.add_space(2.0);
            if widgets::icon_action(
                ui,
                icons::CHEVRON_LEFT,
                "Попередній розділ",
                false,
                self.bible_chapter > 1,
            )
            .clicked()
            {
                self.bible_chapter = (self.bible_chapter - 1).max(1);
            }
            ui.add(
                egui::DragValue::new(&mut self.bible_chapter)
                    .range(1..=max_chapter)
                    .prefix("Розділ "),
            );
            if widgets::icon_action(
                ui,
                icons::CHEVRON_RIGHT,
                "Наступний розділ",
                false,
                self.bible_chapter < max_chapter,
            )
            .clicked()
            {
                self.bible_chapter = (self.bible_chapter + 1).min(max_chapter);
            }
            ui.separator();
            widgets::badge(ui, &format!("Вибрано: {}", self.bible_selection.len()));
            if widgets::button(ui, "Вибрати розділ", ButtonKind::Secondary)
                .on_hover_text("Вибрати всі вірші поточного розділу")
                .clicked()
            {
                if let Some(session) = self.bible_session.as_mut() {
                    let _ = session.chapter(self.bible_book, self.bible_chapter);
                    self.bible_selection = session.preview_id_list.clone();
                }
            }
            if widgets::button_enabled(
                ui,
                "Очистити",
                ButtonKind::Subtle,
                !self.bible_selection.is_empty(),
            )
            .on_hover_text("Зняти виділення з усіх віршів")
            .clicked()
            {
                self.bible_selection.clear();
            }
        });

        ui.add_space(ui_theme::SPACE_3);

        ui.columns(2, |columns| {
            widgets::card(&mut columns[0], |ui| {
                ui.set_min_height(ui.available_height());
                let (verses, ids) = if let Some(session) = self.bible_session.as_mut() {
                    let verses = session.chapter(book_id, chapter);
                    (verses, session.preview_id_list.clone())
                } else {
                    (Vec::new(), Vec::new())
                };
                widgets::section_header(
                    ui,
                    &format!("Розділ {chapter}"),
                    &format!("{} віршів", verses.len()),
                );
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("bible-verses")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if verses.is_empty() {
                            widgets::empty_state(
                                ui,
                                icons::LIBRARY,
                                "Немає віршів",
                                "У цьому розділі немає віршів.",
                            );
                        }
                        for (index, verse) in verses.iter().enumerate() {
                            let id = ids.get(index).cloned().unwrap_or_default();
                            let selected = self.bible_selection.contains(&id);
                            let response = ui.selectable_label(selected, verse);
                            if response.clicked() {
                                toggle_selection(&mut self.bible_selection, id);
                            }
                        }
                    });
            });

            widgets::card(&mut columns[1], |ui| {
                ui.set_min_height(ui.available_height());
                let result_count = self.bible_results.len();
                let search_meta = if result_count > 0 {
                    format!("{result_count} результатів")
                } else {
                    String::new()
                };
                widgets::section_header(ui, "Пошук", &search_meta);
                ui.add_space(ui_theme::SPACE_2);
                let mut add_id: Option<String> = None;
                egui::ScrollArea::vertical()
                    .id_salt("bible-search-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let response = widgets::search_field(
                        ui,
                        &mut self.bible_search,
                        "слово або фраза",
                        260.0,
                    );
                    let search = widgets::icon_button(
                        ui,
                        icons::SEARCH,
                        "Знайти",
                        ButtonKind::Secondary,
                    )
                    .clicked()
                        || (response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if search {
                        self.run_bible_search();
                    }
                });
                ui.add_space(ui_theme::SPACE_1);
                ui.horizontal(|ui| {
                    if widgets::toggle_chip(
                        ui,
                        None,
                        "Усі слова",
                        self.bible_all_words,
                        true,
                        "Шукати всі слова в будь-якому порядку",
                    )
                    .clicked()
                    {
                        self.bible_all_words = !self.bible_all_words;
                    }
                    if widgets::toggle_chip(
                        ui,
                        None,
                        "Лише поточний розділ",
                        self.bible_scope_current,
                        true,
                        "Обмежити пошук поточним розділом",
                    )
                    .clicked()
                    {
                        self.bible_scope_current = !self.bible_scope_current;
                    }
                });
                ui.add_space(ui_theme::SPACE_1);
                ui.separator();
                ui.add_space(ui_theme::SPACE_1);

                if self.bible_results.is_empty() {
                    let query = self.bible_search.trim();
                    if query.is_empty() {
                        widgets::empty_state(
                            ui,
                            icons::SEARCH,
                            "Пошук по Біблії",
                            "Введіть слово або фразу та натисніть «Знайти». Натисніть на результат, щоб додати вірш до вибраного.",
                        );
                    } else {
                        widgets::empty_state(
                            ui,
                            icons::SEARCH,
                            "Нічого не знайдено",
                            "Спробуйте змінити запит або вимкнути обмеження пошуку.",
                        );
                    }
                }
                for result in &self.bible_results {
                    let label = format!(
                        "{} {}:{}  {}",
                        result.book, result.chapter, result.verse, result.verse_text
                    );
                    if ui.selectable_label(false, label).clicked() {
                        add_id = Some(result.verse_id.clone());
                    }
                }
                    });
                if let Some(id) = add_id {
                    if let Some(session) = self.bible_session.as_ref() {
                        if let Some((book, chapter, _)) = session.verse_ref(&id) {
                            if let Some(book_row) = session.books.iter().find(|b| b.book == book) {
                                self.bible_book = book_row.book_id;
                            }
                            self.bible_chapter = chapter;
                        }
                    }
                    toggle_selection(&mut self.bible_selection, id);
                }
            });
        });
    }

    fn run_bible_search(&mut self) {
        let query = self.bible_search.trim().to_string();
        if query.is_empty() {
            self.bible_results.clear();
            return;
        }
        let Some(pattern) = rp_core::bible::search_pattern(&query, self.bible_all_words) else {
            self.bible_results.clear();
            return;
        };
        let book = self.bible_scope_current.then_some(self.bible_book);
        let chapter = self.bible_scope_current.then_some(self.bible_chapter);
        let Some(session) = self.bible_session.as_ref() else {
            return;
        };
        self.bible_results = session.search(self.bible_all_words, &pattern, book, chapter);
        self.set_status(format!(
            "Пошук у Біблії: результатів — {}",
            self.bible_results.len()
        ));
    }

    pub fn project_bible_selection(&mut self) {
        if self.bible_selection.is_empty() {
            self.set_error(
                "Нічого проєктувати",
                "спершу виберіть один або кілька віршів",
            );
            return;
        }
        let verse_ids = self.bible_selection.join(",");
        self.project_bible_ids(&verse_ids, "");
    }

    /// Project a comma separated list of verse ids, used by the schedule too.
    pub fn project_bible_ids(&mut self, verse_ids: &str, source_hint: &str) {
        let Some(session) = self.bible_session.clone() else {
            self.set_error("Нічого проєктувати", "версію Біблії не завантажено");
            return;
        };
        let verse_ids = verse_ids.to_string();
        let (primary_text, primary_caption) = build_verse_and_caption(
            &session.verses,
            &session.books,
            &session.version.abbreviation,
            &verse_ids,
            self.theme.bible.use_abbriviations,
        );

        let mut text_parts: Vec<String> = Vec::new();
        let mut captions: Vec<String> = Vec::new();
        if !primary_text.trim().is_empty() {
            text_parts.push(primary_text);
        }
        if !primary_caption.trim().is_empty() {
            captions.push(primary_caption);
        }

        let extra_versions = [
            self.settings.bible_sets.secondary_bible.clone(),
            self.settings.bible_sets.trinary_bible.clone(),
        ];
        for version_id in extra_versions {
            let Ok(id) = version_id.parse::<i64>() else {
                continue;
            };
            if id == session.version.id {
                continue;
            }
            if !self.bible_extra_sessions.contains_key(&id) {
                match BibleSession::load(&self.db, id) {
                    Ok(Some(extra)) => {
                        self.bible_extra_sessions.insert(id, extra);
                    }
                    Ok(None) => continue,
                    Err(err) => {
                        self.set_error("Не вдалося завантажити додаткову версію Біблії", err);
                        continue;
                    }
                }
            }
            if let Some(extra) = self.bible_extra_sessions.get(&id) {
                let (text, caption) = build_verse_and_caption(
                    &extra.verses,
                    &extra.books,
                    &extra.version.abbreviation,
                    &verse_ids,
                    self.theme.bible.use_abbriviations,
                );
                if !text.trim().is_empty() && !text_parts.contains(&text) {
                    text_parts.push(text);
                    if !caption.trim().is_empty() {
                        captions.push(caption);
                    }
                }
            }
        }

        let mut text = text_parts.join("\n\n");
        if text.trim().is_empty() {
            text = format!(
                "Вибраних віршів ({}) не знайдено в цій версії Біблії.",
                verse_ids
            );
        }
        let caption = captions
            .into_iter()
            .filter(|caption| !caption.trim().is_empty())
            .collect::<Vec<_>>()
            .join("  •  ");

        let sets = &self.theme.bible;
        let style = TextStyle {
            font: sets.text_font.clone(),
            color: sets.text_color,
            align_h: sets.text_alignment_h,
            align_v: sets.text_alignment_v,
            screen_use: sets.screen_use,
            screen_position: sets.screen_position,
            shadow: sets.use_shadow,
            caption_font: sets.caption_font.clone(),
            caption_color: sets.caption_color,
            caption_align_h: sets.caption_alignment,
            caption_at_top: sets.caption_position == 0,
            info_font: sets.caption_font.clone(),
            info_color: sets.caption_color,
            info_at_top: true,
            ending_font: sets.caption_font.clone(),
            ending_color: sets.caption_color,
            ending_at_top: false,
            background: if sets.use_background {
                sets.background.clone()
            } else {
                None
            },
        };

        let source = if source_hint.trim().is_empty() {
            format!("Біблія — {caption}")
        } else {
            format!("Біблія — {source_hint}")
        };
        self.start_presentation(
            source,
            vec![Projected::Text(TextSlide {
                text,
                caption: caption.clone(),
                corner_left: String::new(),
                corner_right: String::new(),
                ending: String::new(),
                style,
                label: caption,
            })],
            0,
        );
    }

    pub fn add_bible_to_schedule(&mut self) {
        if self.bible_selection.is_empty() {
            self.set_error(
                "Не вдалося додати до розкладу",
                "спершу виберіть один або кілька віршів",
            );
            return;
        }
        let Some(session) = self.bible_session.as_ref() else {
            return;
        };
        let ids = self.bible_selection.join(",");
        let (_, caption) = build_verse_and_caption(
            &session.verses,
            &session.books,
            &session.version.abbreviation,
            &ids,
            self.theme.bible.use_abbriviations,
        );
        self.schedule.push(ScheduleItem::from_bible(BibleHistory {
            verse_ids: ids,
            caption_long: caption.clone(),
            caption,
        }));
        self.selected_schedule = self.schedule.len().saturating_sub(1);
        self.set_status("Вірші додано до розкладу");
    }

    pub fn bible_manager_window(&mut self, ctx: &egui::Context) {
        if !self.show_bible_manager {
            return;
        }
        let mut open = self.show_bible_manager;
        let mut import = false;
        let mut catalog = false;
        let mut export = None;
        let mut open_version = None;
        let mut delete_version = None;
        let visuals = ctx.style().visuals.clone();
        let width = widgets::dialog_width(ctx, 860.0);
        let height = widgets::dialog_height(ctx, 640.0);
        let versions = self.bible_versions.clone();
        let query = self.bible_manage_search.trim().to_lowercase();
        let selected = self.selected_bible_version;

        egui::Modal::new(egui::Id::new("bible-manager-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                if widgets::dialog_header(
                    ui,
                    icons::LIBRARY,
                    "Версії Біблії",
                    &format!(
                        "{} версій · виберіть версію для експорту та керування",
                        versions.len()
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
                                    &mut self.bible_manage_search,
                                    "Пошук версії",
                                    ui.available_width(),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                egui::ScrollArea::vertical()
                                    .id_salt("bible-manager-list")
                                    .max_height((body_height - 84.0).max(120.0))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let mut shown = 0;
                                        for version in &versions {
                                            if !query.is_empty()
                                                && !version.name.to_lowercase().contains(&query)
                                                && !version
                                                    .abbreviation
                                                    .to_lowercase()
                                                    .contains(&query)
                                            {
                                                continue;
                                            }
                                            shown += 1;
                                            let active = version.id == self.bible_version_id;
                                            let subtitle = if active {
                                                format!(
                                                    "{} · активна",
                                                    if version.abbreviation.trim().is_empty() {
                                                        "—"
                                                    } else {
                                                        version.abbreviation.as_str()
                                                    }
                                                )
                                            } else if version.abbreviation.trim().is_empty() {
                                                "Без скорочення".to_string()
                                            } else {
                                                version.abbreviation.clone()
                                            };
                                            if widgets::list_row(
                                                ui,
                                                ("bible-version-row", version.id),
                                                Some(icons::LIBRARY),
                                                &version.name,
                                                &subtitle,
                                                version.id == selected,
                                                |_| {},
                                            )
                                            .clicked()
                                            {
                                                self.selected_bible_version = version.id;
                                                self.bible_confirm_delete = 0;
                                            }
                                        }
                                        if shown == 0 {
                                            widgets::empty_state(
                                                ui,
                                                icons::LIBRARY,
                                                if versions.is_empty() {
                                                    "Версій Біблії ще немає"
                                                } else {
                                                    "Нічого не знайдено"
                                                },
                                                if versions.is_empty() {
                                                    "Імпортуйте .rpbible або відкрийте каталог перекладів."
                                                } else {
                                                    "Спробуйте змінити пошуковий запит."
                                                },
                                            );
                                        }
                                    });
                            });

                            let selected_version = versions
                                .iter()
                                .find(|version| version.id == self.selected_bible_version)
                                .cloned();
                            widgets::card(&mut columns[1], |ui| {
                                ui.set_min_height(body_height - 24.0);
                                let Some(version) = selected_version else {
                                    widgets::empty_state(
                                        ui,
                                        icons::LIBRARY,
                                        "Версію не вибрано",
                                        "Виберіть версію Біблії у списку ліворуч, щоб відкрити її, експортувати або видалити.",
                                    );
                                    return;
                                };
                                let active = version.id == self.bible_version_id;
                                widgets::section_header(
                                    ui,
                                    &version.name,
                                    if active { "Активна" } else { "" },
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Скорочення: {}{}",
                                        if version.abbreviation.trim().is_empty() {
                                            "—"
                                        } else {
                                            &version.abbreviation
                                        },
                                        if version.right_to_left {
                                            " · справа наліво"
                                        } else {
                                            ""
                                        }
                                    ))
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                                ui.add_space(ui_theme::SPACE_2);
                                ui.label(if version.information.trim().is_empty() {
                                    "Опис не вказано."
                                } else {
                                    version.information.trim()
                                });
                                ui.add_space(ui_theme::SPACE_2);
                                ui.separator();
                                ui.add_space(ui_theme::SPACE_2);

                                ui.horizontal_wrapped(|ui| {
                                    if widgets::icon_button_enabled(
                                        ui,
                                        icons::CHECK,
                                        "Відкрити в Біблії",
                                        ButtonKind::Secondary,
                                        !active,
                                    )
                                    .on_disabled_hover_text("Ця версія вже активна")
                                    .clicked()
                                    {
                                        open_version = Some(version.id);
                                    }
                                    if widgets::icon_button(
                                        ui,
                                        icons::DELETE,
                                        "Видалити",
                                        ButtonKind::Danger,
                                    )
                                    .clicked()
                                    {
                                        self.bible_confirm_delete = version.id;
                                    }
                                });
                                if self.bible_confirm_delete == version.id {
                                    ui.add_space(ui_theme::SPACE_2);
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
                                                    "Видалити версію «{}» без можливості \
                                                     відновлення?",
                                                    version.name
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
                                                    delete_version = Some(version.id);
                                                }
                                                if widgets::button(
                                                    ui,
                                                    "Скасувати",
                                                    ButtonKind::Secondary,
                                                )
                                                .clicked()
                                                {
                                                    self.bible_confirm_delete = 0;
                                                }
                                            });
                                        });
                                }
                                ui.add_space(ui_theme::SPACE_3);
                                ui.label(
                                    RichText::new(
                                        "Експорт створює файл .rpbible з текстом вибраної \
                                         версії.",
                                    )
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                            });
                        });
                    });

                widgets::dialog_footer_split(
                    ui,
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::DOWNLOAD,
                            "Імпортувати .rpbible…",
                            ButtonKind::Subtle,
                        )
                        .clicked()
                        {
                            import = true;
                        }
                        if widgets::icon_button(
                            ui,
                            icons::GLOBE,
                            "Каталог перекладів…",
                            ButtonKind::Subtle,
                        )
                        .clicked()
                        {
                            catalog = true;
                        }
                        if widgets::icon_button_enabled(
                            ui,
                            icons::UPLOAD,
                            "Експортувати вибране…",
                            ButtonKind::Subtle,
                            self.selected_bible_version > 0,
                        )
                        .on_disabled_hover_text("Спершу виберіть версію у списку")
                        .clicked()
                        {
                            export = Some(self.selected_bible_version);
                        }
                    },
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::CHECK,
                            "Закрити",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            open = false;
                        }
                    },
                );
            });

        if let Some(id) = open_version {
            self.activate_bible_version(id);
            self.selected_bible_version = id;
            self.tab = Tab::Bible;
            self.set_status("Версію Біблії відкрито");
            open = false;
        }
        if let Some(id) = export {
            self.export_bible_dialog(id);
        }
        if import {
            self.import_bible_dialog();
        }
        if catalog {
            self.bible_catalog.open = true;
            self.bible_catalog.ensure_loaded();
            open = false;
        }
        if let Some(id) = delete_version {
            match rp_core::BibleVersion::delete(&self.db, id) {
                Ok(()) => {
                    self.bible_extra_sessions.clear();
                    self.bible_confirm_delete = 0;
                    if self.selected_bible_version == id {
                        self.selected_bible_version = 0;
                    }
                    self.reload_bible_versions();
                    if self.bible_version_id == id {
                        self.bible_version_id = 0;
                        self.bible_session = None;
                    }
                    // The stored primary may still point at the deleted id;
                    // normalize it to an installed version (or `none`) so the
                    // remote API and a restart agree with the desktop.
                    self.sync_bible_primary_from_settings();
                    self.set_status("Версію Біблії видалено");
                }
                Err(err) => self.set_error("Не вдалося видалити версію Біблії", err),
            }
        }
        self.show_bible_manager = open;
    }

    pub fn bible_catalog_window(&mut self, ctx: &egui::Context) {
        if !self.bible_catalog.open {
            return;
        }
        self.bible_catalog.ensure_loaded();

        let visuals = ctx.style().visuals.clone();
        let width = widgets::dialog_width(ctx, 860.0);
        let height = widgets::dialog_height(ctx, 660.0);

        let translations: Vec<CatalogTranslation> =
            self.bible_catalog.filtered().cloned().collect();
        if let Some(first) = translations.first() {
            let selected_visible = self
                .bible_catalog
                .selected
                .as_deref()
                .is_some_and(|slug| translations.iter().any(|item| item.slug == slug));
            if !selected_visible {
                self.bible_catalog.selected = Some(first.slug.clone());
            }
        }
        let total = self.bible_catalog.translations.len();
        let languages = self.bible_catalog.languages.clone();
        let list_error = self.bible_catalog.list_error.clone();
        let download_error = self.bible_catalog.download_error.clone();
        let loading = self.bible_catalog.loading_list;
        let busy = self.bible_catalog.is_busy();
        let downloading_slug = self
            .bible_catalog
            .downloading
            .as_ref()
            .map(|translation| translation.slug.clone());
        let downloading_name = self
            .bible_catalog
            .downloading
            .as_ref()
            .map(|translation| translation.name.clone());
        let stage = self.bible_catalog.stage.clone();
        let elapsed = self
            .bible_catalog
            .download_started
            .map(|started| started.elapsed().as_secs())
            .unwrap_or(0);
        let last_imported = self.bible_catalog.last_imported.clone();
        let language_filter = self.bible_catalog.language_filter.clone();
        let installed: Vec<String> = self
            .bible_versions
            .iter()
            .map(|version| version.abbreviation.to_uppercase())
            .collect();

        let mut open = true;
        let mut refresh = false;
        let mut download: Option<CatalogTranslation> = None;

        egui::Modal::new(egui::Id::new("bible-catalog-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                let subtitle = if total == 0 && loading {
                    "завантаження списку перекладів · джерело bolls.life".to_string()
                } else {
                    format!("{total} перекладів · джерело bolls.life")
                };
                if widgets::dialog_header(ui, icons::GLOBE, "Каталог перекладів Біблії", &subtitle)
                {
                    open = false;
                }

                let body_height = (height - 132.0).max(180.0);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_height(body_height);

                        widgets::command_bar(ui, |ui| {
                            widgets::search_field(
                                ui,
                                &mut self.bible_catalog.search,
                                "Пошук перекладу або коду",
                                250.0,
                            );
                            ui.label(RichText::new("Мова").weak());
                            egui::ComboBox::from_id_salt("bible-catalog-language")
                                .selected_text(if language_filter.is_empty() {
                                    "Усі мови".to_string()
                                } else {
                                    language_filter.clone()
                                })
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(language_filter.is_empty(), "Усі мови")
                                        .clicked()
                                    {
                                        self.bible_catalog.choose_language(String::new());
                                    }
                                    for language in &languages {
                                        if ui
                                            .selectable_label(
                                                language_filter == *language,
                                                language,
                                            )
                                            .clicked()
                                        {
                                            self.bible_catalog.choose_language(language.clone());
                                        }
                                    }
                                });
                            if loading {
                                ui.spinner();
                                ui.label(RichText::new("Оновлення списку…").weak());
                            } else {
                                widgets::badge(
                                    ui,
                                    &format!("Показано {} із {}", translations.len(), total),
                                );
                            }
                        });

                        if let Some(error) = &list_error {
                            ui.add_space(ui_theme::SPACE_2);
                            widgets::notice(
                                ui,
                                widgets::NoticeKind::Error,
                                &format!("Каталог недоступний: {error}"),
                            );
                        }
                        if let Some(error) = &download_error {
                            ui.add_space(ui_theme::SPACE_2);
                            widgets::notice(
                                ui,
                                widgets::NoticeKind::Error,
                                &format!("Не вдалося завантажити переклад: {error}"),
                            );
                        }
                        if let (Some(name), Some(_)) = (&downloading_name, &downloading_slug) {
                            ui.add_space(ui_theme::SPACE_2);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(format!(
                                        "Завантаження «{name}»: {stage} ({elapsed} с)"
                                    ))
                                    .size(ui_theme::CAPTION_SIZE),
                                );
                            });
                        }

                        ui.add_space(ui_theme::SPACE_2);
                        widgets::notice(
                            ui,
                            widgets::NoticeKind::Warning,
                            "Тексти завантажуються з bolls.life. Права на кожен переклад \
                             належать його видавцю: використовуйте файли для локального \
                             служіння, а для публічного розповсюдження потрібен дозвіл \
                             правовласника.",
                        );

                        ui.add_space(ui_theme::SPACE_2);
                        let list_height = (ui.available_height() - 12.0).max(90.0);

                        if total == 0 && loading {
                            ui.vertical_centered(|ui| {
                                ui.add_space(40.0);
                                ui.spinner();
                                ui.label("Завантаження каталогу bolls.life...");
                            });
                            return;
                        }

                        ui.columns(2, |columns| {
                            columns[0].set_width(360.0);
                            widgets::inset(&mut columns[0], |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .id_salt("bible-catalog-list")
                                    .max_height(list_height)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if translations.is_empty() {
                                            widgets::empty_state(
                                                ui,
                                                icons::SEARCH,
                                                if total == 0 {
                                                    "Каталог порожній"
                                                } else {
                                                    "Нічого не знайдено"
                                                },
                                                if total == 0 {
                                                    "Натисніть «Оновити список», щоб \
                                                     завантажити каталог."
                                                } else {
                                                    "Змініть пошуковий запит або виберіть іншу мову."
                                                },
                                            );
                                            return;
                                        }
                                        for translation in &translations {
                                            let is_selected =
                                                self.bible_catalog.selected.as_deref()
                                                    == Some(translation.slug.as_str());
                                            let is_installed =
                                                installed.iter().any(|abbreviation| {
                                                    abbreviation
                                                        .eq_ignore_ascii_case(&translation.slug)
                                                });
                                            let subtitle = if language_filter.is_empty()
                                                && !translation.language.trim().is_empty()
                                            {
                                                format!(
                                                    "{} · {}",
                                                    translation.slug, translation.language
                                                )
                                            } else {
                                                translation.slug.clone()
                                            };
                                            if widgets::list_row(
                                                ui,
                                                ("bible-catalog-row", &translation.slug),
                                                Some(icons::LIBRARY),
                                                &translation.name,
                                                &subtitle,
                                                is_selected,
                                                |ui| {
                                                    if is_installed {
                                                        widgets::badge(ui, "встановлено");
                                                    }
                                                },
                                            )
                                            .clicked()
                                                && self.bible_catalog.selected.as_deref()
                                                    != Some(translation.slug.as_str())
                                            {
                                                self.bible_catalog.selected =
                                                    Some(translation.slug.clone());
                                                self.bible_catalog.download_error = None;
                                                self.bible_catalog.last_imported = None;
                                            }
                                        }
                                    });
                            });

                            let selected_translation =
                                self.bible_catalog.selected_translation().cloned();
                            widgets::card(&mut columns[1], |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .id_salt("bible-catalog-details")
                                    .max_height(list_height)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let Some(translation) = selected_translation else {
                                            widgets::empty_state(
                                                ui,
                                                icons::LIBRARY,
                                                "Переклад не вибрано",
                                                "Виберіть переклад у списку ліворуч, щоб \
                                                 переглянути деталі та завантажити його.",
                                            );
                                            return;
                                        };
                                        let is_installed =
                                            installed.iter().any(|abbreviation| {
                                                abbreviation
                                                    .eq_ignore_ascii_case(&translation.slug)
                                            });
                                        widgets::section_header(
                                            ui,
                                            &translation.name,
                                            if is_installed { "встановлено" } else { "" },
                                        );
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Код: {} · Мова: {}",
                                                translation.slug,
                                                if translation.language.trim().is_empty() {
                                                    "не вказана"
                                                } else {
                                                    &translation.language
                                                }
                                            ))
                                            .size(ui_theme::CAPTION_SIZE)
                                            .weak(),
                                        );
                                        let success = ui_theme::success(&visuals);
                                        if is_installed {
                                            ui.add_space(ui_theme::SPACE_2);
                                            ui.horizontal(|ui| {
                                                ui.label(icons::CHECK.rich(14.0).color(success));
                                                ui.label(
                                                    RichText::new("Вже встановлено у програмі")
                                                        .color(success)
                                                        .size(ui_theme::CAPTION_SIZE)
                                                        .strong(),
                                                );
                                            });
                                        }
                                        if last_imported.as_deref()
                                            == Some(translation.slug.as_str())
                                        {
                                            ui.add_space(ui_theme::SPACE_1);
                                            ui.horizontal(|ui| {
                                                ui.label(icons::CHECK.rich(14.0).color(success));
                                                ui.label(
                                                    RichText::new(
                                                        "Біблію додано до програми та відкрито.",
                                                    )
                                                    .color(success)
                                                    .size(ui_theme::CAPTION_SIZE),
                                                );
                                            });
                                        }
                                        ui.add_space(ui_theme::SPACE_3);
                                        ui.separator();
                                        ui.add_space(ui_theme::SPACE_3);

                                        let is_downloading = downloading_slug.as_deref()
                                            == Some(translation.slug.as_str());
                                        if is_downloading {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(format!("Завантаження… ({elapsed} с)"));
                                            });
                                        } else {
                                            if widgets::icon_button_enabled(
                                                ui,
                                                icons::DOWNLOAD,
                                                if is_installed {
                                                    "Завантажити ще раз"
                                                } else {
                                                    "Завантажити"
                                                },
                                                ButtonKind::Primary,
                                                !busy,
                                            )
                                            .on_disabled_hover_text(
                                                "Зачекайте завершення поточного завантаження",
                                            )
                                            .clicked()
                                            {
                                                download = Some(translation.clone());
                                            }
                                            if busy {
                                                ui.add_space(ui_theme::SPACE_1);
                                                ui.label(
                                                    RichText::new(
                                                        "Зачекайте, триває інше завантаження.",
                                                    )
                                                    .size(ui_theme::CAPTION_SIZE)
                                                    .weak(),
                                                );
                                            }
                                        }

                                        ui.add_space(ui_theme::SPACE_3);
                                        ui.label(
                                            RichText::new(
                                                "Переклад завантажується повністю одним файлом \
                                                 (близько 8–10 МБ), очищається від HTML і одразу \
                                                 додається до списку версій Біблії.",
                                            )
                                            .size(ui_theme::CAPTION_SIZE)
                                            .weak(),
                                        );
                                        ui.add_space(ui_theme::SPACE_2);
                                        ui.label(
                                            RichText::new(
                                                "Після завершення переклад стане активним. Права \
                                                 на текст належать видавцю перекладу; перевірте \
                                                 умови використання перед розповсюдженням файлу.",
                                            )
                                            .size(ui_theme::CAPTION_SIZE)
                                            .weak(),
                                        );
                                    });
                            });
                        });
                    });

                widgets::dialog_footer_split(
                    ui,
                    |ui| {
                        if widgets::icon_button_enabled(
                            ui,
                            icons::REFRESH,
                            "Оновити список",
                            ButtonKind::Subtle,
                            !busy,
                        )
                        .on_disabled_hover_text("Зачекайте завершення поточного завантаження")
                        .clicked()
                        {
                            refresh = true;
                        }
                        ui.label(
                            RichText::new(format!(
                                "Джерело: bolls.life · перекладів: {total}"
                            ))
                            .size(ui_theme::CAPTION_SIZE)
                            .weak(),
                        );
                    },
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::CHECK,
                            "Закрити",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            open = false;
                        }
                    },
                );
            });

        if let Some(translation) = download {
            self.bible_catalog
                .start_download(self.db.path().to_path_buf(), translation);
        }
        if refresh {
            self.bible_catalog.refresh();
        }
        self.bible_catalog.open = open;
    }

    pub fn import_bible_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Біблія RustProjector", &[rp_core::BIBLE_EXTENSION])
            .add_filter("Усі файли", &["*"])
            .pick_file()
        else {
            return;
        };
        match import_bible(&self.db, &path) {
            Ok(id) => {
                self.bible_extra_sessions.clear();
                self.reload_bible_versions();
                self.selected_bible_version = id;
                self.bible_confirm_delete = 0;
                self.activate_bible_version(id);
                self.set_status(format!("Біблію імпортовано з {}", path.display()));
            }
            Err(err) => self.set_error("Не вдалося імпортувати Біблію", err),
        }
    }

    pub fn export_bible_dialog(&mut self, version_id: i64) {
        if version_id <= 0 {
            self.set_error("Не вдалося експортувати Біблію", "версію Біблії не вибрано");
            return;
        }
        let name = self
            .bible_versions
            .iter()
            .find(|v| v.id == version_id)
            .map(|v| format!("{}.{}", v.name, rp_core::BIBLE_EXTENSION))
            .unwrap_or_else(|| format!("bible.{}", rp_core::BIBLE_EXTENSION));
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Біблія RustProjector", &[rp_core::BIBLE_EXTENSION])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        match export_bible(&self.db, version_id, &path) {
            Ok(()) => self.set_status(format!("Біблію експортовано до {}", path.display())),
            Err(err) => self.set_error("Не вдалося експортувати Біблію", err),
        }
    }
}

fn toggle_selection(selection: &mut Vec<String>, id: String) {
    if id.trim().is_empty() {
        return;
    }
    if let Some(position) = selection.iter().position(|existing| *existing == id) {
        selection.remove(position);
    } else {
        selection.push(id);
    }
}
