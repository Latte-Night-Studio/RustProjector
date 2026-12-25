//! Windows 11 style settings page.
//!
//! The page follows the layout of the Windows 11 Settings app: a navigation
//! sidebar on the left and a breadcrumb, save actions and rounded group cards
//! on the right.  Data still lives in [`rp_core::Settings`]; the selected page
//! and the search query are ephemeral UI state.

use crate::app::App;
use crate::icons::{self, Icon};
use crate::ui_theme;
use crate::widgets;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Response, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use rp_core::Theme;

const SIDEBAR_WIDTH: f32 = 236.0;
const SIDEBAR_MIN_WINDOW: f32 = 860.0;

/// A category in the settings sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    General,
    Display,
    Themes,
    Bible,
    Slides,
    Remote,
    Updates,
    About,
}

impl SettingsPage {
    /// Categories in the order shown in the sidebar.
    pub const ALL: [Self; 8] = [
        Self::General,
        Self::Display,
        Self::Themes,
        Self::Bible,
        Self::Slides,
        Self::Remote,
        Self::Updates,
        Self::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => "Загальні",
            Self::Display => "Дисплей",
            Self::Themes => "Теми",
            Self::Bible => "Біблія",
            Self::Slides => "Слайди",
            Self::Remote => "Пульт",
            Self::Updates => "Оновлення",
            Self::About => "Про програму",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::General => "Основні параметри застосунку та тема проєкції.",
            Self::Display => "Вибір екранів, поведінка вікна проєктора та елементи керування.",
            Self::Themes => "Оформлення тексту, фонів і підписів для кожного дисплея.",
            Self::Bible => "Переклади, які використовуються для проєкції та пошуку.",
            Self::Slides => "Як зображення вписуються у слайди та змінюють розмір.",
            Self::Remote => "Керування проєкцією з телефона Android або iPhone.",
            Self::Updates => "Поточна версія застосунку та доступні оновлення.",
            Self::About => "Версія, ліцензія та розташування даних.",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::General => icons::SETTINGS,
            Self::Display => icons::DISPLAY,
            Self::Themes => icons::COLOR,
            Self::Bible => icons::LIBRARY,
            Self::Slides => icons::SLIDESHOW,
            Self::Remote => icons::PHONE,
            Self::Updates => icons::UPDATE,
            Self::About => icons::INFO,
        }
    }

    fn matches(self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let keywords = match self {
            Self::General => {
                "загальні тема вигляд оформлення проєкції система світла темна мова українська"
            }
            Self::Display => {
                "дисплей екран монітор проєктор поверх вікон прозорість елементи керування"
            }
            Self::Themes => "теми тема оформлення слайдів фон шрифт колір підпис дисплей",
            Self::Bible => "біблія версії переклад основна додаткова третя оператор",
            Self::Slides => {
                "слайди зображення вписування розтягнути заповнити розмір ширина висота"
            }
            Self::Remote => "пульт телефон android iphone дистанційне керування порт",
            Self::Updates => "оновлення версія оновити завантажити перевірити",
            Self::About => "про програму дані база gpl github ліцензія",
        };
        self.title().to_lowercase().contains(&query) || keywords.contains(&query)
    }
}

