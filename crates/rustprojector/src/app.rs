//! Application shell: shared state, menus, tabs and the projector viewport.

use crate::icons::{self, Icon};
use crate::project::{ImageCache, Presentation, Projected};
use crate::remote::RemoteService;
use crate::settings_ui::SettingsPage;
use crate::songs_ui;
use crate::ui_theme;
use crate::widgets::{self, ButtonKind};
use eframe::egui::{self, Key, ViewportBuilder, ViewportCommand, ViewportId};
use rp_core::theme::ThemeInfo;
use rp_core::{
    Announcement, BibleSearch, BibleSession, BibleVersion, Database, MediaItem, ScheduleItem,
    Settings, SlideShow, SlideShowInfo, SlideShowItem, Song, Songbook, Theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Songs,
    Bible,
    Announcements,
    Slideshows,
    Media,
    Schedule,
    Settings,
}

/// Content tabs in the order shown in the application header.
pub const CONTENT_TABS: [(Tab, Icon, &str, &str); 6] = [
    (Tab::Songs, icons::MUSIC, "Пісні", "Ctrl+1"),
    (Tab::Bible, icons::LIBRARY, "Біблія", "Ctrl+2"),
    (Tab::Announcements, icons::MEGAPHONE, "Оголошення", "Ctrl+3"),
    (Tab::Slideshows, icons::SLIDESHOW, "Слайд-шоу", "Ctrl+4"),
    (Tab::Media, icons::PHOTO, "Медіа", "Ctrl+5"),
    (Tab::Schedule, icons::CALENDAR, "Розклад", "Ctrl+6"),
];

