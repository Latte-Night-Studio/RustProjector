//! Remote control dialog and the command handlers used by the phone app.

use crate::app::App;
use crate::remote;
use crate::widgets;
use eframe::egui::{self, RichText};
use rp_remote_proto::RemoteCommand;

/// Editable copy of the remote settings while the dialog is open.  Keeping the
/// values outside the frame makes typing a port or access code possible and
/// lets «Скасувати» discard every change.
#[derive(Clone)]
pub struct RemoteDraft {
    enabled: bool,
    port: u16,
    code: String,
}

impl RemoteDraft {
    fn has_valid_code(&self) -> bool {
        self.code.len() == 6 && self.code.chars().all(|c| c.is_ascii_digit())
    }
}

impl App {
    pub fn apply_remote_command(&mut self, command: RemoteCommand) {
        match command {
            RemoteCommand::Next => {
                self.presentation.next();
            }
            RemoteCommand::Previous => {
                self.presentation.previous();
            }
            RemoteCommand::First => {
                if !self.presentation.slides.is_empty() {
                    self.presentation.index = 0;
                    self.presentation.slide_shown_at = -1.0;
                }
            }
            RemoteCommand::Last => {
                if !self.presentation.slides.is_empty() {
                    self.presentation.index = self.presentation.slides.len() - 1;
                    self.presentation.slide_shown_at = -1.0;
                }
            }
            RemoteCommand::Goto { index } => {
                if index < self.presentation.slides.len() {
                    self.presentation.index = index;
                    self.presentation.slide_shown_at = -1.0;
                }
            }
            RemoteCommand::SetBlack { value } => {
                self.presentation.black = value;
            }
            RemoteCommand::SetProjector { value } => {
                if value {
                    self.projector_open = true;
                } else {
                    self.projector_open = false;
                    self.stop_projection();
                }
            }
            RemoteCommand::Stop => {
                self.stop_projection();
            }
            RemoteCommand::ProjectSong { id, index } => {
                let song = self.songs.iter().find(|song| song.song_id == id).cloned();
                match song {
                    Some(song) => self.project_song(&song, index),
                    None => self.set_error("Пульт: пісню не знайдено", id),
                }
            }
            RemoteCommand::ProjectSlideshow { id, index } => {
                match rp_core::SlideShow::load(&self.db, id) {
                    Ok(show) => self.project_slideshow(&show, index),
                    Err(error) => self.set_error("Пульт: не вдалося відкрити слайд-шоу", error),
                }
            }
            RemoteCommand::ProjectBible { verse_ids, source } => {
                self.project_bible_ids(&verse_ids, &source);
            }
            RemoteCommand::SetAutoAdvance { value, seconds } => {
                self.presentation.auto_next = value;
                self.presentation.slide_seconds = seconds.max(0.0);
                self.presentation.slide_shown_at = -1.0;
            }
        }
    }