impl App {
    /// Draw the settings navigation sidebar.  Hidden on very narrow windows,
    /// where [`Self::settings_tab`] falls back to horizontal category chips.
    pub fn settings_sidebar(&mut self, ctx: &egui::Context) {
        if ctx.screen_rect().width() < SIDEBAR_MIN_WINDOW {
            return;
        }
        let fill = ctx.style().visuals.panel_fill;
        egui::SidePanel::left("settings-navigation")
            .resizable(false)
            .exact_width(SIDEBAR_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(10, 12)),
            )
            .show(ctx, |ui| self.settings_nav(ui));
    }

    fn settings_nav(&mut self, ui: &mut Ui) {
        let visuals = ui.style().visuals.clone();

        widgets::search_field(
            ui,
            &mut self.settings_search,
            "Знайти налаштування",
            ui.available_width(),
        );

        ui.add_space(ui_theme::SPACE_3);
        egui::ScrollArea::vertical()
            .id_salt("settings-nav")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;

                let mut selected = None;
                let mut any_match = false;
                for page in SettingsPage::ALL {
                    if !page.matches(&self.settings_search) {
                        continue;
                    }
                    any_match = true;
                    if nav_row(ui, page, self.settings_page == page).clicked() {
                        selected = Some(page);
                    }
                }
                if let Some(page) = selected {
                    self.settings_page = page;
                }
                if !any_match {
                    ui.add_space(ui_theme::SPACE_4);
                    ui.vertical_centered(|ui| {
                        ui.label(icons::SEARCH.rich(22.0).color(visuals.weak_text_color()));
                        ui.add_space(ui_theme::SPACE_1);
                        ui.label(
                            RichText::new("Нічого не знайдено")
                                .size(13.0)
                                .color(visuals.text_color()),
                        );
                        ui.label(
                            RichText::new("Спробуйте інший запит")
                                .size(ui_theme::CAPTION_SIZE)
                                .color(visuals.weak_text_color()),
                        );
                    });
                }
            });
    }

    pub fn settings_tab(&mut self, ui: &mut Ui) {
        let visuals = ui.style().visuals.clone();
        let mut save = false;
        let mut reload = false;
        let mut check_update = false;
        let mut download_update = false;
        let mut install_update = false;
        let mut page = self.settings_page;

        if ui.ctx().screen_rect().width() < SIDEBAR_MIN_WINDOW {
            egui::ScrollArea::horizontal()
                .id_salt("settings-pages")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for candidate in SettingsPage::ALL {
                            if page_chip(ui, candidate, page == candidate).clicked() {
                                page = candidate;
                            }
                        }
                    });
                });
            ui.add_space(ui_theme::SPACE_2);
        }

        ui.label(
            RichText::new("Налаштування")
                .size(ui_theme::CAPTION_SIZE)
                .strong()
                .color(ui_theme::accent(&visuals)),
        );
        ui.add_space(2.0);
        widgets::page_header(ui, page.title(), page.description(), |ui| {
            let editable = matches!(
                page,
                SettingsPage::General
                    | SettingsPage::Display
                    | SettingsPage::Bible
                    | SettingsPage::Slides
            );
            if editable {
                if widgets::icon_button(ui, icons::SAVE, "Зберегти", widgets::ButtonKind::Primary)
                    .on_hover_text("Записати всі зміни до бази даних")
                    .clicked()
                {
                    save = true;
                }
                if widgets::icon_button(
                    ui,
                    icons::REFRESH,
                    "Відхилити",
                    widgets::ButtonKind::Subtle,
                )
                .on_hover_text("Повернутися до останніх збережених налаштувань")
                .clicked()
                {
                    reload = true;
                }
            }
        });
        ui.add_space(ui_theme::SPACE_4);

        if page == SettingsPage::Themes {
            self.themes_page(ui);
        } else {
            egui::ScrollArea::vertical()
                .id_salt(("settings-content", page))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    match page {
                        SettingsPage::General => self.general_page(ui),
                        SettingsPage::Display => self.display_page(ui),
                        SettingsPage::Bible => self.bible_page(ui),
                        SettingsPage::Slides => self.slides_page(ui),
                        SettingsPage::Remote => self.remote_page(ui),
                        SettingsPage::Updates => self.updates_page(
                            ui,
                            &mut check_update,
                            &mut download_update,
                            &mut install_update,
                        ),
                        SettingsPage::About => self.about_page(ui),
                        SettingsPage::Themes => {}
                    }
                    ui.add_space(12.0);
                });
        }

        self.settings_page = page;

        if save {
            match self.settings.save(&self.db) {
                Ok(()) => {
                    self.set_status("Налаштування збережено");
                    self.sync_bible_primary_from_settings();
                }
                Err(err) => self.set_error("Не вдалося зберегти налаштування", err),
            }
        }
        if reload {
            match rp_core::Settings::load(&self.db) {
                Ok(settings) => {
                    self.settings = settings;
                    let theme_id = self.settings.general.current_theme_id;
                    if theme_id > 0 {
                        match Theme::load(&self.db, theme_id) {
                            Ok(theme) => {
                                self.theme = theme;
                                self.images.clear();
                            }
                            Err(err) => self.set_error("Не вдалося завантажити тему", err),
                        }
                    }
                    self.monitors = widgets::monitor_rects();
                    self.set_status("Налаштування перезавантажено");
                    self.sync_bible_primary_from_settings();
                }
                Err(err) => self.set_error("Не вдалося перезавантажити налаштування", err),
            }
        }

        if check_update {
            self.update.check_now();
        }
        if download_update {
            self.update.download();
        }
        if install_update {
            if let Some(path) = self.update.ready.clone() {
                match crate::updater::launch_installer(&path) {
                    Ok(()) => {
                        self.projector_open = false;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(error) => self.set_error("Не вдалося встановити оновлення", error),
                }
            }
        }
    }

    fn general_page(&mut self, ui: &mut Ui) {
        let visuals = ui.style().visuals.clone();
        let theme_infos = &self.theme_infos;
        let current_theme = self.settings.general.current_theme_id;
        let mut selected_theme = current_theme;
        let theme_name = theme_infos
            .iter()
            .find(|info| info.theme_id == current_theme)
            .map(|info| info.name.clone())
            .unwrap_or_else(|| self.theme.name.clone());

        settings_group(ui, "Вигляд", |card| {
            card.row(
                icons::COLOR,
                "Тема проєкції",
                "Оформлення слайдів, пісень і Біблії на екрані.",
                250.0,
                |ui| {
                    egui::ComboBox::from_id_salt("settings-theme")
                        .width(230.0)
                        .selected_text(theme_name.clone())
                        .show_ui(ui, |ui| {
                            for info in theme_infos {
                                ui.selectable_value(&mut selected_theme, info.theme_id, &info.name);
                            }
                        });
                },
            );
            card.row(
                icons::BRIGHTNESS,
                "Тема застосунку",
                "Світла або темна — відповідно до налаштувань Windows.",
                140.0,
                |ui| {
                    ui.label(
                        RichText::new(if visuals.dark_mode {
                            "Темна"
                        } else {
                            "Світла"
                        })
                        .strong(),
                    );
                },
            );
        });

        settings_group(ui, "Мова та регіон", |card| {
            card.row(
                icons::DOCUMENT,
                "Мова інтерфейсу",
                "Інтерфейс RustProjector повністю українською.",
                150.0,
                |ui| {
                    ui.label(RichText::new("Українська").strong());
                },
            );
        });

        if selected_theme != current_theme && selected_theme > 0 {
            match Theme::load(&self.db, selected_theme) {
                Ok(theme) => {
                    self.theme = theme;
                    self.settings.general.current_theme_id = selected_theme;
                    self.images.clear();
                    self.set_status(
                        "Тему застосовано. Натисніть «Зберегти», щоб запам'ятати вибір.",
                    );
                }
                Err(err) => self.set_error("Не вдалося завантажити тему", err),
            }
        }
    }

    fn display_page(&mut self, ui: &mut Ui) {
        let monitors = &self.monitors;
        let general = &mut self.settings.general;
        let mut refresh = false;

        settings_group(ui, "Дисплей проєкції", |card| {
            card.row(
                icons::DISPLAY,
                "Основний дисплей",
                "На якому екрані показувати проєкцію.",
                250.0,
                |ui| {
                    let current = display_name(monitors, general.display_screen);
                    egui::ComboBox::from_id_salt("settings-screen")
                        .width(230.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            if monitors.is_empty() {
                                ui.label("Монітори не знайдено");
                            }
                            for (index, (x, y, width, height)) in
                                monitors.iter().copied().enumerate()
                            {
                                ui.selectable_value(
                                    &mut general.display_screen,
                                    index as i32,
                                    format!(
                                        "Дисплей {} — {}×{} у ({}, {})",
                                        index + 1,
                                        width,
                                        height,
                                        x,
                                        y
                                    ),
                                );
                            }
                        });
                },
            );
            card.row(
                icons::DISPLAY,
                "Додатковий дисплей",
                "Необов'язковий другий екран для проєкції.",
                230.0,
                |ui| {
                    let mut screen2 = general.display_screen2;
                    let second_text = if screen2 < 0 {
                        "Немає".to_string()
                    } else {
                        display_name(monitors, screen2)
                    };
                    egui::ComboBox::from_id_salt("settings-screen2")
                        .width(210.0)
                        .selected_text(second_text)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut screen2, -1, "Немає");
                            for (index, _) in monitors.iter().enumerate() {
                                ui.selectable_value(
                                    &mut screen2,
                                    index as i32,
                                    format!("Дисплей {}", index + 1),
                                );
                            }
                        });
                    general.display_screen2 = screen2;
                },
            );
            card.toggle(
                icons::PIN,
                "Поверх інших вікон",
                "Вікно проєктора залишається зверху під час роботи.",
                &mut general.display_is_on_top,
            );
            card.row(
                icons::REFRESH,
                "Список моніторів",
                "Оновити після підключення або від'єднання екрана.",
                180.0,
                |ui| {
                    if widgets::icon_button(
                        ui,
                        icons::REFRESH,
                        "Оновити",
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        refresh = true;
                    }
                },
            );
        });

        settings_group(ui, "Елементи керування", |card| {
            card.row(
                icons::BRIGHTNESS,
                "Прозорість",
                "Наскільки прозорими є елементи керування на проєкції.",
                290.0,
                |ui| {
                    let mut percent =
                        (general.display_controls.opacity.clamp(0.0, 1.0) * 100.0).round() as i32;
                    ui.spacing_mut().slider_width = 190.0;
                    if ui
                        .add(egui::Slider::new(&mut percent, 0..=100).suffix(" %"))
                        .changed()
                    {
                        general.display_controls.opacity = percent as f32 / 100.0;
                    }
                },
            );
        });

        if refresh {
            self.monitors = widgets::monitor_rects();
            self.set_status(format!("Знайдено моніторів: {}", self.monitors.len()));
        }
    }

    fn bible_page(&mut self, ui: &mut Ui) {
        let versions = &self.bible_versions;
        let sets = &mut self.settings.bible_sets;

        settings_group(ui, "Версії Біблії", |card| {
            card.row(
                icons::LIBRARY,
                "Основна версія",
                "Використовується для проєкції та читання.",
                260.0,
                |ui| {
                    bible_version_combo(ui, "bible-primary", versions, &mut sets.primary_bible);
                },
            );
            card.row(
                icons::LIBRARY,
                "Додаткова версія",
                "Показується поруч з основною.",
                260.0,
                |ui| {
                    bible_version_combo(ui, "bible-secondary", versions, &mut sets.secondary_bible);
                },
            );
            card.row(
                icons::LIBRARY,
                "Третя версія",
                "Додатковий переклад для порівняння.",
                260.0,
                |ui| {
                    bible_version_combo(ui, "bible-trinary", versions, &mut sets.trinary_bible);
                },
            );
            card.row(
                icons::LIBRARY,
                "Біблія оператора",
                "Переклад, який бачить оператор.",
                260.0,
                |ui| {
                    bible_version_combo(ui, "bible-operator", versions, &mut sets.operator_bible);
                },
            );
        });
    }

    fn slides_page(&mut self, ui: &mut Ui) {
        let slides = &mut self.settings.slide_sets;

        settings_group(ui, "Зображення", |card| {
            card.toggle(
                icons::PHOTO,
                "Збільшувати малі зображення",
                "Підганяти зображення з малою роздільною здатністю під слайд.",
                &mut slides.expand_small,
            );
            card.row(
                icons::SLIDESHOW,
                "Режим вписування",
                "Як зображення заповнює область слайда.",
                230.0,
                |ui| {
                    egui::ComboBox::from_id_salt("settings-fit-type")
                        .width(210.0)
                        .selected_text(match slides.fit_type {
                            1 => "Вмістити",
                            2 => "Розтягнути",
                            _ => "Заповнити",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut slides.fit_type, 0, "Заповнити");
                            ui.selectable_value(&mut slides.fit_type, 1, "Вмістити");
                            ui.selectable_value(&mut slides.fit_type, 2, "Розтягнути");
                        });
                },
            );
            card.toggle(
                icons::PAGE,
                "Зменшувати великі зображення",
                "Обмежувати розмір завеликих файлів перед проєкцією.",
                &mut slides.resize,
            );
        });

        settings_group(ui, "Обмеження розміру", |card| {
            card.row(
                icons::PAGE,
                "Тип обмеження",
                "Відносно ширини, висоти або більшої сторони.",
                230.0,
                |ui| {
                    egui::ComboBox::from_id_salt("settings-bound-type")
                        .width(210.0)
                        .selected_text(match slides.bound_type {
                            0 => "Ширина",
                            1 => "Висота",
                            _ => "Більша сторона",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut slides.bound_type, 0, "Ширина");
                            ui.selectable_value(&mut slides.bound_type, 1, "Висота");
                            ui.selectable_value(&mut slides.bound_type, 2, "Більша сторона");
                        });
                },
            );
            card.row(
                icons::DOCUMENT,
                "Максимальний розмір",
                "Максимум для сторони, вибраної вище.",
                150.0,
                |ui| {
                    ui.add_sized(
                        [110.0, 24.0],
                        egui::DragValue::new(&mut slides.bound_width)
                            .range(320..=7680)
                            .suffix(" px"),
                    );
                },
            );
        });
    }

    fn remote_page(&mut self, ui: &mut Ui) {
        let running = self.remote.is_running();
        let clients = self.remote.client_count;
        let port = self.settings.remote.port;
        let mut open_dialog = false;
        let status = if running {
            format!("Пульт працює на порту {port}. Підключено клієнтів: {clients}.")
        } else {
            "Пульт вимкнено. Увімкніть його, щоб керувати з телефона.".to_string()
        };

        settings_group(ui, "Пульт телефона", |card| {
            card.row(
                icons::PHONE,
                "Дистанційне керування",
                &status,
                250.0,
                |ui| {
                    if widgets::icon_button(
                        ui,
                        icons::SETTINGS,
                        "Налаштувати пульт…",
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        open_dialog = true;
                    }
                },
            );
            card.text_row(
                icons::LINK,
                "Застосунок для телефона",
                "RustProjector Remote для Android та iPhone керує слайдами, піснями й Біблією.",
            );
        });

        settings_group(ui, "Як підключитися", |card| {
            card.text_row(
                icons::PHONE,
                "1. Увімкніть пульт",
                "Відкрийте «Налаштувати пульт…» і ввімкніть сервер.",
            );
            card.text_row(
                icons::LINK,
                "2. Відкрийте застосунок",
                "Встановіть RustProjector Remote на телефон.",
            );
            card.text_row(
                icons::CHECK,
                "3. Введіть адресу й код",
                "Адреса та код доступу показані в діалозі пульта.",
            );
        });

        if open_dialog {
            self.remote_open = true;
        }
    }

    fn updates_page(
        &mut self,
        ui: &mut Ui,
        check_update: &mut bool,
        download_update: &mut bool,
        install_update: &mut bool,
    ) {
        let checking = self.update.checking;
        let downloading = self.update.downloading;
        let ready = self.update.ready.is_some();
        let can_install = self.update.can_install();
        let checked = self.update.checked;
        let info = self.update.info.clone();
        let error = self.update.error.clone();
        let version = crate::updater::CURRENT_VERSION;

        settings_group(ui, "Версія застосунку", |card| {
            card.row(
                icons::INFO,
                "Поточна версія",
                &format!(
                    "Встановлено v{version}. Оновлення автоматично перевіряються під час запуску."
                ),
                170.0,
                |ui| {
                    if widgets::icon_button_enabled(
                        ui,
                        icons::REFRESH,
                        "Перевірити",
                        widgets::ButtonKind::Secondary,
                        !checking && !downloading,
                    )
                    .on_disabled_hover_text("Зачекайте завершення поточної операції")
                    .clicked()
                    {
                        *check_update = true;
                    }
                },
            );
            if checking {
                card.row(
                    icons::UPDATE,
                    "Перевірка оновлень",
                    "Пошук нової версії на GitHub…",
                    40.0,
                    |ui| {
                        ui.spinner();
                    },
                );
            }
        });

        if let Some(info) = info {
            settings_group(ui, "Доступне оновлення", |card| {
                let description = if downloading {
                    "Завантаження оновлення…"
                } else {
                    "Доступна нова версія RustProjector."
                };
                card.row(
                    icons::UPDATE,
                    &format!("Версія {}", info.version),
                    description,
                    280.0,
                    |ui| {
                        if downloading {
                            ui.spinner();
                        } else if ready {
                            if widgets::icon_button_enabled(
                                ui,
                                icons::CHECK,
                                "Встановити",
                                widgets::ButtonKind::Primary,
                                can_install,
                            )
                            .on_disabled_hover_text("Завантаження оновлення ще не завершено")
                            .clicked()
                            {
                                *install_update = true;
                            }
                        } else if widgets::icon_button(
                            ui,
                            icons::DOWNLOAD,
                            "Завантажити",
                            widgets::ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            *download_update = true;
                        }
                        if widgets::icon_button(
                            ui,
                            icons::LINK,
                            "Відкрити реліз",
                            widgets::ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            widgets::open_external(&info.page_url);
                        }
                    },
                );
                if !info.notes.trim().is_empty() {
                    card.text_row(icons::DOCUMENT, "Що нового", info.notes.trim());
                }
            });
        } else if checked && !checking && error.is_none() {
            widgets::notice(
                ui,
                widgets::NoticeKind::Success,
                "У вас найновіша версія RustProjector. Нових оновлень не знайдено.",
            );
            ui.add_space(ui_theme::SPACE_4);
        }

        if let Some(error) = error {
            let color = ui_theme::danger(&ui.style().visuals);
            settings_group(ui, "Помилка оновлення", |card| {
                card.text_row_colored(
                    icons::INFO,
                    "Не вдалося перевірити оновлення",
                    &error,
                    color,
                );
            });
        }
    }

    fn about_page(&mut self, ui: &mut Ui) {
        let db_path = self.db.path().display().to_string();
        let db_parent = self
            .db
            .path()
            .parent()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut open_folder = false;
        let mut open_about = false;

        settings_group(ui, "Про RustProjector", |card| {
            card.row(
                icons::INFO,
                "RustProjector",
                "Церковний застосунок для проєкції пісень, Біблії та слайдів.",
                120.0,
                |ui| {
                    ui.label(RichText::new(format!("v{}", rp_core::APP_VERSION)).strong());
                },
            );
            card.row(
                icons::CHECK,
                "Ліцензія",
                "Вільне програмне забезпечення з відкритим кодом.",
                180.0,
                |ui| {
                    ui.label("GPL-3.0-or-later");
                },
            );
            card.row(
                icons::LINK,
                "GitHub",
                "Вихідний код, релізи та повідомлення про проблеми.",
                170.0,
                |ui| {
                    if widgets::icon_button(
                        ui,
                        icons::LINK,
                        "Відкрити",
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        widgets::open_external(
                            "https://github.com/Latte-Night-Studio/RustProjector",
                        );
                    }
                },
            );
        });

        settings_group(ui, "Дані", |card| {
            card.row(icons::FOLDER, "База даних", &db_path, 210.0, |ui| {
                if widgets::icon_button(
                    ui,
                    icons::FOLDER_OPEN,
                    "Відкрити теку",
                    widgets::ButtonKind::Secondary,
                )
                .clicked()
                {
                    open_folder = true;
                }
            });
            card.row(
                icons::DOCUMENT,
                "Версія схеми",
                "Власний формат RustProjector.",
                120.0,
                |ui| {
                    ui.label(RichText::new(rp_core::DB_VERSION.to_string()).strong());
                },
            );
        });

        settings_group(ui, "Довідка", |card| {
            card.row(
                icons::INFO,
                "Про програму",
                "Подробиці, подяки та ліцензія.",
                170.0,
                |ui| {
                    if widgets::icon_button(
                        ui,
                        icons::INFO,
                        "Відкрити",
                        widgets::ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        open_about = true;
                    }
                },
            );
        });

        if open_folder && !db_parent.is_empty() {
            widgets::open_external(&db_parent);
        }
        if open_about {
            self.about_open = true;
        }
    }
}

