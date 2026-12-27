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

#[derive(Debug, Clone, Copy, PartialEq)]
struct SearchRowLayout {
    fit_title: bool,
    fit_find_label: bool,
    fit_badge: bool,
    field_width: f32,
}

/// Fits the search controls on one row. When the full row does not fit, the
/// title moves into the field placeholder, «Знайти» collapses to its icon and
/// the results badge is dropped if the field would become too narrow.
fn search_row_layout(
    content_width: f32,
    title_width: f32,
    find_full_width: f32,
    find_icon_width: f32,
    all_words_width: f32,
    scope_width: f32,
    badge_width: Option<f32>,
) -> SearchRowLayout {
    const GAP: f32 = 6.0;
    const FIELD_WIDTH: f32 = 180.0;
    // The field adds a clear button once it contains text.
    const FIELD_GROWTH: f32 = 4.0;
    const SLACK: f32 = 4.0;
    // Search fields narrower than this render wider than asked (the inner
    // text edit has a minimum width).
    const MIN_FULL_FIELD: f32 = 150.0;
    const MIN_COMPACT_FIELD: f32 = 140.0;
    let full_chrome = title_width
        + find_full_width
        + all_words_width
        + scope_width
        + 4.0 * GAP
        + badge_width.map(|w| GAP + w).unwrap_or(0.0);
    let full_field = content_width - SLACK - full_chrome - FIELD_GROWTH;
    if full_field >= MIN_FULL_FIELD {
        return SearchRowLayout {
            fit_title: true,
            fit_find_label: true,
            fit_badge: badge_width.is_some(),
            field_width: full_field.min(FIELD_WIDTH),
        };
    }
    let chips = find_icon_width + all_words_width + scope_width;
    let field_with_badge =
        badge_width.map(|w| content_width - SLACK - (chips + w) - 4.0 * GAP - FIELD_GROWTH);
    match field_with_badge {
        Some(width) if width >= MIN_COMPACT_FIELD => SearchRowLayout {
            fit_title: false,
            fit_find_label: false,
            fit_badge: true,
            field_width: width,
        },
        _ => SearchRowLayout {
            fit_title: false,
            fit_find_label: false,
            fit_badge: false,
            field_width: content_width - SLACK - chips - 3.0 * GAP - FIELD_GROWTH,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SearchPopupGeometry {
    anchor: egui::Pos2,
    width: f32,
    max_height: f32,
}

/// Places the results popup directly above the search bar, spanning the
/// reading pane and never rising above the top of the verse card.
fn search_popup_geometry(
    right_rect: egui::Rect,
    search_rect: egui::Rect,
    verses_rect: egui::Rect,
) -> SearchPopupGeometry {
    let gap = ui_theme::SPACE_2;
    SearchPopupGeometry {
        anchor: egui::pos2(right_rect.right(), search_rect.top() - gap),
        width: right_rect.width(),
        max_height: (search_rect.top() - gap - verses_rect.top()).max(120.0),
    }
}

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

        let mut chosen_version = None;
        widgets::page_header(ui, "Біблія", "", |ui| {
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
        let book_id = self.bible_book;
        let chapter = self.bible_chapter;
        let verse_view = (self.bible_version_id, book_id, chapter);
        let previous_view = self.bible_verse_view;
        let reveal_verse = self.bible_reveal_verse.take();
        // A search result brings its own verse into view, so only reset to the
        // top when the passage was changed by picking a book or a chapter.
        let reset_verse_scroll = reveal_verse.is_none() && previous_view != Some(verse_view);
        let scroll_books = reveal_verse.is_some()
            && previous_view.map(|(_, previous_book, _)| previous_book) != Some(book_id);
        let scroll_chapters = reveal_verse.is_some()
            && previous_view
                .map(|(_, previous_book, previous_chapter)| (previous_book, previous_chapter))
                != Some((book_id, chapter));
        self.bible_verse_view = Some(verse_view);
        let max_chapter = books
            .iter()
            .find(|b| b.book_id == book_id)
            .map(|b| b.chapter_count.max(1))
            .unwrap_or(1);

        // Load the current chapter once per frame so the verse list, the
        // "select chapter" action and search results all agree.
        let (verses, verse_ids) = if let Some(session) = self.bible_session.as_mut() {
            let verses = session.chapter(book_id, chapter);
            (verses, session.preview_id_list.clone())
        } else {
            (Vec::new(), Vec::new())
        };

        let mut chosen_book = None;
        let mut chosen_chapter = None;
        let mut toggled_verse = None;
        let mut select_chapter = false;
        let mut clear_selection = false;
        let mut run_search = false;

        // Three columns: books, chapters and the reading pane. The reading
        // pane is split vertically into controls, verses and search.
        let area = ui.available_rect_before_wrap();
        let gap = ui_theme::SPACE_3;
        let wall = area.width();
        let hall = area.height();
        let books_width = (wall * 0.19).clamp(180.0, 230.0);
        let chapters_width = (wall * 0.22).clamp(190.0, 280.0);
        let books_rect = egui::Rect::from_min_size(area.min, egui::vec2(books_width, hall));
        let chapters_rect = egui::Rect::from_min_size(
            egui::pos2(books_rect.right() + gap, area.top()),
            egui::vec2(chapters_width, hall),
        );
        let right_left = chapters_rect.right() + gap;
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(right_left, area.top()),
            egui::pos2(area.right().max(right_left), area.bottom()),
        );
        let controls_height = 48.0_f32.min(hall);
        let controls_rect = egui::Rect::from_min_size(
            right_rect.min,
            egui::vec2(right_rect.width(), controls_height),
        );
        // The search bar is a single row; results open in a popup above it.
        let search_height = 62.0_f32.min((hall - controls_height - 2.0 * gap).max(0.0));
        let search_rect = egui::Rect::from_min_max(
            egui::pos2(right_rect.left(), right_rect.bottom() - search_height),
            right_rect.max,
        );
        let verses_rect = egui::Rect::from_min_max(
            egui::pos2(right_rect.left(), controls_rect.bottom() + gap),
            egui::pos2(right_rect.right(), search_rect.top() - gap),
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("bible-books-pane")
                .max_rect(books_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                widgets::card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    widgets::section_header(ui, "Книги", &books.len().to_string());
                    ui.add_space(ui_theme::SPACE_2);
                    egui::ScrollArea::vertical()
                        .id_salt("bible-books-list")
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for book in &books {
                                let response = bible_book_row(ui, book, book.book_id == book_id);
                                if book.book_id == book_id && scroll_books {
                                    response.scroll_to_me(Some(egui::Align::Center));
                                }
                                if response.clicked() {
                                    chosen_book = Some(book.book_id);
                                }
                            }
                        });
                });
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("bible-chapters-pane")
                .max_rect(chapters_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                widgets::card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    widgets::section_header(ui, "Розділи", &max_chapter.to_string());
                    ui.add_space(ui_theme::SPACE_2);
                    egui::ScrollArea::vertical()
                        .id_salt(("bible-chapters-list", book_id))
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            ui.horizontal_wrapped(|ui| {
                                for ch in 1..=max_chapter {
                                    let response = ui.add_sized(
                                        egui::vec2(36.0, ui_theme::CONTROL_HEIGHT_SM),
                                        egui::SelectableLabel::new(
                                            ch == chapter,
                                            RichText::new(ch.to_string()).size(13.0),
                                        ),
                                    );
                                    if ch == chapter && scroll_chapters {
                                        response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if response.clicked() {
                                        chosen_chapter = Some(ch);
                                    }
                                }
                            });
                        });
                });
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("bible-controls-pane")
                .max_rect(controls_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                widgets::command_bar(ui, |ui| {
                    widgets::badge(ui, &format!("Вибрано: {selected_count}"));
                    if widgets::button(ui, "Вибрати розділ", ButtonKind::Secondary)
                        .on_hover_text("Вибрати всі вірші поточного розділу")
                        .clicked()
                    {
                        select_chapter = true;
                    }
                    if widgets::button_enabled(ui, "Очистити", ButtonKind::Subtle, has_selection)
                        .on_hover_text("Зняти виділення з усіх віршів")
                        .clicked()
                    {
                        clear_selection = true;
                    }
                });
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("bible-verses-pane")
                .max_rect(verses_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                widgets::card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    widgets::section_header(
                        ui,
                        &format!("Розділ {chapter}"),
                        &format!("{} віршів", verses.len()),
                    );
                    ui.add_space(ui_theme::SPACE_2);
                    let mut verses_scroll = egui::ScrollArea::vertical()
                        .id_salt("bible-verses")
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, false]);
                    if reset_verse_scroll {
                        verses_scroll = verses_scroll.vertical_scroll_offset(0.0);
                    }
                    verses_scroll.show(ui, |ui| {
                        if verses.is_empty() {
                            widgets::empty_state(
                                ui,
                                icons::LIBRARY,
                                "Немає віршів",
                                "У цьому розділі немає віршів.",
                            );
                        }
                        for (index, verse) in verses.iter().enumerate() {
                            let id = verse_ids.get(index).cloned().unwrap_or_default();
                            let selected = self.bible_selection.contains(&id);
                            let response = ui.selectable_label(selected, verse);
                            if reveal_verse.as_deref() == Some(id.as_str()) {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                            if response.clicked() {
                                toggled_verse = Some(id);
                            }
                        }
                    });
                });
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("bible-search-pane")
                .max_rect(search_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                widgets::command_bar(ui, |ui| {
                    let result_count = self.bible_results.len();
                    let badge_text =
                        (result_count > 0).then(|| format!("{result_count} результатів"));
                    let visuals = ui.style().visuals.clone();
                    let gap = 6.0;
                    let content_width = ui.available_width();
                    let title = "Пошук";
                    let title_width = ui.fonts(|fonts| {
                        fonts
                            .layout_no_wrap(
                                title.to_owned(),
                                egui::FontId::proportional(ui_theme::SECTION_TITLE_SIZE),
                                visuals.text_color(),
                            )
                            .size()
                            .x
                    });
                    let find_label = "Знайти";
                    let find_full_width =
                        widgets::button_width(ui, Some(icons::SEARCH), find_label);
                    let find_icon_width = widgets::button_width(ui, Some(icons::SEARCH), "");
                    let all_words_label = "Усі слова";
                    let scope_label = "Лише поточний розділ";
                    let all_words_width = widgets::toggle_chip_width(ui, None, all_words_label);
                    let scope_width = widgets::toggle_chip_width(ui, None, scope_label);
                    let badge_width = badge_text
                        .as_deref()
                        .map(|text| widgets::badge_width(ui, text));
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    let layout = search_row_layout(
                        content_width,
                        title_width,
                        find_full_width,
                        find_icon_width,
                        all_words_width,
                        scope_width,
                        badge_width,
                    );
                    let SearchRowLayout {
                        fit_title,
                        fit_find_label,
                        fit_badge,
                        field_width,
                    } = layout;
                    if fit_title {
                        ui.label(
                            RichText::new(title)
                                .size(ui_theme::SECTION_TITLE_SIZE)
                                .strong()
                                .color(visuals.text_color()),
                        );
                    }
                    let hint = if fit_title {
                        "слово або фраза"
                    } else {
                        "Пошук..."
                    };
                    let response =
                        widgets::search_field(ui, &mut self.bible_search, hint, field_width);
                    let find = widgets::icon_button(
                        ui,
                        icons::SEARCH,
                        if fit_find_label { find_label } else { "" },
                        ButtonKind::Secondary,
                    );
                    let find = if fit_find_label {
                        find
                    } else {
                        find.on_hover_text("Знайти")
                    };
                    if find.clicked()
                        || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        run_search = true;
                    }
                    if widgets::toggle_chip(
                        ui,
                        None,
                        all_words_label,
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
                        scope_label,
                        self.bible_scope_current,
                        true,
                        "Обмежити пошук поточним розділом",
                    )
                    .clicked()
                    {
                        self.bible_scope_current = !self.bible_scope_current;
                    }
                    if fit_badge {
                        if let Some(text) = &badge_text {
                            widgets::badge(ui, text);
                        }
                    }
                });
            },
        );

        let searched_this_frame = run_search;
        if run_search {
            self.run_bible_search();
            self.bible_search_open = !self.bible_search.trim().is_empty();
        }
        if let Some(book) = chosen_book {
            if self.bible_book != book {
                self.bible_book = book;
                self.bible_chapter = 1;
            }
        }
        if let Some(chapter) = chosen_chapter {
            let max = self
                .bible_session
                .as_ref()
                .and_then(|session| session.books.iter().find(|b| b.book_id == self.bible_book))
                .map(|b| b.chapter_count.max(1))
                .unwrap_or(1);
            self.bible_chapter = chapter.clamp(1, max);
        }
        if select_chapter {
            self.bible_selection = verse_ids.clone();
        }
        if let Some(id) = toggled_verse {
            toggle_selection(&mut self.bible_selection, id);
        }
        if clear_selection {
            self.bible_selection.clear();
        }

        // Results float in a popup right above the low search bar, so the
        // verse list keeps its height the rest of the time. Picking a result
        // jumps to its verse, selects it and closes the popup again.
        if self.bible_search_open && self.bible_search.trim().is_empty() {
            self.bible_search_open = false;
        }
        if self.bible_search_open {
            let visuals = ui.style().visuals.clone();
            let geometry = search_popup_geometry(right_rect, search_rect, verses_rect);
            let mut close_popup = false;
            let mut popup_pick: Option<String> = None;
            let content_budget = (geometry.max_height - 26.0).max(60.0);
            let area = egui::Area::new(egui::Id::new("bible-search-results-popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(geometry.anchor)
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .movable(false)
                .constrain(true)
                .show(ui.ctx(), |ui| {
                    let inner_width = (geometry.width - 26.0).max(160.0);
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            // An explicit content area keeps the list from
                            // shrinking to the popup size cached on the
                            // previous frame (for example after a resize).
                            let content_rect = egui::Rect::from_min_size(
                                ui.cursor().min,
                                egui::vec2(inner_width, content_budget),
                            );
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .id_salt("bible-search-results-content")
                                    .max_rect(content_rect)
                                    .layout(egui::Layout::top_down(egui::Align::Min)),
                                |ui| {
                                    ui.set_min_width(inner_width);
                                    ui.set_max_width(inner_width);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Результати пошуку")
                                                .size(ui_theme::SECTION_TITLE_SIZE)
                                                .strong()
                                                .color(visuals.text_color()),
                                        );
                                        widgets::badge(ui, &self.bible_results.len().to_string());
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if widgets::icon_button(
                                                    ui,
                                                    icons::CLOSE,
                                                    "",
                                                    ButtonKind::Subtle,
                                                )
                                                .on_hover_text("Закрити результати (Esc)")
                                                .clicked()
                                                {
                                                    close_popup = true;
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(ui_theme::SPACE_1);
                                    ui.separator();
                                    ui.add_space(ui_theme::SPACE_1);
                                    if self.bible_results.is_empty() {
                                        ui.label(
                                            RichText::new(
                                                "Нічого не знайдено — спробуйте змінити запит",
                                            )
                                            .size(ui_theme::CAPTION_SIZE)
                                            .color(visuals.weak_text_color()),
                                        );
                                    } else {
                                        // Header (32 px) plus spacing and separator.
                                        let chrome = ui_theme::CONTROL_HEIGHT
                                            + ui_theme::SPACE_1 * 2.0
                                            + 1.0;
                                        let list_height = (content_budget - chrome).max(24.0);
                                        let mut results_scroll = egui::ScrollArea::vertical()
                                            .id_salt("bible-search-results-list")
                                            .max_height(list_height)
                                            .min_scrolled_height(0.0)
                                            .auto_shrink([false, true]);
                                        if searched_this_frame {
                                            results_scroll =
                                                results_scroll.vertical_scroll_offset(0.0);
                                        }
                                        results_scroll.show(ui, |ui| {
                                            for result in &self.bible_results {
                                                let label = format!(
                                                    "{} {}:{}  {}",
                                                    result.book,
                                                    result.chapter,
                                                    result.verse,
                                                    result.verse_text
                                                );
                                                if ui.selectable_label(false, label).clicked() {
                                                    popup_pick = Some(result.verse_id.clone());
                                                }
                                            }
                                        });
                                    }
                                },
                            );
                        });
                });
            let popup_rect = area.response.rect;
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let clicked_outside = ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|pos| !popup_rect.contains(pos) && !search_rect.contains(pos))
            });
            if let Some(id) = popup_pick {
                if let Some(session) = self.bible_session.as_ref() {
                    if let Some((book, chapter, _)) = session.verse_ref(&id) {
                        if let Some(book_row) = session.books.iter().find(|b| b.book == book) {
                            self.bible_book = book_row.book_id;
                        }
                        self.bible_chapter = chapter;
                    }
                }
                self.bible_reveal_verse = Some(id.clone());
                toggle_selection(&mut self.bible_selection, id);
                close_popup = true;
            }
            if close_popup || escaped || clicked_outside {
                self.bible_search_open = false;
            }
            if searched_this_frame {
                // The popup may have grown or shrunk with the new result list;
                // repaint once so it settles at its new height.
                ui.ctx().request_repaint();
            }
        }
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