    pub fn remote_window(&mut self, ctx: &egui::Context) {
        if !self.remote_open {
            self.remote_draft = None;
            return;
        }
        self.remote.refresh_stats();

        let mut draft = self.remote_draft.take().unwrap_or_else(|| RemoteDraft {
            enabled: self.settings.remote.enabled,
            port: self.settings.remote.port.max(1024),
            code: self.settings.remote.access_code.clone(),
        });

        let mut open = self.remote_open;
        let mut apply = false;
        let mut regenerate = false;

        let running = self.remote.is_running();
        let error = self.remote.error.clone();
        let clients = self.remote.client_count;
        let requests = self.remote.request_count;
        let last_client = self.remote.last_client.clone();
        let addresses = remote::local_ipv4_addresses();
        let visuals = ctx.style().visuals.clone();
        let release_url =
            "https://github.com/Latte-Night-Studio/RustProjector/releases/latest".to_string();
        let port = draft.port.max(1024);
        let code_valid = draft.has_valid_code();

        egui::Modal::new(egui::Id::new("remote-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(widgets::dialog_width(ctx, 580.0));
                if widgets::dialog_header(
                    ui,
                    "📱",
                    "Пульт телефону",
                    "Керуйте проєкцією з Android або iPhone у локальній мережі",
                ) {
                    open = false;
                }

                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut draft.enabled, "Увімкнути пульт");
                            ui.add_space(8.0);
                            let (color, label) = if error.is_some() {
                                (egui::Color32::from_rgb(196, 43, 28), "Помилка")
                            } else if running {
                                (egui::Color32::from_rgb(16, 124, 16), "Працює")
                            } else {
                                (visuals.weak_text_color(), "Вимкнено")
                            };
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.5, color);
                            ui.label(RichText::new(label).color(color).strong());
                            if running && clients > 0 {
                                ui.label(
                                    RichText::new(format!("· телефонів: {clients}")).weak(),
                                );
                            }
                        });

                        if let Some(error) = &error {
                            ui.label(
                                RichText::new(error)
                                    .color(egui::Color32::from_rgb(196, 43, 28)),
                            );
                        }

                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(visuals.faint_bg_color)
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                crate::ui_theme::card_stroke(&visuals),
                            ))
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                ui.add_enabled_ui(draft.enabled, |ui| {
                                    ui.label(RichText::new("Адреса для телефону").strong());
                                    for ip in &addresses {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("http://{ip}:{port}"))
                                                    .monospace()
                                                    .size(15.0),
                                            );
                                            if ui.small_button("Копіювати").clicked() {
                                                ui.ctx().copy_text(format!(
                                                    "http://{ip}:{port}"
                                                ));
                                            }
                                        });
                                    }
                                    ui.label(
                                        RichText::new(
                                            "Телефон і комп'ютер мають бути в одній Wi-Fi мережі.",
                                        )
                                        .small()
                                        .weak(),
                                    );

                                    ui.add_space(8.0);
                                    egui::Grid::new("remote-dialog-fields")
                                        .num_columns(2)
                                        .spacing([14.0, 8.0])
                                        .show(ui, |ui| {
                                            ui.label("Порт");
                                            ui.add(
                                                egui::DragValue::new(&mut draft.port)
                                                    .range(1024..=65535),
                                            );
                                            ui.end_row();

                                            ui.label("Код доступу");
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut draft.code)
                                                        .desired_width(90.0)
                                                        .char_limit(6)
                                                        .font(egui::TextStyle::Monospace),
                                                );
                                                if ui.button("Новий код").clicked() {
                                                    regenerate = true;
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    if !code_valid {
                                        ui.label(
                                            RichText::new(
                                                "Код має складатися з 6 цифр; новий код буде створено автоматично.",
                                            )
                                            .small()
                                            .color(egui::Color32::from_rgb(196, 43, 28)),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(format!(
                                            "Останній запит: {} · усього запитів: {}",
                                            last_client.as_deref().unwrap_or("—"),
                                            requests
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                });
                            });

                        if !draft.enabled {
                            ui.label(
                                RichText::new(
                                    "Пульт вимкнено. Увімкніть його та збережіть, щоб телефон міг підключитися.",
                                )
                                .weak(),
                            );
                        }

                        ui.add_space(8.0);
                        ui.collapsing("Як підключити телефон", |ui| {
                            ui.label("1. Встановіть застосунок RustProjector Remote (APK для Android).");
                            ui.label("2. Підключіть телефон і комп'ютер до однієї Wi-Fi мережі.");
                            ui.label("3. Введіть адресу, порт і код доступу у застосунку.");
                            ui.add_space(4.0);
                            if ui.button("Сторінка завантаження").clicked() {
                                widgets::open_external(&release_url);
                            }
                        });
                    });

                widgets::dialog_footer(ui, |ui| {
                    if ui.button("Скасувати").clicked() {
                        open = false;
                    }
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .add(widgets::accent_button("Зберегти", &visuals))
                                .clicked()
                            {
                                apply = true;
                                open = false;
                            }
                        },
                    );
                });
            });

        if regenerate {
            draft.code = remote::generate_access_code();
        }
        if apply {
            if !draft.has_valid_code() {
                draft.code = remote::generate_access_code();
            }
            let port = draft.port.max(1024);
            self.settings.remote.enabled = draft.enabled;
            self.settings.remote.port = port;
            self.settings.remote.access_code = draft.code.clone();
            if let Err(error) = self.settings.save(&self.db) {
                self.set_error("Не вдалося зберегти налаштування пульта", error);
            } else {
                self.remote.configure(draft.enabled, port, &draft.code);
                if let Some(error) = self.remote.error.clone() {
                    self.set_error("Не вдалося запустити пульт", error);
                } else if draft.enabled {
                    self.set_status("Пульт увімкнено");
                } else {
                    self.set_status("Пульт вимкнено");
                }
            }
        }
        if open {
            self.remote_draft = Some(draft);
        }
        self.remote_open = open;
    }
}