/// One rounded group of setting rows, like a Win11 Settings card.
fn settings_group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut SettingsCard<'_>)) {
    let visuals = ui.style().visuals.clone();
    widgets::section_header(ui, title, "");
    ui.add_space(ui_theme::SPACE_2);
    Frame::new()
        .fill(ui_theme::card_fill(&visuals))
        .stroke(Stroke::new(1.0_f32, ui_theme::card_stroke(&visuals)))
        .corner_radius(CornerRadius::same(ui_theme::RADIUS_LG))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut card = SettingsCard {
                ui,
                first: true,
                stroke: ui_theme::card_stroke(&visuals),
            };
            add(&mut card);
        });
    ui.add_space(ui_theme::SPACE_4);
}

/// Row builder for a settings card.
struct SettingsCard<'a> {
    ui: &'a mut Ui,
    first: bool,
    stroke: Color32,
}

impl SettingsCard<'_> {
    fn divider(&mut self) {
        if !self.first {
            let y = self.ui.cursor().top();
            self.ui.painter().hline(
                self.ui.max_rect().x_range(),
                y,
                Stroke::new(1.0_f32, self.stroke),
            );
        }
        self.first = false;
    }

    fn row(
        &mut self,
        icon: Icon,
        title: &str,
        description: &str,
        control_width: f32,
        add: impl FnOnce(&mut Ui),
    ) {
        self.row_impl(icon, title, description, None, control_width, add);
    }

    fn row_impl(
        &mut self,
        icon: Icon,
        title: &str,
        description: &str,
        description_color: Option<Color32>,
        control_width: f32,
        add: impl FnOnce(&mut Ui),
    ) {
        self.divider();
        let visuals = self.ui.style().visuals.clone();
        Frame::new()
            .inner_margin(Margin::symmetric(14, 10))
            .show(self.ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    let (mark, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                    ui.painter().text(
                        mark.center(),
                        egui::Align2::CENTER_CENTER,
                        icon.glyph(),
                        icon.font(16.0),
                        visuals.weak_text_color(),
                    );
                    ui.add_space(8.0);

                    let text_width = (ui.available_width() - control_width - 12.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_width, 64.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(title)
                                    .size(ui_theme::BODY_SIZE)
                                    .strong()
                                    .color(visuals.text_color()),
                            );
                            if !description.is_empty() {
                                ui.add_space(1.0);
                                let text = RichText::new(description).size(ui_theme::CAPTION_SIZE);
                                let text = match description_color {
                                    Some(color) => text.color(color),
                                    None => text.color(visuals.weak_text_color()),
                                };
                                ui.label(text);
                            }
                        },
                    );

                    if control_width > 0.0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            add(ui);
                        });
                    }
                });
            });
    }

    fn toggle(&mut self, icon: Icon, title: &str, description: &str, value: &mut bool) {
        self.row(icon, title, description, 150.0, |ui| {
            toggle_switch(ui, value);
            let weak = ui.style().visuals.weak_text_color();
            ui.label(
                RichText::new(if *value {
                    "Увімкнено"
                } else {
                    "Вимкнено"
                })
                .size(ui_theme::CAPTION_SIZE)
                .color(weak),
            );
        });
    }

    fn text_row(&mut self, icon: Icon, title: &str, body: &str) {
        self.row(icon, title, body, 0.0, |_| {});
    }

    fn text_row_colored(&mut self, icon: Icon, title: &str, body: &str, color: Color32) {
        self.row_impl(icon, title, body, Some(color), 0.0, |_| {});
    }
}

