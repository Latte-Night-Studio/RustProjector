//! Slideshows: image collections, PowerPoint decks and HTML pages stored in
//! the database as rendered slide images.

use crate::app::{App, PresentationJobTarget, SlideshowDraft};
use crate::presentation_import;
use crate::project::Projected;
use crate::ui_theme;
use crate::widgets;
use eframe::egui::{self, RichText};
use rp_core::slideshow::load_slide_image;
use rp_core::{ScheduleItem, SlideShow};

impl App {
    pub fn slideshows_tab(&mut self, ui: &mut egui::Ui) {
        let mut show = self.current_slideshow.take();
        let mut changed = false;
        let mut meta_changed = false;
        let mut add_files = false;
        let mut project_index = None;
        let mut select_id = None;
        let importing = self.presentation_job.is_some();

        ui.horizontal_wrapped(|ui| {
            ui.heading("Слайд-шоу");
            ui.add_space(4.0);
            if ui
                .add_enabled(!importing, egui::Button::new("➕ Нове слайд-шоу..."))
                .on_disabled_hover_text("Дочекайтеся завершення імпорту презентації")
                .clicked()
            {
                self.slideshow_draft = Some(SlideshowDraft {
                    name: "Нове слайд-шоу".into(),
                    info: String::new(),
                    files: Vec::new(),
                    error: None,
                });
            }
            let has_show = show
                .as_ref()
                .is_some_and(|show| show.id == self.selected_slideshow);
            if ui
                .add_enabled(
                    has_show && !importing,
                    egui::Button::new("📥 Додати файли..."),
                )
                .on_hover_text(
                    "Зображення, PowerPoint (.pptx) або HTML. Презентації перетворюються \
                     у слайди і зберігаються в базі.",
                )
                .clicked()
            {
                add_files = true;
            }
            ui.separator();
            if ui
                .add_enabled(has_show, egui::Button::new("▶ Проєктувати"))
                .clicked()
            {
                project_index = Some(0);
            }
            if ui
                .add_enabled(has_show, egui::Button::new("＋ До розкладу"))
                .clicked()
            {
                if let Some(show) = show.as_ref() {
                    self.schedule
                        .push(ScheduleItem::from_slideshow(show.clone()));
                    self.selected_schedule = self.schedule.len().saturating_sub(1);
                    self.set_status("Слайд-шоу додано до розкладу");
                }
            }
            if ui
                .add_enabled(has_show, egui::Button::new("🗑 Видалити"))
                .clicked()
            {
                self.slideshow_confirm_delete = true;
            }
        });
        ui.separator();

        if importing {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    ui_theme::card_stroke(&ui.style().visuals),
                ))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(
                                "Імпортую презентацію. PowerPoint або Edge рендерить слайди — \
                                 це може тривати кілька секунд.",
                            )
                            .weak(),
                        );
                    });
                });
            ui.add_space(4.0);
        }

        let style = ui.style().clone();
        ui.columns(2, |columns| {
            columns[0].set_width(270.0);
            egui::Frame::group(&style).show(&mut columns[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Усі слайд-шоу").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", self.slideshow_infos.len()))
                                .small()
                                .weak(),
                        );
                    });
                });
                egui::ScrollArea::vertical()
                    .id_salt("slideshows-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.slideshow_infos.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Слайд-шоу ще немає.").weak());
                        }
                        for info in &self.slideshow_infos {
                            let selected = info.id == self.selected_slideshow;
                            let mut response = ui.selectable_label(selected, &info.name);
                            if !info.info.trim().is_empty() {
                                response = response.on_hover_text(widgets::one_line(&info.info));
                            }
                            if response.clicked() {
                                select_id = Some(info.id);
                            }
                        }
                    });
            });

            egui::Frame::group(&style).show(&mut columns[1], |ui| {
                let Some(current) = show
                    .as_mut()
                    .filter(|show| show.id == self.selected_slideshow)
                else {
                    ui.add_space(12.0);
                    if select_id.is_some() {
                        ui.label(RichText::new("Завантаження слайд-шоу...").weak());
                    } else {
                        ui.label(RichText::new("Виберіть слайд-шоу або створіть нове.").weak());
                    }
                    return;
                };

                ui.horizontal_wrapped(|ui| {
                    ui.heading(&current.name);
                    ui.label(
                        RichText::new(format!("слайдів: {}", current.slides.len()))
                            .weak()
                            .small(),
                    );
                });
                if !current.info.trim().is_empty() {
                    ui.label(RichText::new(&current.info).weak());
                }
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("Назва");
                    if ui
                        .add(egui::TextEdit::singleline(&mut current.name).desired_width(280.0))
                        .changed()
                    {
                        meta_changed = true;
                    }
                    ui.label("Опис");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut current.info)
                                .desired_width(300.0)
                                .hint_text("необов'язково"),
                        )
                        .changed()
                    {
                        meta_changed = true;
                    }
                });
                ui.add_space(4.0);

                let thumbs: Vec<(usize, String, Option<Vec<u8>>)> = current
                    .slides
                    .iter()
                    .enumerate()
                    .map(|(index, slide)| {
                        (
                            index,
                            slide.name.clone(),
                            slide
                                .image_small
                                .clone()
                                .or_else(|| slide.image_preview.clone())
                                .or_else(|| slide.image.clone()),
                        )
                    })
                    .collect();
                let mut move_up = None;
                let mut move_down = None;
                let mut remove = None;

                if current.slides.is_empty() {
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            ui_theme::card_stroke(&style.visuals),
                        ))
                        .corner_radius(egui::CornerRadius::same(9))
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Слайд-шоу порожнє.").strong().size(15.0));
                            ui.label(
                                RichText::new(
                                    "Додайте зображення, PowerPoint-презентацію або HTML-сторінку.",
                                )
                                .weak(),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add_enabled(!importing, egui::Button::new("📥 Додати файли..."))
                                .clicked()
                            {
                                add_files = true;
                            }
                        });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("slideshow-slides")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Grid::new("slides-grid")
                                .num_columns(3)
                                .spacing([12.0, 12.0])
                                .show(ui, |ui| {
                                    for (index, name, thumb) in &thumbs {
                                        egui::Frame::new()
                                            .fill(ui.visuals().faint_bg_color)
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                ui_theme::card_stroke(&style.visuals),
                                            ))
                                            .corner_radius(egui::CornerRadius::same(8))
                                            .inner_margin(egui::Margin::same(8))
                                            .show(ui, |ui| {
                                                ui.set_width(180.0);
                                                ui.set_height(152.0);
                                                if let Some(bytes) = thumb {
                                                    if let Some(texture) = self.images.texture(
                                                        ui.ctx(),
                                                        "slide-thumb",
                                                        bytes,
                                                    ) {
                                                        let size = texture.size_vec2();
                                                        let scale = (170.0 / size.x)
                                                            .min(92.0 / size.y)
                                                            .max(0.01);
                                                        ui.add(
                                                            egui::Image::new((
                                                                texture.id(),
                                                                size * scale,
                                                            ))
                                                            .corner_radius(5),
                                                        );
                                                    }
                                                } else {
                                                    ui.allocate_space(egui::vec2(170.0, 92.0));
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}. {}",
                                                        index + 1,
                                                        name
                                                    ))
                                                    .font(egui::FontId::proportional(12.0))
                                                    .weak(),
                                                );
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .small_button("▶")
                                                        .on_hover_text("Показати з цього слайда")
                                                        .clicked()
                                                    {
                                                        project_index = Some(*index);
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            *index > 0,
                                                            egui::Button::new("↑").small(),
                                                        )
                                                        .on_hover_text("Перемістити вище")
                                                        .clicked()
                                                    {
                                                        move_up = Some(*index);
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            *index + 1 < thumbs.len(),
                                                            egui::Button::new("↓").small(),
                                                        )
                                                        .on_hover_text("Перемістити нижче")
                                                        .clicked()
                                                    {
                                                        move_down = Some(*index);
                                                    }
                                                    if ui
                                                        .small_button("✖")
                                                        .on_hover_text("Видалити слайд")
                                                        .clicked()
                                                    {
                                                        remove = Some(*index);
                                                    }
                                                });
                                            });
                                        if index % 3 == 2 {
                                            ui.end_row();
                                        }
                                    }
                                    if !thumbs.len().is_multiple_of(3) {
                                        ui.end_row();
                                    }
                                });
                        });

                    if let Some(index) = move_up {
                        if index > 0 {
                            current.slides.swap(index, index - 1);
                            changed = true;
                        }
                    }
                    if let Some(index) = move_down {
                        if index + 1 < current.slides.len() {
                            current.slides.swap(index, index + 1);
                            changed = true;
                        }
                    }
                    if let Some(index) = remove {
                        current.slides.remove(index);
                        changed = true;
                    }
                }

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!importing, egui::Button::new("📥 Додати файли..."))
                        .clicked()
                    {
                        add_files = true;
                    }
                    ui.label(
                        RichText::new(
                            "PPTX і HTML перетворюються у нерухомі слайди. \
                             Анімації та відео з презентацій не переносяться.",
                        )
                        .small()
                        .weak(),
                    );
                });
            });
        });

        if let Some(id) = select_id {
            if id != self.selected_slideshow {
                if let Some(current) = show.as_ref() {
                    if current.id == self.selected_slideshow {
                        if changed {
                            if let Some(mut current) = show.take() {
                                if let Err(err) = current.save(&self.db) {
                                    self.set_error("Не вдалося зберегти слайд-шоу", err);
                                    self.current_slideshow = Some(current);
                                    return;
                                }
                            }
                        } else if meta_changed {
                            if let Err(err) = current.save_info(&self.db) {
                                self.set_error("Не вдалося зберегти назву слайд-шоу", err);
                                self.current_slideshow = show;
                                return;
                            }
                        }
                    }
                }
                self.selected_slideshow = id;
                self.slideshow_loaded_id = 0;
                self.current_slideshow = None;
                return;
            }
        }

        if add_files {
            let id = self.selected_slideshow;
            let start_order = show
                .as_ref()
                .filter(|show| show.id == id)
                .map(|show| show.slides.len() as i32)
                .unwrap_or(0);
            let paths = presentation_import::pick_files();
            if !paths.is_empty() {
                self.start_presentation_import(
                    PresentationJobTarget::ExistingShow { id },
                    paths,
                    start_order,
                );
            }
        }

        if let Some(index) = project_index {
            if let Some(current) = show
                .as_ref()
                .filter(|show| show.id == self.selected_slideshow)
            {
                self.project_slideshow(current, index);
            }
        }

        if let Some(mut current) = show {
            if current.id == self.selected_slideshow {
                if changed {
                    match current.save(&self.db) {
                        Ok(()) => {
                            self.slideshow_loaded_id = current.id;
                            self.reload_slideshows();
                            self.current_slideshow = Some(current);
                            if self.error.is_none() {
                                self.set_status("Слайд-шоу збережено");
                            }
                        }
                        Err(err) => {
                            self.set_error("Не вдалося зберегти слайд-шоу", err);
                            self.current_slideshow = Some(current);
                        }
                    }
                } else {
                    if meta_changed {
                        match current.save_info(&self.db) {
                            Ok(()) => {
                                self.reload_slideshows();
                                self.current_slideshow = Some(current);
                            }
                            Err(err) => {
                                self.set_error("Не вдалося зберегти назву слайд-шоу", err);
                                self.current_slideshow = Some(current);
                            }
                        }
                    } else {
                        self.slideshow_loaded_id = current.id;
                        self.current_slideshow = Some(current);
                    }
                }
            } else {
                self.slideshow_loaded_id = 0;
                self.current_slideshow = None;
            }
        }

        if self.slideshow_confirm_delete {
            self.slideshow_delete_dialog(ui.ctx());
        }
    }

    pub fn project_slideshow(&mut self, show: &SlideShow, index: usize) {
        let slides: Vec<Projected> = show
            .slides
            .iter()
            .map(|slide| {
                if let Some(bytes) = load_slide_image(slide) {
                    Projected::Image {
                        bytes,
                        label: slide.name.clone(),
                    }
                } else {
                    Projected::Blank {
                        label: slide.name.clone(),
                    }
                }
            })
            .collect();
        if slides.is_empty() {
            self.set_error("Нічого проєктувати", "слайд-шоу не містить слайдів");
            return;
        }
        self.start_presentation(format!("Слайд-шоу — {}", show.name), slides, index);
    }

    pub fn slideshow_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.slideshow_draft.take() else {
            return;
        };
        let mut create = false;
        let mut cancel = false;
        let visuals = ctx.style().visuals.clone();
        let width = widgets::dialog_width(ctx, 720.0);
        let height = widgets::dialog_height(ctx, 680.0);

        egui::Modal::new(egui::Id::new("slideshow-create-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_height(height);
                if widgets::dialog_header(
                    ui,
                    "🖼",
                    "Нове слайд-шоу",
                    "Зображення, PowerPoint або HTML — все в одному списку",
                ) {
                    cancel = true;
                }

                let body_height = (height - 132.0).max(160.0);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_height(body_height);
                        egui::ScrollArea::vertical()
                            .id_salt("slideshow-draft-scroll")
                            .max_height(body_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Grid::new("slideshow-draft-fields")
                                    .num_columns(2)
                                    .spacing([10.0, 8.0])
                                    .show(ui, |ui| {
                                        ui.label("Назва");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut draft.name)
                                                .desired_width(440.0),
                                        );
                                        ui.end_row();
                                        ui.label("Опис");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut draft.info)
                                                .desired_width(440.0)
                                                .hint_text("необов'язково"),
                                        );
                                        ui.end_row();
                                    });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui.button("📥 Додати файли...").clicked() {
                                        for path in presentation_import::pick_files() {
                                            draft.files.push(path);
                                        }
                                        draft.error = None;
                                    }
                                    if ui
                                        .add_enabled(
                                            !draft.files.is_empty(),
                                            egui::Button::new("Очистити список"),
                                        )
                                        .clicked()
                                    {
                                        draft.files.clear();
                                    }
                                    ui.label(
                                        RichText::new(format!("файлів: {}", draft.files.len()))
                                            .weak(),
                                    );
                                });
                                ui.add_space(4.0);
                                egui::Frame::new()
                                    .fill(ui.visuals().faint_bg_color)
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        ui_theme::card_stroke(&visuals),
                                    ))
                                    .corner_radius(egui::CornerRadius::same(9))
                                    .inner_margin(egui::Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if draft.files.is_empty() {
                                            ui.label(
                                                RichText::new(
                                                    "Список порожній. Можна створити порожнє \
                                                     слайд-шоу і додати файли пізніше.",
                                                )
                                                .weak(),
                                            );
                                        }
                                        let mut remove = None;
                                        egui::ScrollArea::vertical()
                                            .id_salt("slideshow-draft-files")
                                            .max_height(240.0)
                                            .show(ui, |ui| {
                                                for (index, file) in draft.files.iter().enumerate()
                                                {
                                                    let path = std::path::Path::new(file);
                                                    let kind =
                                                        presentation_import::kind_for_path(path);
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            kind.map(|kind| kind.icon())
                                                                .unwrap_or("📄"),
                                                        );
                                                        ui.vertical(|ui| {
                                                            ui.label(
                                                                path.file_name()
                                                                    .map(|name| {
                                                                        name.to_string_lossy()
                                                                            .to_string()
                                                                    })
                                                                    .unwrap_or_else(|| {
                                                                        file.clone()
                                                                    }),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{} · {}",
                                                                    kind.map(|kind| kind.label())
                                                                        .unwrap_or("Файл"),
                                                                    path.parent()
                                                                        .map(|parent| parent
                                                                            .display()
                                                                            .to_string())
                                                                        .unwrap_or_default()
                                                                ))
                                                                .small()
                                                                .weak(),
                                                            );
                                                        });
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui.small_button("✖").clicked()
                                                                {
                                                                    remove = Some(index);
                                                                }
                                                            },
                                                        );
                                                    });
                                                }
                                            });
                                        if let Some(index) = remove {
                                            draft.files.remove(index);
                                        }
                                    });
                                if let Some(error) = draft.error.as_deref() {
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(error).color(visuals.error_fg_color));
                                }
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(
                                        "PowerPoint відкривається через Microsoft PowerPoint, \
                                         HTML — через Microsoft Edge. Для конвертації потрібен \
                                         один із цих компонентів Windows.",
                                    )
                                    .small()
                                    .weak(),
                                );
                            });
                    });

                widgets::dialog_footer(ui, |ui| {
                    if ui
                        .add_enabled(
                            !draft.name.trim().is_empty(),
                            widgets::accent_button("Створити", &visuals),
                        )
                        .clicked()
                    {
                        create = true;
                    }
                    if ui.button("Скасувати").clicked() {
                        cancel = true;
                    }
                    if draft.name.trim().is_empty() {
                        ui.label(RichText::new("Вкажіть назву слайд-шоу").small().weak());
                    }
                });
            });

        if create {
            if draft.name.trim().is_empty() {
                draft.error = Some("Вкажіть назву слайд-шоу.".into());
                self.slideshow_draft = Some(draft);
                return;
            }
            if draft.files.is_empty() {
                let mut show = SlideShow {
                    id: 0,
                    name: draft.name.trim().to_string(),
                    info: draft.info.clone(),
                    slides: Vec::new(),
                };
                match show.save(&self.db) {
                    Ok(()) => {
                        self.selected_slideshow = show.id;
                        self.slideshow_loaded_id = 0;
                        self.reload_slideshows();
                        self.set_status("Слайд-шоу створено");
                    }
                    Err(err) => {
                        draft.error = Some(format!("Не вдалося створити слайд-шоу: {err}"));
                        self.slideshow_draft = Some(draft);
                    }
                }
                return;
            }
            let target = PresentationJobTarget::NewShow {
                name: draft.name.trim().to_string(),
                info: draft.info.clone(),
                files: draft.files.clone(),
            };
            if !self.start_presentation_import(target, draft.files.clone(), 0) {
                draft.error =
                    Some("Інший імпорт уже виконується. Дочекайтеся його завершення.".into());
                self.slideshow_draft = Some(draft);
            }
        } else if !cancel {
            self.slideshow_draft = Some(draft);
        }
    }

    pub fn slideshow_delete_dialog(&mut self, ctx: &egui::Context) {
        if !self.slideshow_confirm_delete {
            return;
        }
        let name = self
            .slideshow_infos
            .iter()
            .find(|info| info.id == self.selected_slideshow)
            .map(|info| info.name.clone())
            .unwrap_or_else(|| "слайд-шоу".into());
        let mut confirm = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("slideshow-delete-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(widgets::dialog_width(ctx, 460.0));
                if widgets::dialog_header(
                    ui,
                    "🗑",
                    "Видалити слайд-шоу?",
                    "Цю дію не можна скасувати",
                ) {
                    cancel = true;
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.label(format!("Видалити «{name}» разом з усіма слайдами?"));
                    });
                widgets::dialog_footer(ui, |ui| {
                    if ui.add(egui::Button::new("Так, видалити")).clicked() {
                        confirm = true;
                    }
                    if ui.button("Скасувати").clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            if self.selected_slideshow > 0 {
                match SlideShow::delete(&self.db, self.selected_slideshow) {
                    Ok(()) => {
                        self.current_slideshow = None;
                        self.slideshow_loaded_id = 0;
                        self.selected_slideshow = 0;
                        self.reload_slideshows();
                        self.set_status("Слайд-шоу видалено");
                    }
                    Err(err) => self.set_error("Не вдалося видалити слайд-шоу", err),
                }
            }
            self.slideshow_confirm_delete = false;
        } else if cancel {
            self.slideshow_confirm_delete = false;
        }
    }
}