impl Tab {
    fn next(self) -> Self {
        match self {
            Self::Songs => Self::Bible,
            Self::Bible => Self::Announcements,
            Self::Announcements => Self::Slideshows,
            Self::Slideshows => Self::Media,
            Self::Media => Self::Schedule,
            Self::Schedule | Self::Settings => Self::Songs,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::Songs | Self::Settings => Self::Schedule,
            Self::Bible => Self::Songs,
            Self::Announcements => Self::Bible,
            Self::Slideshows => Self::Announcements,
            Self::Media => Self::Slideshows,
            Self::Schedule => Self::Media,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSection {
    Bible,
    Song,
    Announce,
    Passive,
}

pub struct SlideshowDraft {
    pub name: String,
    pub info: String,
    pub files: Vec<String>,
    pub error: Option<String>,
}

/// Where the rendered slides of a background presentation import go.
pub enum PresentationJobTarget {
    NewShow {
        name: String,
        info: String,
        files: Vec<String>,
    },
    ExistingShow {
        id: i64,
    },
}

/// A PowerPoint/HTML import running on a worker thread so the UI keeps
/// repainting while PowerPoint or Edge does the rendering.
pub struct PresentationJob {
    pub target: PresentationJobTarget,
    pub receiver: std::sync::mpsc::Receiver<Result<Vec<SlideShowItem>, String>>,
}

pub struct App {
    pub db: Database,
    pub settings: Settings,
    pub theme_infos: Vec<ThemeInfo>,
    pub theme: Theme,
    pub tab: Tab,
    pub settings_page: SettingsPage,
    pub settings_search: String,

    pub status: String,
    pub error: Option<String>,
    pub about_open: bool,
    pub remote: RemoteService,
    pub remote_open: bool,
    pub remote_draft: Option<crate::remote_ui::RemoteDraft>,

    pub songs: Vec<Song>,
    pub songbooks: Vec<Songbook>,
    pub song_search: String,
    pub songbook_filter: i64,
    pub selected_song: i64,
    pub song_editor: Option<songs_ui::SongEditor>,
    pub show_songbooks: bool,
    pub selected_songbook: i64,
    pub songbook_manage_search: String,
    pub songbook_confirm_delete: i64,
    pub new_songbook_name: String,
    pub new_songbook_info: String,
    pub songbook_edit: Option<(i64, String, String)>,

    pub bible_versions: Vec<BibleVersion>,
    pub bible_version_id: i64,
    pub bible_session: Option<BibleSession>,
    pub bible_book: i32,
    pub bible_chapter: i32,
    /// (version id, book id, chapter) for which the verse list was last shown.
    pub bible_verse_view: Option<(i64, i32, i32)>,
    /// Verse to scroll into view on the next frame (after picking a search result).
    pub bible_reveal_verse: Option<String>,
    pub bible_selection: Vec<String>,
    pub bible_search: String,
    pub bible_all_words: bool,
    pub bible_scope_current: bool,
    pub bible_results: Vec<BibleSearch>,
    /// Whether the floating search-results popup is shown above the search bar.
    pub bible_search_open: bool,
    pub bible_extra_sessions: std::collections::HashMap<i64, BibleSession>,
    pub show_bible_manager: bool,
    pub selected_bible_version: i64,
    pub bible_manage_search: String,
    pub bible_confirm_delete: i64,
    pub bible_catalog: crate::bible_catalog::BibleCatalog,

    pub announcements: Vec<Announcement>,
    pub announcement_editor: Option<Announcement>,

    pub slideshow_infos: Vec<SlideShowInfo>,
    pub selected_slideshow: i64,
    pub current_slideshow: Option<SlideShow>,
    pub slideshow_loaded_id: i64,
    pub slideshow_draft: Option<SlideshowDraft>,
    pub slideshow_confirm_delete: bool,
    pub presentation_job: Option<PresentationJob>,

    pub media: Vec<MediaItem>,
    pub selected_media: usize,

    pub schedule: Vec<ScheduleItem>,
    pub selected_schedule: usize,

    pub theme_display: i32,
    pub theme_section: ThemeSection,

    pub presentation: Presentation,
    pub projector_open: bool,
    pub last_video: Option<(String, usize, String)>,
    pub images: ImageCache,
    pub monitors: Vec<(i32, i32, i32, i32)>,
    pub update: crate::updater::UpdateState,
    last_dark: bool,
    tab_scroll: Option<f32>,
    tabs_overflow: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> anyhow::Result<Self> {
        install_fonts(&cc.egui_ctx);
        ui_theme::install(&cc.egui_ctx);
        let last_dark = cc.egui_ctx.theme() == egui::Theme::Dark;
        widgets::apply_window_chrome(cc, last_dark);

        let db = Database::open_default()?;
        let mut settings = Settings::load(&db)?;
        let theme_id = if settings.general.current_theme_id > 0 {
            settings.general.current_theme_id
        } else {
            Theme::ensure_default(&db)?
        };
        let mut theme = Theme::load(&db, theme_id)?;
        if theme.migrate_legacy_default() {
            if let Err(err) = theme.save_update(&db) {
                eprintln!("failed to migrate the default theme: {err}");
            }
        }
        settings.general.current_theme_id = theme.theme_id;

        if crate::remote::ensure_access_code(&mut settings) {
            if let Err(err) = settings.save(&db) {
                eprintln!("failed to save generated remote access code: {err}");
            }
        }
        let remote = RemoteService::new(&settings.remote, db.path());

        let mut app = App {
            db,
            settings,
            theme_infos: Vec::new(),
            theme,
            tab: Tab::Songs,
            settings_page: SettingsPage::General,
            settings_search: String::new(),
            status: String::new(),
            error: None,
            about_open: false,
            remote,
            remote_open: false,
            remote_draft: None,
            songs: Vec::new(),
            songbooks: Vec::new(),
            song_search: String::new(),
            songbook_filter: 0,
            selected_song: 0,
            song_editor: None,
            show_songbooks: false,
            selected_songbook: 0,
            songbook_manage_search: String::new(),
            songbook_confirm_delete: 0,
            new_songbook_name: String::new(),
            new_songbook_info: String::new(),
            songbook_edit: None,
            bible_versions: Vec::new(),
            bible_version_id: 0,
            bible_session: None,
            bible_book: 0,
            bible_chapter: 1,
            bible_verse_view: None,
            bible_reveal_verse: None,
            bible_selection: Vec::new(),
            bible_search: String::new(),
            bible_all_words: false,
            bible_scope_current: false,
            bible_results: Vec::new(),
            bible_search_open: false,
            bible_extra_sessions: std::collections::HashMap::new(),
            show_bible_manager: false,
            selected_bible_version: 0,
            bible_manage_search: String::new(),
            bible_confirm_delete: 0,
            bible_catalog: crate::bible_catalog::BibleCatalog::default(),
            announcements: Vec::new(),
            announcement_editor: None,
            slideshow_infos: Vec::new(),
            selected_slideshow: 0,
            current_slideshow: None,
            slideshow_loaded_id: 0,
            slideshow_draft: None,
            slideshow_confirm_delete: false,
            presentation_job: None,
            media: Vec::new(),
            selected_media: 0,
            schedule: Vec::new(),
            selected_schedule: 0,
            theme_display: 1,
            theme_section: ThemeSection::Bible,
            presentation: Presentation::default(),
            projector_open: false,
            last_video: None,
            images: ImageCache::default(),
            monitors: widgets::monitor_rects(),
            update: crate::updater::UpdateState::default(),
            last_dark,
            tab_scroll: None,
            tabs_overflow: false,
        };
        app.reload_all();
        app.update.check_at_startup();
        Ok(app)
    }

    pub fn reload_all(&mut self) {
        self.reload_songs();
        self.reload_announcements();
        self.reload_slideshows();
        self.reload_media();
        self.reload_themes();
        self.reload_bible_versions();
        if self.selected_song == 0 {
            self.selected_song = self.songs.first().map(|s| s.song_id).unwrap_or(0);
        }
        if self.selected_announcement_id() == 0 {
            self.announcement_editor = self.announcements.first().cloned();
        }
        if self.selected_slideshow == 0 {
            self.selected_slideshow = self.slideshow_infos.first().map(|s| s.id).unwrap_or(0);
        }
        self.ensure_slideshow_loaded();
        self.sync_bible_primary_from_settings();
    }

    pub fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.error = None;
    }

    pub fn set_error(&mut self, context: &str, error: impl std::fmt::Display) {
        self.error = Some(format!("{context}: {error}"));
    }

    pub fn reload_songs(&mut self) {
        match Song::load_all(&self.db) {
            Ok(songs) => {
                self.songs = songs;
                if !self.songs.iter().any(|s| s.song_id == self.selected_song) {
                    self.selected_song = self.songs.first().map(|s| s.song_id).unwrap_or(0);
                }
            }
            Err(err) => self.set_error("Не вдалося завантажити пісні", err),
        }
        match Songbook::load_all(&self.db) {
            Ok(books) => self.songbooks = books,
            Err(err) => self.set_error("Не вдалося завантажити збірники", err),
        }
        if !self
            .songbooks
            .iter()
            .any(|book| book.id == self.selected_songbook)
        {
            self.selected_songbook = 0;
            self.songbook_edit = None;
        }
    }

    pub fn reload_announcements(&mut self) {
        match Announcement::load_all(&self.db) {
            Ok(list) => self.announcements = list,
            Err(err) => self.set_error("Не вдалося завантажити оголошення", err),
        }
    }

    pub fn reload_slideshows(&mut self) {
        match SlideShow::load_all(&self.db) {
            Ok(list) => self.slideshow_infos = list,
            Err(err) => self.set_error("Не вдалося завантажити слайд-шоу", err),
        }
        if !self
            .slideshow_infos
            .iter()
            .any(|info| info.id == self.selected_slideshow)
        {
            self.selected_slideshow = self
                .slideshow_infos
                .first()
                .map(|info| info.id)
                .unwrap_or(0);
            self.slideshow_loaded_id = 0;
            self.current_slideshow = None;
        }
    }

    pub fn reload_media(&mut self) {
        match MediaItem::load_all(&self.db) {
            Ok(list) => self.media = list,
            Err(err) => self.set_error("Не вдалося завантажити медіа", err),
        }
        self.selected_media = self.selected_media.min(self.media.len().saturating_sub(1));
    }

    pub fn reload_themes(&mut self) {
        match Theme::list(&self.db) {
            Ok(list) => self.theme_infos = list,
            Err(err) => self.set_error("Не вдалося завантажити теми", err),
        }
    }

    pub fn reload_bible_versions(&mut self) {
        match BibleVersion::load_all(&self.db) {
            Ok(list) => {
                self.bible_versions = list;
                if !self
                    .bible_versions
                    .iter()
                    .any(|v| v.id == self.bible_version_id)
                {
                    self.bible_version_id = self
                        .settings
                        .bible_sets
                        .primary_bible
                        .parse::<i64>()
                        .ok()
                        .filter(|id| self.bible_versions.iter().any(|v| v.id == *id))
                        .or_else(|| self.bible_versions.first().map(|v| v.id))
                        .unwrap_or(0);
                }
            }
            Err(err) => self.set_error("Не вдалося завантажити версії Біблії", err),
        }
    }

    /// Resolve a stored primary Bible setting to an installed version id.
    /// A missing, legacy or deleted value falls back to the first installed
    /// version so the Bible tab always has a version to show.
    pub fn resolve_primary_bible(&self, value: &str) -> i64 {
        value
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|id| self.bible_versions.iter().any(|v| v.id == *id))
            .or_else(|| self.bible_versions.first().map(|v| v.id))
            .unwrap_or(0)
    }

    /// Persist only the primary Bible id so the phone remote and a restart
    /// always agree with the version browsed on the desktop. Other settings
    /// are reloaded from the database first, keeping unsaved Settings edits
    /// untouched.
    fn persist_primary_bible(&mut self, id: i64) {
        let canonical = if id > 0 {
            id.to_string()
        } else {
            "none".to_string()
        };
        match Settings::load(&self.db) {
            Ok(mut stored) => {
                if stored.bible_sets.primary_bible != canonical {
                    stored.bible_sets.primary_bible = canonical.clone();
                    if let Err(err) = stored.save(&self.db) {
                        self.set_error("Не вдалося зберегти основну версію Біблії", err);
                    }
                }
            }
            Err(err) => self.set_error("Не вдалося зберегти основну версію Біблії", err),
        }
        self.settings.bible_sets.primary_bible = canonical;
    }

    /// Make `id` the active and persisted primary Bible version and load its
    /// session. Unknown ids clear the primary selection instead.
    pub fn activate_bible_version(&mut self, id: i64) {
        let id = if self.bible_versions.iter().any(|v| v.id == id) {
            id
        } else {
            0
        };
        self.bible_extra_sessions.clear();
        self.bible_version_id = id;
        self.persist_primary_bible(id);
        self.ensure_bible_session();
    }

    /// Align the active Bible session with the persisted primary setting after
    /// startup, Settings Save/Reject or version deletion. Missing or deleted
    /// ids fall back to the first installed version and are written back so
    /// the desktop and the remote API never point at different versions.
    pub fn sync_bible_primary_from_settings(&mut self) {
        let stored = self.settings.bible_sets.primary_bible.clone();
        let target = self.resolve_primary_bible(&stored);
        self.bible_extra_sessions.clear();
        self.bible_version_id = target;
        self.persist_primary_bible(target);
        self.ensure_bible_session();
    }

    pub fn ensure_bible_session(&mut self) {
        if self.bible_version_id <= 0 {
            self.bible_session = None;
            return;
        }
        if self
            .bible_session
            .as_ref()
            .is_some_and(|s| s.version.id == self.bible_version_id)
        {
            return;
        }
        match BibleSession::load(&self.db, self.bible_version_id) {
            Ok(Some(session)) => {
                self.bible_book = session.books.first().map(|b| b.book_id).unwrap_or(0);
                self.bible_chapter = 1;
                self.bible_selection.clear();
                self.bible_results.clear();
                self.bible_search_open = false;
                self.bible_session = Some(session);
            }
            Ok(None) => self.bible_session = None,
            Err(err) => self.set_error("Не вдалося завантажити Біблію", err),
        }
    }

    pub fn ensure_slideshow_loaded(&mut self) {
        if self.selected_slideshow <= 0 {
            self.current_slideshow = None;
            self.slideshow_loaded_id = 0;
            return;
        }
        if self.slideshow_loaded_id == self.selected_slideshow {
            return;
        }
        match SlideShow::load(&self.db, self.selected_slideshow) {
            Ok(show) => {
                self.current_slideshow = Some(show);
                self.slideshow_loaded_id = self.selected_slideshow;
            }
            Err(err) => {
                self.current_slideshow = None;
                self.slideshow_loaded_id = 0;
                self.set_error("Не вдалося завантажити слайд-шоу", err);
            }
        }
    }

    /// Render presentation files into slide images on a worker thread.
    /// Returns `false` if another import is still running.
    pub fn start_presentation_import(
        &mut self,
        target: PresentationJobTarget,
        paths: Vec<String>,
        start_order: i32,
    ) -> bool {
        if self.presentation_job.is_some() {
            self.set_status("Імпорт презентації вже виконується…");
            return false;
        }
        if paths.is_empty() {
            return false;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = crate::presentation_import::import_files(&paths, start_order);
            let _ = sender.send(result);
        });
        self.presentation_job = Some(PresentationJob { target, receiver });
        self.set_status("Імпортую презентацію…");
        true
    }