fn nav_row(ui: &mut Ui, page: SettingsPage, selected: bool) -> Response {
    let visuals = ui.style().visuals.clone();
    let accent = ui_theme::accent(&visuals);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), Sense::click());

    let fill = if selected {
        ui_theme::sidebar_selected(&visuals)
    } else if response.hovered() {
        ui_theme::sidebar_hover(&visuals)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ui_theme::RADIUS_MD), fill);
    }
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 2.0, rect.center().y - 8.0),
            egui::vec2(3.0, 16.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
    }

    ui.painter().text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        page.icon().glyph(),
        page.icon().font(16.0),
        if selected {
            accent
        } else {
            visuals.weak_text_color()
        },
    );
    ui.painter().text(
        egui::pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        page.title(),
        FontId::proportional(ui_theme::BODY_SIZE),
        visuals.text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn page_chip(ui: &mut Ui, page: SettingsPage, selected: bool) -> Response {
    widgets::toggle_chip(ui, Some(page.icon()), page.title(), selected, true, "")
}

fn toggle_switch(ui: &mut Ui, value: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), Sense::click());
    let visuals = ui.style().visuals.clone();
    let progress = ui.ctx().animate_bool(response.id, *value);
    let accent = ui_theme::accent(&visuals);

    let track = if *value {
        accent
    } else if response.hovered() {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), track);
    if !*value {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color),
            StrokeKind::Inside,
        );
    }

    let radius = rect.height() / 2.0;
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), progress);
    let knob = if *value {
        ui_theme::on_accent(&visuals)
    } else {
        visuals.weak_text_color()
    };
    ui.painter()
        .circle_filled(egui::pos2(knob_x, rect.center().y), radius - 4.0, knob);

    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn display_name(monitors: &[(i32, i32, i32, i32)], index: i32) -> String {
    if index < 0 {
        return "Немає".into();
    }
    monitors
        .get(index as usize)
        .map(|(x, y, w, h)| format!("Дисплей {} — {}×{} у ({}, {})", index + 1, w, h, x, y))
        .unwrap_or_else(|| format!("Дисплей {} (не знайдено)", index + 1))
}

fn bible_version_combo(
    ui: &mut egui::Ui,
    id: &str,
    versions: &[rp_core::BibleVersion],
    value: &mut String,
) {
    let current_id = value.parse::<i64>().ok();
    let label = versions
        .iter()
        .find(|v| Some(v.id) == current_id)
        .map(|v| format!("{} ({})", v.name, v.abbreviation))
        .unwrap_or_else(|| "Немає".into());
    egui::ComboBox::from_id_salt(id)
        .width(240.0)
        .selected_text(label)
        .show_ui(ui, |ui| {
            if ui
                .selectable_value(value, "none".to_string(), "Немає")
                .clicked()
            {
                return;
            }
            for version in versions {
                ui.selectable_value(
                    value,
                    version.id.to_string(),
                    format!("{} ({})", version.name, version.abbreviation),
                );
            }
        });
}