/// A full-width selectable book row that wraps long book names instead of
/// clipping them in the narrow navigation column.
fn bible_book_row(
    ui: &mut egui::Ui,
    book: &rp_core::bible::BibleBook,
    selected: bool,
) -> egui::Response {
    let visuals = ui.style().visuals.clone();
    let width = ui.available_width();
    let font = egui::FontId::proportional(ui_theme::BODY_SIZE);
    let wrap_width = (width - 24.0).max(48.0);
    let galley =
        ui.fonts(|fonts| fonts.layout(book.book.clone(), font, visuals.text_color(), wrap_width));
    let text_height = galley.size().y;
    let height = (text_height + 16.0).max(36.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("bible-book-row", book.book_id)),
        egui::Sense::click(),
    );
    let fill = if selected {
        ui_theme::sidebar_selected(&visuals)
    } else if response.hovered() {
        ui_theme::sidebar_hover(&visuals)
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(ui_theme::RADIUS_MD), fill);
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + 7.0),
                egui::vec2(3.0, (rect.height() - 14.0).max(4.0)),
            ),
            egui::CornerRadius::same(2),
            ui_theme::accent(&visuals),
        );
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - text_height / 2.0),
        galley,
        visuals.text_color(),
    );
    if response.hovered() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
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

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE: f32 = 42.0;
    const FIND_FULL: f32 = 104.0;
    const FIND_ICON: f32 = 47.0;
    const ALL_WORDS: f32 = 77.0;
    const SCOPE: f32 = 142.0;
    const BADGE: f32 = 104.0;

    fn layout(content_width: f32, badge_width: Option<f32>) -> SearchRowLayout {
        search_row_layout(
            content_width,
            TITLE,
            FIND_FULL,
            FIND_ICON,
            ALL_WORDS,
            SCOPE,
            badge_width,
        )
    }

    #[test]
    fn search_row_uses_full_controls_when_they_fit() {
        let wide = layout(684.0, Some(BADGE));
        assert!(wide.fit_title);
        assert!(wide.fit_find_label);
        assert!(wide.fit_badge);
        assert!((wide.field_width - 177.0).abs() < 0.01);

        // The field never grows past its capped width.
        let wider = layout(760.0, Some(BADGE));
        assert!((wider.field_width - 180.0).abs() < 0.01);
    }

    #[test]
    fn search_row_compacts_and_keeps_badge_while_field_is_readable() {
        let compact = layout(550.0, Some(BADGE));
        assert!(!compact.fit_title);
        assert!(!compact.fit_find_label);
        assert!(compact.fit_badge);
        assert!((compact.field_width - 148.0).abs() < 0.01);
    }

    #[test]
    fn search_row_drops_badge_before_squeezing_field_too_far() {
        let narrow = layout(483.0, Some(BADGE));
        assert!(!narrow.fit_title);
        assert!(!narrow.fit_find_label);
        assert!(!narrow.fit_badge);
        assert!((narrow.field_width - 191.0).abs() < 0.01);
        assert!(narrow.field_width >= 140.0);
    }

    #[test]
    fn search_row_without_results_can_keep_title_on_medium_width() {
        let medium = layout(550.0, None);
        assert!(medium.fit_title);
        assert!(medium.fit_find_label);
        assert!(!medium.fit_badge);
        assert!((medium.field_width - 153.0).abs() < 0.01);

        let compact = layout(500.0, None);
        assert!(!compact.fit_title);
        assert!(!compact.fit_find_label);
        assert!(!compact.fit_badge);
        assert!((compact.field_width - 208.0).abs() < 0.01);
    }

    #[test]
    fn search_popup_sits_above_bar_and_stays_inside_pane() {
        let right = egui::Rect::from_min_max(egui::pos2(423.0, 241.0), egui::pos2(932.0, 541.0));
        let search = egui::Rect::from_min_max(egui::pos2(423.0, 479.0), egui::pos2(932.0, 541.0));
        let verses = egui::Rect::from_min_max(egui::pos2(423.0, 241.0), egui::pos2(932.0, 471.0));
        let geometry = search_popup_geometry(right, search, verses);
        assert_eq!(geometry.anchor, egui::pos2(932.0, 471.0));
        assert!((geometry.width - 509.0).abs() < 0.01);
        assert!((geometry.max_height - 230.0).abs() < 0.01);
        assert!(geometry.max_height <= search.top() - verses.top() - ui_theme::SPACE_2 + 0.01);
    }

    #[test]
    fn search_popup_keeps_minimum_height_in_tight_layout() {
        let right = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 200.0));
        let search = egui::Rect::from_min_max(egui::pos2(0.0, 160.0), egui::pos2(400.0, 200.0));
        let verses = egui::Rect::from_min_max(egui::pos2(0.0, 40.0), egui::pos2(400.0, 152.0));
        let geometry = search_popup_geometry(right, search, verses);
        assert_eq!(geometry.anchor, egui::pos2(400.0, 152.0));
        assert_eq!(geometry.max_height, 120.0);
    }
}