    pub fn poll_presentation_import(&mut self, ctx: &egui::Context) {
        let Some(job) = self.presentation_job.as_ref() else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(result) => {
                let job = self.presentation_job.take().unwrap();
                self.finish_presentation_import(job.target, result);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.presentation_job = None;
                self.set_error(
                    "Не вдалося додати презентацію",
                    "робочий процес імпорту несподівано завершився",
                );
            }
        }
    }

    fn finish_presentation_import(
        &mut self,
        target: PresentationJobTarget,
        result: Result<Vec<SlideShowItem>, String>,
    ) {
        match (target, result) {
            (PresentationJobTarget::NewShow { name, info, files }, Ok(items)) => {
                let mut show = SlideShow {
                    id: 0,
                    name,
                    info,
                    slides: items,
                };
                match show.save(&self.db) {
                    Ok(()) => {
                        self.selected_slideshow = show.id;
                        self.slideshow_loaded_id = 0;
                        self.reload_slideshows();
                        self.set_status(format!(
                            "Слайд-шоу створено: {} слайдів",
                            show.slides.len()
                        ));
                    }
                    Err(err) => {
                        self.slideshow_draft = Some(SlideshowDraft {
                            name: show.name.clone(),
                            info: show.info.clone(),
                            files,
                            error: Some(format!("Не вдалося створити слайд-шоу: {err}")),
                        });
                    }
                }
            }
            (PresentationJobTarget::NewShow { name, info, files }, Err(err)) => {
                self.set_error("Не вдалося додати презентацію", err.clone());
                self.slideshow_draft = Some(SlideshowDraft {
                    name,
                    info,
                    files,
                    error: Some(err),
                });
            }
            (PresentationJobTarget::ExistingShow { id }, Ok(mut items)) => {
                match SlideShow::load(&self.db, id) {
                    Ok(mut show) => {
                        let count = items.len();
                        show.slides.append(&mut items);
                        match show.save(&self.db) {
                            Ok(()) => {
                                self.reload_slideshows();
                                if self.selected_slideshow == id {
                                    self.current_slideshow = Some(show);
                                    self.slideshow_loaded_id = id;
                                }
                                self.set_status(format!("Додано слайдів: {count}"));
                            }
                            Err(err) => {
                                self.set_error("Не вдалося зберегти слайд-шоу", err);
                                self.current_slideshow = None;
                                self.slideshow_loaded_id = 0;
                            }
                        }
                    }
                    Err(err) => self.set_error("Не вдалося завантажити слайд-шоу", err),
                }
            }
            (PresentationJobTarget::ExistingShow { .. }, Err(err)) => {
                self.set_error("Не вдалося додати презентацію", err);
            }
        }
    }

    pub fn selected_announcement_id(&self) -> i64 {
        self.announcement_editor.as_ref().map(|a| a.id).unwrap_or(0)
    }

    pub fn selected_song(&self) -> Option<&Song> {
        self.songs.iter().find(|s| s.song_id == self.selected_song)
    }

    pub fn load_theme(&mut self, theme_id: i64) {
        match Theme::load(&self.db, theme_id) {
            Ok(mut theme) => {
                if theme.migrate_legacy_default() {
                    if let Err(err) = theme.save_update(&self.db) {
                        self.set_error("Не вдалося оновити стандартну тему", err);
                    }
                }
                self.theme = theme;
                self.settings.general.current_theme_id = self.theme.theme_id;
                if let Err(err) = self.settings.save(&self.db) {
                    self.set_error("Не вдалося зберегти налаштування", err);
                }
                self.images.clear();
            }
            Err(err) => self.set_error("Не вдалося завантажити тему", err),
        }
    }

    pub fn start_presentation(
        &mut self,
        source: impl Into<String>,
        slides: Vec<Projected>,
        index: usize,
    ) {
        if slides.is_empty() {
            self.set_error("Нічого проєктувати", "презентація не містить слайдів");
            return;
        }
        let source = source.into();
        self.status = format!("Проєктується {source} (слайдів: {})", slides.len());
        self.presentation = Presentation::new(source, slides);
        self.presentation.index = index.min(self.presentation.slides.len() - 1);
        self.presentation.black = false;
        self.presentation.auto_next = false;
        self.presentation.loop_slides = false;
        self.presentation.slide_seconds = 0.0;
        self.presentation.slide_shown_at = -1.0;
        self.projector_open = true;
        self.last_video = None;
    }

    fn poll_auto_advance(&mut self, now: f64) {
        let presentation = &mut self.presentation;
        if !presentation.auto_next
            || presentation.black
            || presentation.slides.is_empty()
            || presentation.slide_seconds <= 0.0
        {
            return;
        }
        if presentation.slide_shown_at < 0.0 {
            presentation.slide_shown_at = now;
            return;
        }
        if now - presentation.slide_shown_at >= presentation.slide_seconds as f64 {
            if !presentation.next() {
                if presentation.loop_slides {
                    presentation.index = 0;
                    presentation.slide_shown_at = now;
                } else {
                    presentation.auto_next = false;
                }
            }
        }
    }

    pub fn stop_projection(&mut self) {
        self.presentation = Presentation::default();
        self.last_video = None;
    }

    fn poll_video(&mut self) {
        if !self.projector_open || self.presentation.black {
            return;
        }
        let Some(Projected::Video { path, .. }) = self.presentation.current() else {
            return;
        };
        let key = (
            self.presentation.source.clone(),
            self.presentation.index,
            path.clone(),
        );
        if self.last_video.as_ref() != Some(&key) {
            self.last_video = Some(key);
            widgets::open_external(path);
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let chrome = ui_theme::chrome_fill(&visuals);
        let border = ui_theme::card_stroke(&visuals);
        let accent = ui_theme::accent(&visuals);

        egui::TopBottomPanel::top("menu")
            .frame(
                egui::Frame::new()
                    .fill(chrome)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ctx, |ui| {
                // Menus, tabs and global actions share a single row so the
                // header stays compact on short windows.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let settings = widgets::header_icon_button(
                        ui,
                        icons::SETTINGS,
                        "Налаштування (Ctrl+,)",
                        self.tab == Tab::Settings,
                        None,
                    );
                    if settings.clicked() {
                        self.tab = Tab::Settings;
                    }

                    let update_hint = match &self.update.info {
                        Some(info) => format!(
                            "Доступне оновлення v{} — відкрити «Оновлення»",
                            info.version
                        ),
                        None => "Оновлення — відкрити «Налаштування → Оновлення»".to_owned(),
                    };
                    let update_badge = if self.update.info.is_some() {
                        Some(accent)
                    } else {
                        None
                    };
                    let update = widgets::header_icon_button(
                        ui,
                        icons::UPDATE,
                        &update_hint,
                        self.tab == Tab::Settings && self.settings_page == SettingsPage::Updates,
                        update_badge,
                    );
                    if update.clicked() {
                        self.tab = Tab::Settings;
                        self.settings_page = SettingsPage::Updates;
                    }
                    if self.update.checking {
                        ui.add(egui::Spinner::new().size(13.0));
                    }

                    let remote_hint = if self.remote.is_running() {
                        "Пульт увімкнено. Натисніть, щоб показати адресу та код для телефона."
                    } else {
                        "Керування проєкцією з Android."
                    };
                    let remote = widgets::remote_chip(
                        ui,
                        self.remote.is_running(),
                        self.remote.client_count,
                        remote_hint,
                    );
                    if remote.clicked() {
                        self.remote_open = true;
                    }

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding = egui::vec2(10.0, 4.0);
                            let style = ui.style_mut();
                            style.visuals.widgets.inactive.weak_bg_fill =
                                egui::Color32::TRANSPARENT;
                            style.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
                            style.visuals.widgets.hovered.weak_bg_fill =
                                ui_theme::sidebar_hover(&visuals);
                            style.visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
                            style.visuals.widgets.active.weak_bg_fill =
                                ui_theme::sidebar_hover(&visuals);
                            style.visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
                            style.visuals.widgets.open.weak_bg_fill =
                                ui_theme::sidebar_selected(&visuals);
                            style.visuals.widgets.open.bg_stroke = egui::Stroke::NONE;

                            ui.menu_button("Файл", |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.set_min_width(280.0);
                                if ui
                                    .add(
                                        egui::Button::new("Імпортувати збірник…")
                                            .shortcut_text("Ctrl+O"),
                                    )
                                    .clicked()
                                {
                                    ui.close_menu();
                                    self.import_songbook_dialog();
                                }
                                if ui
                                    .add_enabled(
                                        self.songbook_filter > 0,
                                        egui::Button::new("Експортувати вибраний збірник…")
                                            .shortcut_text("Ctrl+Shift+O"),
                                    )
                                    .on_disabled_hover_text(
                                        "Виберіть збірник у вкладці «Пісні», щоб експортувати його",
                                    )
                                    .clicked()
                                {
                                    ui.close_menu();
                                    self.export_songbook_dialog(self.songbook_filter);
                                }
                                ui.separator();
                                if ui.button("Імпортувати Біблію…").clicked() {
                                    ui.close_menu();
                                    self.import_bible_dialog();
                                }
                                if ui.button("Каталог перекладів Біблії…").clicked()
                                {
                                    ui.close_menu();
                                    self.bible_catalog.open = true;
                                    self.bible_catalog.ensure_loaded();
                                }
                                ui.separator();
                                if ui.button("Імпортувати теми…").clicked() {
                                    ui.close_menu();
                                    self.import_themes_dialog();
                                }
                                if ui.button("Експортувати всі теми…").clicked()
                                {
                                    ui.close_menu();
                                    self.export_themes_dialog();
                                }
                                ui.separator();
                                if ui.button("Відкрити розклад…").clicked() {
                                    ui.close_menu();
                                    self.open_schedule_dialog();
                                }
                                if ui.button("Зберегти розклад…").clicked() {
                                    ui.close_menu();
                                    self.save_schedule_dialog();
                                }
                                ui.separator();
                                if ui
                                    .add(egui::Button::new("Вихід").shortcut_text("Ctrl+Q"))
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(ViewportCommand::Close);
                                }
                            });
                            ui.menu_button("Довідка", |ui| {
                                ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.set_min_width(250.0);
                                if ui
                                    .add(egui::Button::new("Про RustProjector").shortcut_text("F1"))
                                    .clicked()
                                {
                                    self.about_open = true;
                                    ui.close_menu();
                                }
                                if ui.button("Сторінка проєкту на GitHub").clicked()
                                {
                                    ui.close_menu();
                                    widgets::open_external(
                                        "https://github.com/Latte-Night-Studio/RustProjector",
                                    );
                                }
                            });
                        });
                        ui.add_space(4.0);
                        self.tab_strip(ui);
                    });
                });
                let rect = ui.max_rect();
                ui.painter().hline(
                    egui::Rangef::new(rect.left() - 12.0, rect.right() + 12.0),
                    rect.bottom() + 6.0,
                    egui::Stroke::new(1.0_f32, border),
                );
            });

        egui::TopBottomPanel::top("projection_bar")
            .frame(
                egui::Frame::new()
                    .fill(chrome)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ctx, |ui| {
                widgets::command_bar(ui, |ui| {
                    let (dot, state) = if self.projector_open {
                        (ui_theme::success(&visuals), "увімкнено")
                    } else {
                        (visuals.weak_text_color(), "вимкнено")
                    };
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.0, dot);
                    ui.label(egui::RichText::new("Проєктор").strong());
                    ui.label(egui::RichText::new(state).weak());
                    ui.add_space(2.0);

                    if !self.projector_open {
                        if widgets::icon_button(
                            ui,
                            icons::PLAY,
                            "Запустити проєктор",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            self.projector_open = true;
                        }
                    } else if widgets::icon_button(
                        ui,
                        icons::STOP,
                        "Зупинити проєктор",
                        ButtonKind::Secondary,
                    )
                    .on_hover_text("Закрити вікно проєкції")
                    .clicked()
                    {
                        self.projector_open = false;
                        self.stop_projection();
                    }

                    ui.add_space(2.0);
                    let has_slides = !self.presentation.is_empty();
                    let can_transport = self.projector_open && has_slides;
                    if widgets::icon_action(
                        ui,
                        icons::CHEVRON_LEFT,
                        "Попередній слайд",
                        false,
                        can_transport,
                    )
                    .clicked()
                    {
                        self.presentation.previous();
                    }
                    if widgets::icon_action(
                        ui,
                        icons::CHEVRON_RIGHT,
                        "Наступний слайд",
                        false,
                        can_transport,
                    )
                    .clicked()
                    {
                        self.presentation.next();
                    }
                    if widgets::icon_action(
                        ui,
                        icons::STOP,
                        "Зупинити проєкцію",
                        false,
                        can_transport,
                    )
                    .clicked()
                    {
                        self.stop_projection();
                    }

                    ui.add_space(2.0);
                    if widgets::toggle_chip(
                        ui,
                        Some(icons::FULLSCREEN),
                        "На весь екран",
                        self.settings.general.projector_fullscreen,
                        true,
                        "Розгорнути вікно проєкції на весь екран",
                    )
                    .clicked()
                    {
                        self.settings.general.projector_fullscreen =
                            !self.settings.general.projector_fullscreen;
                        let fullscreen = self.settings.general.projector_fullscreen;
                        ctx.send_viewport_cmd_to(
                            ViewportId::from_hash_of("rustprojector-projector"),
                            ViewportCommand::Fullscreen(fullscreen),
                        );
                        if let Err(err) = self.settings.save(&self.db) {
                            self.set_error("Не вдалося зберегти налаштування", err);
                        }
                    }
                    if widgets::toggle_chip(
                        ui,
                        Some(icons::BRIGHTNESS),
                        "Чорний екран",
                        self.presentation.black,
                        can_transport,
                        "Тимчасово затемнити екран проєкції",
                    )
                    .clicked()
                    {
                        self.presentation.black = !self.presentation.black;
                    }

                    ui.separator();
                    if self.presentation.is_empty() {
                        ui.label(
                            egui::RichText::new(if self.projector_open {
                                "Проєктор відкрито · очікування слайдів"
                            } else {
                                "Нічого не проєктується"
                            })
                            .weak(),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} — {}",
                                self.presentation.source,
                                self.presentation.counter()
                            ))
                            .strong(),
                        );
                        if let Some(current) = self.presentation.current() {
                            ui.label(egui::RichText::new(current.label()).weak());
                        }
                    }
                });
            });
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let visuals = ui.style().visuals.clone();
        let accent = ui_theme::accent(&visuals);
        let mut scroll_left = false;
        let mut scroll_right = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.tabs_overflow
                && widgets::header_icon_button(
                    ui,
                    icons::CHEVRON_LEFT,
                    "Прокрутити вкладки ліворуч",
                    false,
                    None,
                )
                .clicked()
            {
                scroll_left = true;
            }

            let right_reserve = if self.tabs_overflow { 32.0 } else { 0.0 };
            let mut area = egui::ScrollArea::horizontal()
                .id_salt("main-tabs")
                .auto_shrink([false, true])
                .max_width((ui.available_width() - right_reserve).max(120.0))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let Some(offset) = self.tab_scroll.take() {
                area = area.horizontal_scroll_offset(offset);
            }
            let output = area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.horizontal(|ui| {
                    for (tab, icon, label, shortcut) in CONTENT_TABS {
                        let response =
                            widgets::tab_button(ui, icon, label, self.tab == tab, &visuals, accent);
                        if response.clicked() {
                            self.tab = tab;
                        }
                        response.on_hover_text(format!("{label} ({shortcut})"));
                    }
                });
            });

            let max_offset = (output.content_size.x - output.inner_rect.width()).max(0.0);
            self.tabs_overflow = max_offset > 1.0;
            if self.tabs_overflow
                && widgets::header_icon_button(
                    ui,
                    icons::CHEVRON_RIGHT,
                    "Прокрутити вкладки праворуч",
                    false,
                    None,
                )
                .clicked()
            {
                scroll_right = true;
            }
            if scroll_left {
                self.tab_scroll = Some((output.state.offset.x - 220.0).clamp(0.0, max_offset));
            } else if scroll_right {
                self.tab_scroll = Some((output.state.offset.x + 220.0).clamp(0.0, max_offset));
            }
        });
    }

    /// Whether a dialog or editor is on screen, so global shortcuts must not
    /// act on the page behind it.
    fn any_dialog_open(&self) -> bool {
        self.about_open
            || self.remote_open
            || self.song_editor.is_some()
            || self.show_songbooks
            || self.songbook_confirm_delete != 0
            || self.songbook_edit.is_some()
            || self.show_bible_manager
            || self.bible_catalog.open
            || self.bible_confirm_delete != 0
            || self.announcement_editor.is_some()
            || self.slideshow_draft.is_some()
            || self.slideshow_confirm_delete
            || self.presentation_job.is_some()
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.any_dialog_open() {
            return;
        }

        if ctx
            .input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, Key::Tab))
        {
            self.tab = self.tab.previous();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Tab)) {
            self.tab = self.tab.next();
        }

        let keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        for (index, key) in keys.into_iter().enumerate() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, key)) {
                self.tab = CONTENT_TABS[index].0;
            }
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Comma)) {
            self.tab = Tab::Settings;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
            self.about_open = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, Key::O))
        {
            if self.songbook_filter > 0 {
                self.export_songbook_dialog(self.songbook_filter);
            }
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::O)) {
            self.import_songbook_dialog();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Q)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let chrome = ui_theme::chrome_fill(&visuals);
        let border = ui_theme::card_stroke(&visuals);
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(chrome)
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    egui::Rangef::new(rect.left() - 12.0, rect.right() + 12.0),
                    rect.top() - 5.0,
                    egui::Stroke::new(1.0_f32, border),
                );
                ui.horizontal(|ui| {
                    if let Some(error) = self.error.clone() {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            4.0,
                            ui_theme::danger(&visuals),
                        );
                        ui.label(
                            egui::RichText::new(error)
                                .color(visuals.error_fg_color)
                                .size(12.5),
                        );
                        if widgets::icon_action(
                            ui,
                            icons::CLOSE,
                            "Закрити повідомлення",
                            false,
                            true,
                        )
                        .clicked()
                        {
                            self.error = None;
                        }
                    } else {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            3.5,
                            ui_theme::accent(&visuals),
                        );
                        let text = if self.status.trim().is_empty() {
                            "Готово"
                        } else {
                            self.status.as_str()
                        };
                        ui.label(egui::RichText::new(text).size(12.5));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Тема: {}  ·  Дисплей {}",
                                self.theme.name, self.theme_display
                            ))
                            .size(11.5)
                            .weak(),
                        );
                    });
                });
            });
    }

    fn update_bar(&mut self, ctx: &egui::Context) {
        if self.update.dismissed {
            return;
        }
        let visible = self.update.downloading
            || self.update.ready.is_some()
            || self.update.info.is_some()
            || self.update.error.is_some();
        if !visible {
            return;
        }

        let mut check = false;
        let mut download = false;
        let mut install = false;
        let mut dismiss = false;
        let mut open_release = false;
        let visuals = ctx.style().visuals.clone();
        let chrome = ui_theme::chrome_fill(&visuals);
        let border = ui_theme::card_stroke(&visuals);
        let success = ui_theme::success(&visuals);
        let danger = ui_theme::danger(&visuals);
        let accent = ui_theme::accent(&visuals);

        egui::TopBottomPanel::bottom("update_bar")
            .frame(
                egui::Frame::new()
                    .fill(chrome)
                    .inner_margin(egui::Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    egui::Rangef::new(rect.left() - 14.0, rect.right() + 14.0),
                    rect.top() - 7.0,
                    egui::Stroke::new(1.0_f32, border),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    if self.update.downloading {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Завантаження оновлення…")
                                .size(ui_theme::CAPTION_SIZE),
                        );
                        return;
                    }
                    if self.update.ready.is_some() {
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, success);
                        ui.label(
                            egui::RichText::new("Оновлення завантажено.")
                                .size(ui_theme::CAPTION_SIZE)
                                .color(success)
                                .strong(),
                        );
                        if widgets::icon_button_enabled(
                            ui,
                            icons::UPDATE,
                            "Перезапустити та встановити",
                            ButtonKind::Primary,
                            self.update.can_install(),
                        )
                        .on_disabled_hover_text("Зачекайте завершення перевірки")
                        .clicked()
                        {
                            install = true;
                        }
                        if widgets::button(ui, "Пізніше", ButtonKind::Secondary).clicked() {
                            dismiss = true;
                        }
                        return;
                    }
                    if let Some(error) = self.update.error.clone() {
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, danger);
                        ui.label(
                            egui::RichText::new(format!("Помилка оновлення: {error}"))
                                .size(ui_theme::CAPTION_SIZE)
                                .color(danger),
                        );
                        if widgets::icon_button(
                            ui,
                            icons::REFRESH,
                            "Повторити",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            if self.update.info.is_some() {
                                download = true;
                            } else {
                                check = true;
                            }
                        }
                        if widgets::button(ui, "Закрити", ButtonKind::Secondary).clicked() {
                            dismiss = true;
                        }
                        return;
                    }
                    if let Some(info) = self.update.info.clone() {
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, accent);
                        ui.label(
                            egui::RichText::new(format!("Доступне оновлення v{}.", info.version))
                                .size(ui_theme::CAPTION_SIZE)
                                .strong(),
                        );
                        if widgets::icon_button(ui, icons::DOWNLOAD, "Оновити", ButtonKind::Primary)
                            .clicked()
                        {
                            download = true;
                        }
                        if widgets::icon_button(
                            ui,
                            icons::LINK,
                            "Що нового?",
                            ButtonKind::Secondary,
                        )
                        .on_hover_text(&info.page_url)
                        .clicked()
                        {
                            open_release = true;
                        }
                        if widgets::button(ui, "Пізніше", ButtonKind::Secondary).clicked() {
                            dismiss = true;
                        }
                        return;
                    }
                });
            });

        if open_release {
            if let Some(info) = &self.update.info {
                widgets::open_external(&info.page_url);
            }
        }
        if check {
            self.update.check_now();
        }
        if download {
            self.update.download();
        }
        if dismiss {
            self.update.dismissed = true;
        }
        if install {
            if let Some(path) = self.update.ready.clone() {
                match crate::updater::launch_installer(&path) {
                    Ok(()) => {
                        self.projector_open = false;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Err(error) => {
                        self.set_error("Не вдалося встановити оновлення", error);
                    }
                }
            }
        }
    }

    fn projector_window(&mut self, ctx: &egui::Context) {
        if !self.projector_open {
            return;
        }

        let monitor = self
            .monitors
            .get(self.settings.general.display_screen.max(0) as usize)
            .copied();
        let mut builder = ViewportBuilder::default()
            .with_title("Проєкція RustProjector")
            .with_decorations(false)
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([320.0, 240.0]);
        if let Some((x, y, _, _)) = monitor {
            builder = builder.with_position(egui::pos2(x as f32, y as f32));
        }
        if self.settings.general.projector_fullscreen {
            builder = builder.with_fullscreen(true);
        }
        if self.settings.general.display_is_on_top {
            builder = builder.with_always_on_top();
        }

        let presentation = &mut self.presentation;
        let images = &mut self.images;
        let mut open = true;

        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("rustprojector-projector"),
            builder,
            |ctx, _class| {
                if ctx.input(|i| i.viewport().close_requested()) {
                    open = false;
                }
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    open = false;
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Space)) {
                    presentation.next();
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                    presentation.previous();
                }
                if ctx.input(|i| i.key_pressed(Key::B)) {
                    presentation.black = !presentation.black;
                }

                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
                    .show(ctx, |ui| {
                        let rect = ui.max_rect();
                        crate::project::render_projection(
                            ui,
                            rect,
                            presentation.current(),
                            presentation.black,
                            images,
                        );
                    });

                if !open {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            },
        );

        if !open {
            self.projector_open = false;
            self.stop_projection();
        }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let mut open = self.about_open;
        egui::Modal::new(egui::Id::new("about-modal"))
            .frame(widgets::dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(widgets::dialog_width(ctx, 480.0));
                if widgets::dialog_header(
                    ui,
                    icons::INFO,
                    "RustProjector",
                    &format!("Версія {}", rp_core::APP_VERSION),
                ) {
                    open = false;
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.label("Церковна програма проєкції з українським інтерфейсом.");
                        ui.label(
                            egui::RichText::new(
                                "Натхненна SoftProjector 2 і написана незалежно на Rust.",
                            )
                            .weak(),
                        );
                        ui.add_space(ui_theme::SPACE_3);
                        widgets::inset(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Дані")
                                    .size(ui_theme::CAPTION_SIZE)
                                    .weak(),
                            );
                            ui.add_space(2.0);
                            ui.label("Власний формат даних RustProjector (SQLite, схема 3).");
                            ui.label(format!("База даних: {}", self.db.path().display()));
                        });
                        ui.add_space(ui_theme::SPACE_2);
                        ui.label(
                            egui::RichText::new("Ліцензія: GPL-3.0-or-later")
                                .size(ui_theme::CAPTION_SIZE)
                                .weak(),
                        );
                    });
                widgets::dialog_footer_split(
                    ui,
                    |ui| {
                        if widgets::icon_button(
                            ui,
                            icons::LINK,
                            "Сторінка проєкту на GitHub",
                            ButtonKind::Subtle,
                        )
                        .clicked()
                        {
                            widgets::open_external(
                                "https://github.com/Latte-Night-Studio/RustProjector",
                            );
                        }
                    },
                    |ui| {
                        if widgets::icon_button(ui, icons::CHECK, "Закрити", ButtonKind::Primary)
                            .clicked()
                        {
                            open = false;
                        }
                    },
                );
            });
        self.about_open = open;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let dark = ctx.theme() == egui::Theme::Dark;
        if dark != self.last_dark {
            self.last_dark = dark;
            widgets::apply_window_chrome(&*frame, dark);
        }
        let remote_commands = self.remote.take_commands();
        for command in remote_commands {
            self.apply_remote_command(command);
        }
        if self.remote.is_running() {
            // Wake up often enough to apply phone commands even when the
            // desktop window is idle.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        self.poll_auto_advance(ctx.input(|i| i.time));
        self.poll_video();
        self.remote
            .update_snapshot(&self.presentation, self.projector_open);
        self.update.poll();
        match self.bible_catalog.poll() {
            Some(Ok(downloaded)) => {
                self.bible_extra_sessions.clear();
                self.reload_bible_versions();
                self.selected_bible_version = downloaded.version_id;
                self.bible_confirm_delete = 0;
                self.activate_bible_version(downloaded.version_id);
                self.set_status(format!(
                    "Біблію «{}» завантажено ({} віршів)",
                    downloaded.name, downloaded.verses
                ));
            }
            Some(Err(error)) => self.set_error("Не вдалося завантажити переклад Біблії", error),
            None => {}
        }
        if self.bible_catalog.is_busy() {
            // Keep the spinner moving while the translation is fetched and
            // imported in the background.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.poll_presentation_import(ctx);
        if self.update.checking
            || self.update.downloading
            || (self.update.ready.is_some() && !self.update.can_install())
        {
            // Keep the spinner moving and switch the banner as soon as the
            // background work finishes, even when the mouse is idle.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.ensure_bible_session();
        self.ensure_slideshow_loaded();
        self.handle_shortcuts(ctx);

        self.top_bar(ctx);
        self.update_bar(ctx);
        self.status_bar(ctx);
        if self.tab == Tab::Settings {
            self.settings_sidebar(ctx);
        }

        let content_margin = if self.tab == Tab::Settings {
            egui::Margin::symmetric(28, 18)
        } else {
            egui::Margin::same(14)
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(content_margin),
            )
            .show(ctx, |ui| match self.tab {
                Tab::Songs => self.songs_tab(ui),
                Tab::Bible => self.bible_tab(ui),
                Tab::Announcements => self.announcements_tab(ui),
                Tab::Slideshows => self.slideshows_tab(ui),
                Tab::Media => self.media_tab(ui),
                Tab::Schedule => self.schedule_tab(ui),
                Tab::Settings => self.settings_tab(ui),
            });
        if self.tab != Tab::Bible {
            self.bible_search_open = false;
        }

        self.songbook_window(ctx);
        self.song_editor_window(ctx);
        self.slideshow_dialog(ctx);
        self.bible_manager_window(ctx);
        self.bible_catalog_window(ctx);
        self.about_window(ctx);
        self.remote_window(ctx);
        self.projector_window(ctx);
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\DejaVuSans.ttf",
    ];
    for candidate in candidates {
        if let Ok(data) = std::fs::read(candidate) {
            let name = "system-display-font".to_string();
            fonts.font_data.insert(
                name.clone(),
                std::sync::Arc::new(egui::FontData::from_owned(data)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, name);
            break;
        }
    }
    crate::icons::add_to(&mut fonts);
    ctx.set_fonts(fonts);
}
