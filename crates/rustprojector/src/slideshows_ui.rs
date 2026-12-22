//! Slideshows: image collections, PowerPoint decks and HTML pages stored in
//! the database as rendered slide images.

use crate::app::{App, PresentationJobTarget, SlideshowDraft};
use crate::icons;
use crate::presentation_import;
use crate::project::Projected;
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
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

        let show_count = self.slideshow_infos.len();
        let has_show = show
            .as_ref()
            .is_some_and(|show| show.id == self.selected_slideshow);
        let slide_count = show
            .as_ref()
            .filter(|show| show.id == self.selected_slideshow)
            .map(|show| show.slides.len());
        let count_text = if show_count == 1 {
            "1 слайд-шоу".to_string()
        } else {
            format!("{show_count} слайд-шоу")
        };
        let subtitle = match slide_count {
            Some(count) => format!("{count_text} · вибрано · слайдів: {count}"),
            None => format!("{count_text} · виберіть слайд-шоу зі списку або створіть нове"),
        };

        widgets::page_header(ui, "Слайд-шоу", &subtitle, |ui| {
            if widgets::icon_button_enabled(
                ui,
                icons::PLAY,
                "Проєктувати",
                ButtonKind::Primary,
                has_show,
            )
            .on_disabled_hover_text("Виберіть слайд-шоу, щоб проєктувати його")
            .on_hover_text("Проєктувати вибране слайд-шоу з першого слайда")
            .clicked()
            {
                project_index = Some(0);
            }
            if widgets::icon_button_enabled(
                ui,
                icons::FOLDER_OPEN,
                "Додати файли…",
                ButtonKind::Secondary,
                has_show && !importing,
            )
            .on_disabled_hover_text(if importing {
                "Дочекайтеся завершення імпорту презентації"
            } else {
                "Виберіть слайд-шоу, щоб додати до нього слайди"
            })
            .on_hover_text(
                "Зображення, PowerPoint (.pptx) або HTML. Презентації перетворюються \
                 у слайди і зберігаються в базі.",
            )
            .clicked()
            {
                add_files = true;
            }
            if widgets::icon_button_enabled(
                ui,
                icons::CALENDAR,
                "До розкладу",
                ButtonKind::Secondary,
                has_show,
            )
            .on_disabled_hover_text("Виберіть слайд-шоу, щоб додати його до розкладу")
            .clicked()
            {
                if let Some(show) = show.as_ref() {
                    self.schedule
                        .push(ScheduleItem::from_slideshow(show.clone()));
                    self.selected_schedule = self.schedule.len().saturating_sub(1);
                    self.set_status("Слайд-шоу додано до розкладу");
                }
            }
        });

        ui.add_space(ui_theme::SPACE_3);

        if importing {
            widgets::command_bar(ui, |ui| {
                ui.spinner();
                ui.label(
                    RichText::new(
                        "Імпортую презентацію. PowerPoint або Edge рендерить слайди — \
                         це може тривати кілька секунд.",
                    )
                    .weak(),
                );
            });
            ui.add_space(ui_theme::SPACE_2);
        }

        let style = ui.style().clone();
        ui.columns(2, |columns| {
            columns[0].set_width(290.0);
            widgets::card(&mut columns[0], |ui| {
                ui.set_min_height(ui.available_height());
                widgets::section_header_with(
                    ui,
                    "Усі слайд-шоу",
                    &show_count.to_string(),
                    |ui| {
                        if widgets::icon_button_enabled(
                            ui,
                            icons::ADD,
                            "Нове",
                            ButtonKind::Secondary,
                            !importing,
                        )
                        .on_disabled_hover_text("Дочекайтеся завершення імпорту презентації")
                        .on_hover_text("Створити нове слайд-шоу")
                        .clicked()
                        {
                            self.slideshow_draft = Some(SlideshowDraft {
                                name: "Нове слайд-шоу".into(),
                                info: String::new(),
                                files: Vec::new(),
                                error: None,
                            });
                        }
                    },
                );
                ui.add_space(ui_theme::SPACE_2);
                egui::ScrollArea::vertical()
                    .id_salt("slideshows-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.slideshow_infos.is_empty() {
                            widgets::empty_state(
                                ui,
                                icons::SLIDESHOW,
                                "Слайд-шоу ще немає",
                                "Натисніть «Нове», щоб створити перше слайд-шоу.",
                            );
                        }
                        for info in &self.slideshow_infos {
                            let selected = info.id == self.selected_slideshow;
                            let subtitle = if info.info.trim().is_empty() {
                                "Слайд-шоу"
                            } else {
                                info.info.trim()
                            };
                            let response = widgets::list_row(
                                ui,
                                ("slideshow-row", info.id),
                                Some(icons::SLIDESHOW),
                                &info.name,
                                subtitle,
                                selected,
                                |_| {},
                            );
                            if response.clicked() {
                                select_id = Some(info.id);
                            }
                        }
                    });
            });

            widgets::card(&mut columns[1], |ui| {
                ui.set_min_height(ui.available_height());
                let Some(current) = show
                    .as_mut()
                    .filter(|show| show.id == self.selected_slideshow)
                else {
                    if select_id.is_some() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(RichText::new("Завантаження слайд-шоу…").weak());
                        });
                    } else {
                        widgets::empty_state(
                            ui,
                            icons::SLIDESHOW,
                            "Слайд-шоу не вибрано",
                            "Виберіть слайд-шоу зі списку ліворуч або створіть нове.",
                        );
                    }
                    return;
                };

                widgets::section_header_with(
                    ui,
                    &current.name,
                    &format!("слайдів: {}", current.slides.len()),
                    |ui| {
                        if widgets::icon_button(ui, icons::DELETE, "Видалити", ButtonKind::Danger)
                            .on_hover_text("Видалити слайд-шоу разом з усіма слайдами")
                            .clicked()
                        {
                            self.slideshow_confirm_delete = true;
                        }
                    },
                );
                egui::ScrollArea::vertical()
                    .id_salt("slideshow-detail-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !current.info.trim().is_empty() {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(&current.info)
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                            );
                        }
                        ui.add_space(ui_theme::SPACE_2);
                        ui.columns(2, |fields| {
                            let weak = fields[0].style().visuals.weak_text_color();
                            fields[0].label(
                                RichText::new("Назва")
                                    .size(ui_theme::CAPTION_SIZE)
                                    .color(weak),
                            );
                            if fields[0]
                                .add(
                                    egui::TextEdit::singleline(&mut current.name)
                                        .desired_width(f32::INFINITY),
                                )
                                .changed()
                            {
                                meta_changed = true;
                            }
                            fields[1].label(
                                RichText::new("Опис")
                                    .size(ui_theme::CAPTION_SIZE)
                                    .color(weak),
                            );
                            if fields[1]
                                .add(
                                    egui::TextEdit::singleline(&mut current.info)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("необов'язково"),
                                )
                                .changed()
                            {
                                meta_changed = true;
                            }
                        });
                        ui.add_space(ui_theme::SPACE_2);
                        ui.separator();
                        ui.add_space(ui_theme::SPACE_2);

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
                            widgets::empty_state(
                                ui,
                                icons::SLIDESHOW,
                                "Слайд-шоу порожнє",
                                "Додайте зображення, PowerPoint-презентацію або HTML-сторінку.",
                            );
                        } else {
                            let gap = 12.0;
                            let avail = (ui.available_width() - 12.0).max(120.0);
                            let cols =
                                (((avail + gap) / (176.0 + gap)).floor() as usize).clamp(1, 4);
                            let tile_inner = (((avail - gap * (cols.saturating_sub(1)) as f32)
                                / cols as f32)
                                - 16.0)
                                .floor()
                                .clamp(120.0, 196.0);
                            let thumb_size = egui::vec2(tile_inner, 96.0);
                            egui::Grid::new("slides-grid")
                                .num_columns(cols)
                                .spacing([gap, gap])
                                .show(ui, |ui| {
                                    for (index, name, thumb) in &thumbs {
                                        egui::Frame::new()
                                            .fill(ui.style().visuals.faint_bg_color)
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                ui_theme::card_stroke(&style.visuals),
                                            ))
                                            .corner_radius(egui::CornerRadius::same(
                                                ui_theme::RADIUS_LG,
                                            ))
                                            .inner_margin(egui::Margin::same(8))
                                            .show(ui, |ui| {
                                                ui.set_width(tile_inner);
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 4.0;
                                                    let (rect, _) = ui.allocate_exact_size(
                                                        thumb_size,
                                                        egui::Sense::hover(),
                                                    );
                                                    let mut texture_opt = None;
                                                    if let Some(bytes) = thumb {
                                                        if let Some(texture) = self.images.texture(
                                                            ui.ctx(),
                                                            "slide-thumb",
                                                            bytes,
                                                        ) {
                                                            let size = texture.size_vec2();
                                                            let scale = (thumb_size.x / size.x)
                                                                .min(thumb_size.y / size.y)
                                                                .max(0.01);
                                                            let img_size = size * scale;
                                                            let img_rect =
                                                                egui::Rect::from_center_size(
                                                                    rect.center(),
                                                                    img_size,
                                                                );
                                                            ui.put(
                                                                img_rect,
                                                                egui::Image::new((
                                                                    texture.id(),
                                                                    img_size,
                                                                ))
                                                                .corner_radius(5),
                                                            );
                                                            texture_opt = Some(texture);
                                                        }
                                                    }
                                                    if texture_opt.is_none() {
                                                        ui.painter().rect_filled(
                                                            rect,
                                                            egui::CornerRadius::same(
                                                                ui_theme::RADIUS_MD,
                                                            ),
                                                            ui_theme::card_stroke(&style.visuals),
                                                        );
                                                    }
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{}. {}",
                                                                index + 1,
                                                                name
                                                            ))
                                                            .font(egui::FontId::proportional(
                                                                ui_theme::CAPTION_SIZE,
                                                            ))
                                                            .weak(),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(name);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 2.0;
                                                        if widgets::icon_action(
                                                            ui,
                                                            icons::PLAY,
                                                            "Показати з цього слайда",
                                                            false,
                                                            true,
                                                        )
                                                        .clicked()
                                                        {
                                                            project_index = Some(*index);
                                                        }
                                                        if widgets::icon_action(
                                                            ui,
                                                            icons::CHEVRON_UP,
                                                            "Перемістити вище",
                                                            false,
                                                            *index > 0,
                                                        )
                                                        .clicked()
                                                        {
                                                            move_up = Some(*index);
                                                        }
                                                        if widgets::icon_action(
                                                            ui,
                                                            icons::CHEVRON_DOWN,
                                                            "Перемістити нижче",
                                                            false,
                                                            *index + 1 < thumbs.len(),
                                                        )
                                                        .clicked()
                                                        {
                                                            move_down = Some(*index);
                                                        }
                                                        if widgets::icon_action(
                                                            ui,
                                                            icons::CLOSE,
                                                            "Видалити слайд",
                                                            false,
                                                            true,
                                                        )
                                                        .clicked()
                                                        {
                                                            remove = Some(*index);
                                                        }
                                                    });
                                                });
                                            });
                                        if (index + 1) % cols == 0 {
                                            ui.end_row();
                                        }
                                    }
                                    if !thumbs.len().is_multiple_of(cols) {
                                        ui.end_row();
                                    }
                                });
                        }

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

                        ui.add_space(ui_theme::SPACE_2);
                        ui.horizontal_wrapped(|ui| {
                            if widgets::icon_button_enabled(
                                ui,
                                icons::FOLDER_OPEN,
                                "Додати файли…",
                                ButtonKind::Secondary,
                                !importing,
                            )
                            .on_disabled_hover_text("Дочекайтеся завершення імпорту презентації")
                            .clicked()
                            {
                                add_files = true;
                            }
                            ui.label(
                                RichText::new(
                                    "PPTX і HTML перетворюються у нерухомі слайди. \
                             Анімації та відео з презентацій не переносяться.",
                                )
                                .size(ui_theme::CAPTION_SIZE)
                                .weak(),
                            );
                        });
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
                    icons::SLIDESHOW,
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
                                ui.columns(2, |fields| {
                                    let weak = fields[0].style().visuals.weak_text_color();
                                    fields[0].label(
                                        RichText::new("Назва")
                                            .size(ui_theme::CAPTION_SIZE)
                                            .color(weak),
                                    );
                                    fields[0].add(
                                        egui::TextEdit::singleline(&mut draft.name)
                                            .desired_width(f32::INFINITY),
                                    );
                                    fields[1].label(
                                        RichText::new("Опис")
                                            .size(ui_theme::CAPTION_SIZE)
                                            .color(weak),
                                    );
                                    fields[1].add(
                                        egui::TextEdit::singleline(&mut draft.info)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("необов'язково"),
                                    );
                                });
                                ui.add_space(ui_theme::SPACE_3);
                                widgets::section_header(ui, "Файли", &format!("{}", draft.files.len()));
                                ui.add_space(ui_theme::SPACE_2);
                                ui.horizontal_wrapped(|ui| {
                                    if widgets::icon_button(
                                        ui,
                                        icons::FOLDER_OPEN,
                                        "Додати файли…",
                                        ButtonKind::Secondary,
                                    )
                                    .clicked()
                                    {
                                        for path in presentation_import::pick_files() {
                                            draft.files.push(path);
                                        }
                                        draft.error = None;
                                    }
                                    if widgets::icon_button_enabled(
                                        ui,
                                        icons::DELETE,
                                        "Очистити список",
                                        ButtonKind::Secondary,
                                        !draft.files.is_empty(),
                                    )
                                    .clicked()
                                    {
                                        draft.files.clear();
                                    }
                                });
                                ui.add_space(ui_theme::SPACE_2);
                                egui::Frame::new()
                                    .fill(ui.style().visuals.faint_bg_color)
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        ui_theme::card_stroke(&visuals),
                                    ))
                                    .corner_radius(egui::CornerRadius::same(ui_theme::RADIUS_LG))
                                    .inner_margin(egui::Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if draft.files.is_empty() {
                                            widgets::empty_state(
                                                ui,
                                                icons::SLIDESHOW,
                                                "Файлів ще немає",
                                                "Додайте зображення, презентацію PowerPoint або HTML-сторінку.",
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
                                                    let file_name = path
                                                        .file_name()
                                                        .map(|name| {
                                                            name.to_string_lossy().to_string()
                                                        })
                                                        .unwrap_or_else(|| file.clone());
                                                    let subtitle = format!(
                                                        "{} · {}",
                                                        kind.map(|kind| kind.label())
                                                            .unwrap_or("Файл"),
                                                        path.parent()
                                                            .map(|parent| parent
                                                                .display()
                                                                .to_string())
                                                            .unwrap_or_default()
                                                    );
                                                    let icon = kind
                                                        .map(|kind| kind.icon())
                                                        .unwrap_or(icons::PAGE);
                                                    let _ = widgets::list_row(
                                                        ui,
                                                        ("slideshow-draft-file", index),
                                                        Some(icon),
                                                        &file_name,
                                                        &subtitle,
                                                        false,
                                                        |ui| {
                                                            if widgets::icon_action(
                                                                ui,
                                                                icons::CLOSE,
                                                                "Прибрати файл зі списку",
                                                                false,
                                                                true,
                                                            )
                                                            .clicked()
                                                            {
                                                                remove = Some(index);
                                                            }
                                                        },
                                                    );
                                                }
                                            });
                                        if let Some(index) = remove {
                                            draft.files.remove(index);
                                        }
                                    });
                                if let Some(error) = draft.error.as_deref() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(error).color(ui_theme::danger(&visuals)),
                                    );
                                }
                                ui.add_space(ui_theme::SPACE_2);
                                ui.label(
                                    RichText::new(
                                        "PowerPoint відкривається через Microsoft PowerPoint, \
                                         HTML — через Microsoft Edge. Для конвертації потрібен \
                                         один із цих компонентів Windows.",
                                    )
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                                );
                            });
                    });

                widgets::dialog_footer_split(
                    ui,
                    |ui| {
                        if draft.name.trim().is_empty() {
                            ui.label(
                                RichText::new("Вкажіть назву слайд-шоу")
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                            );
                        }
                    },
                    |ui| {
                        if widgets::icon_button_enabled(
                            ui,
                            icons::CHECK,
                            "Створити",
                            ButtonKind::Primary,
                            !draft.name.trim().is_empty(),
                        )
                        .on_disabled_hover_text("Вкажіть назву слайд-шоу")
                        .clicked()
                        {
                            create = true;
                        }
                        if widgets::button(ui, "Скасувати", ButtonKind::Secondary).clicked() {
                            cancel = true;
                        }
                    },
                );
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
                    icons::DELETE,
                    "Видалити слайд-шоу?",
                    "Цю дію не можна скасувати",
                ) {
                    cancel = true;
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.label(format!("Видалити «{name}» разом з усіма слайдами?"));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Файли на диску не видаляються.")
                                .size(ui_theme::CAPTION_SIZE)
                                .weak(),
                        );
                    });
                widgets::dialog_footer(ui, |ui| {
                    if widgets::icon_button(ui, icons::DELETE, "Так, видалити", ButtonKind::Danger)
                        .clicked()
                    {
                        confirm = true;
                    }
                    if widgets::button(ui, "Скасувати", ButtonKind::Secondary).clicked() {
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
