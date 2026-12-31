//! Touch-first remote control UI shared by Android and the desktop preview
//! build.

use crate::client::{
    self, ClientEvent, ConnectionStatus, DiscoveredServer, RemoteClient, SavedConnection,
};
use crate::theme;
use crate::updater::UpdateState;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke, Ui, Vec2,
};
use rp_remote_proto::{
    RemoteBibleBooks, RemoteBibleChapter, RemoteCommand, RemoteLibrary, RemoteState,
};
use std::collections::BTreeSet;
use std::sync::mpsc::Receiver;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Connect,
    Main,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Remote,
    Songs,
    Slides,
    Bible,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Remote => "Пульт",
            Self::Songs => "Пісні",
            Self::Slides => "Слайди",
            Self::Bible => "Біблія",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Remote => "remote",
            Self::Songs => "songs",
            Self::Slides => "slides",
            Self::Bible => "bible",
        }
    }
}

struct Toast {
    text: String,
    error: bool,
    shown_at: f64,
}

/// Space occupied by Android system bars, in egui points.
#[derive(Clone, Copy, Default)]
struct SafeArea {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

#[derive(Default)]
struct PendingActions {
    connect: bool,
    retry: bool,
    disconnect: bool,
    refresh_discovery: bool,
    select_server: Option<usize>,
    refresh_library: bool,
    books: bool,
    open_book: Option<i32>,
    open_chapter: Option<i32>,
    project_bible: Option<Vec<String>>,
    toggle_verse: Option<usize>,
    select_all: bool,
    open_song: Option<Option<i64>>,
    song_book: Option<Option<String>>,
    project_song: Option<(i64, usize)>,
    project_slideshow: Option<i64>,
    command: Option<RemoteCommand>,
    check_update: bool,
}

pub struct RemoteApp {
    client: RemoteClient,
    status: ConnectionStatus,
    view: View,
    tab: Tab,
    state: RemoteState,
    library: Option<RemoteLibrary>,
    books: Option<RemoteBibleBooks>,
    chapter: Option<RemoteBibleChapter>,
    connection: SavedConnection,
    code_entry: String,
    attempted: bool,
    discovered: Vec<DiscoveredServer>,
    discovery_rx: Option<Receiver<Vec<DiscoveredServer>>>,
    discovery_running: bool,
    selected_server: Option<String>,
    open_song: Option<i64>,
    song_book: Option<String>,
    bible_book: Option<i32>,
    bible_chapter: Option<i32>,
    bible_selection: BTreeSet<usize>,
    chapter_request: Option<(i32, i32)>,
    toast: Option<Toast>,
    now: f64,
    safe_area: SafeArea,
    last_inset_check: f64,
    last_screen_size: Vec2,
    inset_attempts: u32,
    update: UpdateState,
}

impl RemoteApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let saved = client::load_saved_connection().unwrap_or_default();
        let code_entry = saved.code.clone();
        let mut app = Self {
            client: RemoteClient::default(),
            status: ConnectionStatus::Offline("Не підключено".into()),
            view: View::Connect,
            tab: Tab::Remote,
            state: RemoteState::default(),
            library: None,
            books: None,
            chapter: None,
            connection: saved,
            code_entry,
            attempted: false,
            discovered: Vec::new(),
            discovery_rx: None,
            discovery_running: false,
            selected_server: None,
            open_song: None,
            song_book: None,
            bible_book: None,
            bible_chapter: None,
            bible_selection: BTreeSet::new(),
            chapter_request: None,
            toast: None,
            now: 0.0,
            safe_area: SafeArea::default(),
            last_inset_check: f64::NEG_INFINITY,
            last_screen_size: Vec2::ZERO,
            inset_attempts: 0,
            update: UpdateState::default(),
        };
        app.start_discovery(cc.egui_ctx.clone());
        app.update.check_at_startup();
        if app.connection.is_complete() {
            let connection = app.connection.clone();
            app.begin_connect(
                connection.host,
                connection.port,
                connection.code,
                cc.egui_ctx.clone(),
            );
        }
        app
    }

    fn show_toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            shown_at: self.now,
        });
    }

    fn begin_connect(&mut self, host: String, port: u16, code: String, ctx: egui::Context) {
        let host = host.trim().to_string();
        if host.is_empty() {
            self.show_toast("Спершу виберіть комп'ютер у мережі", true);
            return;
        }
        if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
            self.show_toast("Код доступу має складатися з 6 цифр", true);
            return;
        }
        self.connection = SavedConnection { host, port, code };
        self.code_entry = self.connection.code.clone();
        self.status = ConnectionStatus::Connecting;
        self.attempted = true;
        self.view = View::Connect;
        // Never show data cached from a previous server or connection while
        // the new session loads; the client refetches it after connecting.
        self.library = None;
        self.state = RemoteState::default();
        self.open_song = None;
        self.song_book = None;
        self.reset_bible_view();
        if let Some(server) = self
            .discovered
            .iter()
            .find(|server| server.host == self.connection.host)
        {
            self.selected_server = Some(server.address());
        }
        self.client.connect(
            self.connection.host.clone(),
            self.connection.port,
            self.connection.code.clone(),
            ctx,
        );
    }

    fn retry_saved(&mut self, ctx: &egui::Context) {
        if !self.connection.is_complete() {
            return;
        }
        let connection = self.connection.clone();
        self.begin_connect(
            connection.host,
            connection.port,
            connection.code,
            ctx.clone(),
        );
    }

    fn start_discovery(&mut self, ctx: egui::Context) {
        if self.discovery_rx.is_some() {
            return;
        }
        self.discovery_running = true;
        self.discovered.clear();
        self.discovery_rx = Some(client::discover_servers(ctx));
    }

    fn poll_discovery(&mut self) {
        let Some(rx) = &self.discovery_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(servers) => {
                self.discovered = servers;
                self.discovery_rx = None;
                self.discovery_running = false;
                if self.selected_server.is_none() {
                    if let Some(saved) = self
                        .discovered
                        .iter()
                        .find(|server| {
                            server.host == self.connection.host
                                && server.port == self.connection.port
                        })
                        .cloned()
                    {
                        self.select_server(saved);
                    } else if self.discovered.len() == 1 {
                        let server = self.discovered[0].clone();
                        self.select_server(server);
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.discovery_rx = None;
                self.discovery_running = false;
            }
        }
    }

    fn select_server(&mut self, server: DiscoveredServer) {
        let same = self.connection.host == server.host && self.connection.port == server.port;
        let address = server.address();
        self.connection.host = server.host;
        self.connection.port = server.port;
        self.selected_server = Some(address);
        if !same {
            self.code_entry.clear();
        }
    }

    fn reset_bible_view(&mut self) {
        self.books = None;
        self.bible_book = None;
        self.bible_chapter = None;
        self.chapter = None;
        self.chapter_request = None;
        self.bible_selection.clear();
    }

    fn poll_events(&mut self) {
        let events = self.client.poll();
        for event in events {
            match event {
                ClientEvent::Status(status) => {
                    let was_connected = self.status.is_connected();
                    if status.is_connected() && !was_connected {
                        self.view = View::Main;
                        client::save_connection(&self.connection);
                        self.show_toast("Підключено до RustProjector", false);
                    } else if !status.is_connected() && was_connected {
                        if let ConnectionStatus::Offline(message) = &status {
                            self.show_toast(message.clone(), true);
                        }
                    }
                    self.status = status;
                }
                ClientEvent::State(state) => {
                    let primary = state.primary_bible_id;
                    let library_primary = self
                        .library
                        .as_ref()
                        .map(|library| library.primary_bible_id);
                    let books_primary = self.books.as_ref().map(|books| books.version.id);
                    let primary_changed = library_primary.is_some_and(|id| id != primary)
                        || books_primary.is_some_and(|id| id != primary);
                    self.state = state;
                    if primary_changed {
                        // The desktop switched its primary Bible version.
                        // Drop the cached version's books and chapter and ask
                        // for the new ones so verse ids stay in sync.
                        self.reset_bible_view();
                        if let Some(library) = self.library.as_mut() {
                            library.primary_bible_id = primary;
                        }
                        self.client.refresh_library();
                        if primary > 0 {
                            self.client.request_books();
                        }
                    }
                }
                ClientEvent::Library(library) => {
                    if let Some(book) = &self.song_book {
                        if !library.songs.iter().any(|song| &song.book == book) {
                            self.song_book = None;
                        }
                    }
                    if let Some(id) = self.open_song {
                        if !library.songs.iter().any(|song| song.id == id) {
                            self.open_song = None;
                        }
                    }
                    let previous_primary = self
                        .library
                        .as_ref()
                        .map(|previous| previous.primary_bible_id);
                    let primary = library.primary_bible_id;
                    let primary_changed = previous_primary.is_some_and(|id| id != primary);
                    self.library = Some(library);
                    if primary_changed {
                        self.reset_bible_view();
                        if primary > 0 {
                            self.client.request_books();
                        }
                    }
                }
                ClientEvent::Books(books) => {
                    let version_changed = self
                        .books
                        .as_ref()
                        .is_some_and(|previous| previous.version.id != books.version.id);
                    if version_changed {
                        self.reset_bible_view();
                    } else if let Some(book) = self.bible_book {
                        if !books.books.iter().any(|item| item.id == book) {
                            self.bible_book = None;
                            self.bible_chapter = None;
                            self.chapter = None;
                            self.chapter_request = None;
                            self.bible_selection.clear();
                        }
                    }
                    self.books = Some(books);
                }
                ClientEvent::Chapter(chapter) => {
                    let requested = self.chapter_request;
                    let book_known = self.books.as_ref().is_some_and(|books| {
                        books.books.iter().any(|item| item.id == chapter.book_id)
                    });
                    // Only accept the answer to the chapter currently being
                    // opened; stale replies from before a version change are
                    // dropped.
                    if book_known && requested == Some((chapter.book_id, chapter.chapter)) {
                        self.chapter_request = None;
                        let old = self
                            .chapter
                            .as_ref()
                            .map(|current| (current.book_id, current.chapter));
                        if old != Some((chapter.book_id, chapter.chapter)) {
                            self.bible_selection.clear();
                        }
                        self.chapter = Some(chapter);
                    }
                }
                ClientEvent::ChapterFailed {
                    book,
                    chapter,
                    message,
                } => {
                    if self.chapter_request == Some((book, chapter)) {
                        self.chapter_request = None;
                        self.show_toast(message, true);
                    }
                }
                ClientEvent::Error(error) => {
                    self.show_toast(error, true);
                }
            }
        }
    }

    fn send_command(&mut self, command: RemoteCommand) {
        if !self.client.send(command) {
            self.show_toast("Немає підключення до комп'ютера", true);
        }
    }

    fn apply_actions(&mut self, actions: PendingActions, ctx: &egui::Context) {
        if actions.refresh_discovery {
            self.start_discovery(ctx.clone());
        }
        if let Some(index) = actions.select_server {
            if let Some(server) = self.discovered.get(index).cloned() {
                self.select_server(server);
            }
        }
        if actions.refresh_library {
            self.client.refresh_library();
        }
        if actions.books {
            self.client.request_books();
        }
        if let Some(book) = actions.open_book {
            self.bible_book = Some(book);
            self.bible_chapter = None;
            self.chapter = None;
            self.bible_selection.clear();
        }
        if let Some(chapter) = actions.open_chapter {
            if let Some(book) = self.bible_book {
                self.open_chapter(book, chapter);
            }
        }
        if let Some(index) = actions.toggle_verse {
            if let Some(chapter) = &self.chapter {
                if index < chapter.verses.len() && !self.bible_selection.remove(&index) {
                    self.bible_selection.insert(index);
                }
            }
        }
        if actions.select_all {
            if let Some(chapter) = &self.chapter {
                self.bible_selection = (0..chapter.verses.len()).collect();
            }
        }
        if let Some(ids) = actions.project_bible {
            if let Some(chapter) = &self.chapter {
                let source = format!("{} {}", chapter.book_name, chapter.chapter);
                let verse_ids = ids.join(",");
                if verse_ids.is_empty() {
                    self.show_toast("Виберіть хоча б один вірш", true);
                } else {
                    self.send_command(RemoteCommand::ProjectBible { verse_ids, source });
                    self.tab = Tab::Remote;
                }
            }
        }
        if let Some(song) = actions.open_song {
            self.open_song = song;
        }
        if let Some(book) = actions.song_book {
            self.song_book = book;
            self.open_song = None;
        }
        if let Some((id, index)) = actions.project_song {
            self.send_command(RemoteCommand::ProjectSong { id, index });
            self.tab = Tab::Remote;
        }
        if let Some(id) = actions.project_slideshow {
            self.send_command(RemoteCommand::ProjectSlideshow { id, index: 0 });
            self.tab = Tab::Remote;
        }
        if let Some(command) = actions.command {
            self.send_command(command);
        }
        if actions.retry {
            self.retry_saved(ctx);
        }
        if actions.connect {
            let host = self.connection.host.clone();
            let port = self.connection.port;
            let code = self.code_entry.clone();
            self.begin_connect(host, port, code, ctx.clone());
        }
        if actions.disconnect {
            self.client.disconnect();
            self.status = ConnectionStatus::Offline("Не підключено".into());
            self.view = View::Connect;
            self.selected_server = None;
        }
        if actions.check_update {
            self.update.check_now();
        }
    }

    fn poll_update(&mut self) {
        for notice in self.update.poll() {
            self.show_toast(notice.text, notice.error);
        }
    }

    fn update_banner(&mut self, ctx: &egui::Context) {
        if !self.update.is_visible() {
            return;
        }
        enum BannerAction {
            None,
            Check,
            Download,
            Install,
            Dismiss,
        }
        let visuals = ctx.style().visuals.clone();
        let info = self.update.info.clone();
        let error = self.update.error.clone();
        let ready = self.update.ready.is_some();
        let checking = self.update.checking;
        let downloading = self.update.downloading;
        let installing = self.update.installing;
        let can_install = self.update.can_install();
        let left = (14.0 + self.safe_area.left).round().clamp(0.0, 100.0) as i8;
        let right = (14.0 + self.safe_area.right).round().clamp(0.0, 100.0) as i8;
        let mut action = BannerAction::None;
        egui::TopBottomPanel::top("rp-remote-update")
            .frame(
                Frame::new()
                    .fill(visuals.window_fill)
                    .inner_margin(Margin {
                        left,
                        right,
                        top: 8,
                        bottom: 8,
                    })
                    .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("ОНОВЛЕННЯ")
                            .size(11.0)
                            .strong()
                            .color(theme::accent(&visuals)),
                    );
                    if !downloading && !installing {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×").size(18.0).color(theme::muted(&visuals)),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::splat(32.0)),
                                )
                                .clicked()
                            {
                                action = BannerAction::Dismiss;
                            }
                        });
                    }
                });
                if installing {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Підготовка встановлення…").size(14.0));
                    });
                } else if downloading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let text = match &info {
                            Some(info) => format!("Завантаження оновлення {}…", info.version),
                            None => "Завантаження оновлення…".to_string(),
                        };
                        ui.label(RichText::new(text).size(14.0));
                    });
                } else if let Some(info) = &info {
                    let title = if ready {
                        format!("Оновлення {} завантажено", info.version)
                    } else {
                        format!("Доступне оновлення {}", info.version)
                    };
                    ui.label(RichText::new(title).size(14.0).strong());
                    if checking {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Перевірка оновлень…")
                                    .size(12.0)
                                    .color(theme::muted(&visuals)),
                            );
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ready {
                            let enabled = can_install && !checking;
                            if ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(
                                        RichText::new("Встановити")
                                            .size(15.0)
                                            .color(theme::on_accent(&visuals)),
                                    )
                                    .min_size(Vec2::new(130.0, 42.0))
                                    .fill(theme::accent(&visuals))
                                    .corner_radius(CornerRadius::same(9)),
                                )
                                .clicked()
                            {
                                action = BannerAction::Install;
                            }
                        } else {
                            let enabled = !checking;
                            if ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(
                                        RichText::new("Оновити")
                                            .size(15.0)
                                            .color(theme::on_accent(&visuals)),
                                    )
                                    .min_size(Vec2::new(130.0, 42.0))
                                    .fill(theme::accent(&visuals))
                                    .corner_radius(CornerRadius::same(9)),
                                )
                                .clicked()
                            {
                                action = BannerAction::Download;
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Пізніше").size(14.0))
                                    .min_size(Vec2::new(100.0, 42.0)),
                            )
                            .clicked()
                        {
                            action = BannerAction::Dismiss;
                        }
                    });
                } else if checking {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Перевірка оновлень…").size(14.0));
                    });
                } else if error.is_some() {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Перевірити ще раз").size(14.0))
                                .min_size(Vec2::new(170.0, 40.0)),
                        )
                        .clicked()
                    {
                        action = BannerAction::Check;
                    }
                }
                if let Some(error) = &error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(error)
                            .size(13.0)
                            .color(theme::danger(&visuals)),
                    );
                }
            });
        match action {
            BannerAction::None => {}
            BannerAction::Check => self.update.check_now(),
            BannerAction::Download => self.update.download(),
            BannerAction::Install => self.update.install(),
            BannerAction::Dismiss => self.update.dismissed = true,
        }
    }

    fn open_chapter(&mut self, book: i32, chapter: i32) {
        self.bible_chapter = Some(chapter);
        self.chapter = None;
        self.chapter_request = Some((book, chapter));
        self.bible_selection.clear();
        if !self.client.request_chapter(book, chapter) {
            self.show_toast("Немає підключення до комп'ютера", true);
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let main = self.view == View::Main;
        let left = (14.0 + self.safe_area.left).round().clamp(0.0, 100.0) as i8;
        let right = (14.0 + self.safe_area.right).round().clamp(0.0, 100.0) as i8;
        egui::TopBottomPanel::top("rp-remote-top")
            .frame(Frame::new().fill(visuals.panel_fill).inner_margin(Margin {
                left,
                right,
                top: 8,
                bottom: 8,
            }))
            .show(ctx, |ui| {
                ui.add_space(self.safe_area.top);
                ui.horizontal(|ui| {
                    brand_badge(ui, &visuals);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("RustProjector Remote").size(17.0).strong());
                        if main {
                            let (color, text) = match &self.status {
                                ConnectionStatus::Connected => {
                                    (theme::success(&visuals), "Підключено".to_string())
                                }
                                ConnectionStatus::Connecting => {
                                    (theme::accent(&visuals), "Підключення…".to_string())
                                }
                                ConnectionStatus::Offline(message) => {
                                    (theme::danger(&visuals), message.clone())
                                }
                            };
                            ui.horizontal(|ui| {
                                status_dot(ui, color);
                                ui.add(
                                    egui::Label::new(RichText::new(text).size(12.0).color(color))
                                        .truncate(),
                                );
                            });
                        } else {
                            ui.label(
                                RichText::new("Пульт для Android")
                                    .size(12.0)
                                    .color(theme::muted(&visuals)),
                            );
                        }
                    });
                });
            });
    }

    fn bottom_nav(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let current = self.tab;
        let left = (10.0 + self.safe_area.left).round().clamp(0.0, 100.0) as i8;
        let right = (10.0 + self.safe_area.right).round().clamp(0.0, 100.0) as i8;
        let mut clicked = None;
        egui::TopBottomPanel::bottom("rp-remote-nav")
            .frame(
                Frame::new()
                    .fill(visuals.window_fill)
                    .inner_margin(Margin {
                        left,
                        right,
                        top: 8,
                        bottom: 8,
                    })
                    .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals))),
            )
            .show(ctx, |ui| {
                let tabs = [Tab::Remote, Tab::Songs, Tab::Slides, Tab::Bible];
                let spacing = ui.spacing().item_spacing.x;
                let width = ((ui.available_width() - spacing * 3.0) / 4.0).max(60.0);
                ui.horizontal(|ui| {
                    for tab in tabs {
                        let active = tab == current;
                        let text = RichText::new(tab.label()).size(15.0);
                        let button = if active {
                            egui::Button::new(text.color(theme::on_accent(&visuals)))
                                .fill(theme::accent(&visuals))
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(10))
                        } else {
                            egui::Button::new(text.color(theme::muted(&visuals)))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(10))
                        };
                        if ui.add_sized([width, 46.0], button).clicked() {
                            clicked = Some(tab);
                        }
                    }
                });
                ui.add_space(self.safe_area.bottom);
            });
        if let Some(tab) = clicked {
            self.tab = tab;
        }
    }

    fn central(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let left = (14.0 + self.safe_area.left).round().clamp(0.0, 100.0) as i8;
        let right = (14.0 + self.safe_area.right).round().clamp(0.0, 100.0) as i8;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(visuals.panel_fill).inner_margin(Margin {
                left,
                right,
                top: 10,
                bottom: 10,
            }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.tab.id())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        match self.tab {
                            Tab::Remote => self.remote_tab(ui, ctx),
                            Tab::Songs => self.songs_tab(ui, ctx),
                            Tab::Slides => self.slides_tab(ui, ctx),
                            Tab::Bible => self.bible_tab(ui, ctx),
                        }
                        ui.add_space(16.0);
                    });
            });
    }

    fn connection_banner(&mut self, ui: &mut Ui, actions: &mut PendingActions) {
        if self.status.is_connected() {
            return;
        }
        let visuals = ui.visuals().clone();
        let (message, retry) = match &self.status {
            ConnectionStatus::Connecting => ("Підключення до комп'ютера…".to_string(), false),
            ConnectionStatus::Offline(message) => (message.clone(), true),
            ConnectionStatus::Connected => return,
        };
        let color = theme::danger(&visuals);
        card(ui, &visuals, |ui| {
            ui.horizontal(|ui| {
                if self.status.is_connecting() {
                    ui.spinner();
                }
                ui.label(RichText::new(message).color(color));
            });
            if retry && self.connection.is_complete() {
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new("Спробувати ще раз").color(color))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.5)))
                            .corner_radius(CornerRadius::same(8)),
                    )
                    .clicked()
                {
                    actions.retry = true;
                }
            }
        });
        ui.add_space(8.0);
    }

    fn remote_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let visuals = ui.visuals().clone();
        let mut actions = PendingActions::default();
        self.connection_banner(ui, &mut actions);

        let projection = self.state.projection.clone();
        let active = projection.active;
        let black = projection.black;

        card(ui, &visuals, |ui| {
            section_title(ui, "ЗАРАЗ НА ЕКРАНІ", &visuals);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if active {
                        projection.source.clone()
                    } else {
                        "Нічого не проєктується".to_string()
                    })
                    .size(20.0)
                    .strong()
                    .color(if active {
                        visuals.text_color()
                    } else {
                        theme::muted(&visuals)
                    }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if active {
                        let counter = projection.counter();
                        Frame::new()
                            .fill(theme::accent(&visuals).gamma_multiply(0.14))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(counter)
                                        .monospace()
                                        .color(theme::accent(&visuals)),
                                );
                            });
                    }
                });
            });
            if active {
                if !projection.label.trim().is_empty() {
                    ui.label(
                        RichText::new(&projection.label)
                            .color(theme::muted(&visuals))
                            .size(14.0),
                    );
                }
                if black {
                    ui.label(
                        RichText::new("Чорний екран увімкнено")
                            .color(theme::danger(&visuals))
                            .size(13.0),
                    );
                }
            }
        });

        ui.add_space(10.0);
        let spacing = ui.spacing().item_spacing.x;
        let button_width = ((ui.available_width() - spacing) / 2.0).max(100.0);
        ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [button_width, 68.0],
                    egui::Button::new(RichText::new("← Назад").size(19.0))
                        .corner_radius(CornerRadius::same(12)),
                )
                .clicked()
            {
                actions.command = Some(RemoteCommand::Previous);
            }
            if ui
                .add_sized(
                    [button_width, 68.0],
                    egui::Button::new(RichText::new("Далі →").size(19.0))
                        .corner_radius(CornerRadius::same(12)),
                )
                .clicked()
            {
                actions.command = Some(RemoteCommand::Next);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let small_width = ((ui.available_width() - spacing * 2.0) / 3.0).max(70.0);
            if ui
                .add_sized([small_width, 40.0], egui::Button::new("На початок"))
                .clicked()
            {
                actions.command = Some(RemoteCommand::First);
            }
            if ui
                .add_sized(
                    [small_width, 40.0],
                    egui::Button::new(RichText::new("Стоп").color(theme::danger(&visuals))),
                )
                .clicked()
            {
                actions.command = Some(RemoteCommand::Stop);
            }
            if ui
                .add_sized([small_width, 40.0], egui::Button::new("У кінець"))
                .clicked()
            {
                actions.command = Some(RemoteCommand::Last);
            }
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - spacing) / 2.0).max(100.0);
            if toggle_tile(
                ui,
                &visuals,
                "Чорний екран",
                if black {
                    "Увімкнено"
                } else {
                    "Вимкнено"
                },
                black,
                width,
            ) {
                actions.command = Some(RemoteCommand::SetBlack { value: !black });
            }
            if toggle_tile(
                ui,
                &visuals,
                "Проєктор",
                if projection.projector_open {
                    "Відкрито"
                } else {
                    "Закрито"
                },
                projection.projector_open,
                width,
            ) {
                actions.command = Some(RemoteCommand::SetProjector {
                    value: !projection.projector_open,
                });
            }
        });

        if active && !projection.labels.is_empty() {
            ui.add_space(12.0);
            section_title(
                ui,
                &format!("СЛАЙДИ  ·  {}", projection.labels.len()),
                &visuals,
            );
            ui.add_space(2.0);
            for (index, label) in projection.labels.iter().enumerate() {
                let selected = index == projection.index;
                let text = RichText::new(format!("{}  {}", index + 1, label))
                    .size(15.0)
                    .color(if selected {
                        theme::on_accent(&visuals)
                    } else {
                        visuals.text_color()
                    });
                let button = egui::Button::new(text)
                    .wrap()
                    .min_size(Vec2::new(ui.available_width(), 42.0))
                    .corner_radius(CornerRadius::same(9))
                    .fill(if selected {
                        theme::accent(&visuals)
                    } else {
                        visuals.window_fill
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected {
                            theme::accent(&visuals)
                        } else {
                            theme::card_stroke(&visuals)
                        },
                    ));
                if ui.add(button).clicked() {
                    actions.command = Some(RemoteCommand::Goto { index });
                }
            }
        }

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}:{}", self.connection.host, self.connection.port))
                    .monospace()
                    .size(12.0)
                    .color(theme::muted(&visuals)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Від'єднати").color(theme::muted(&visuals)),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    actions.disconnect = true;
                }
            });
        });
        let android = crate::android_sdk_version()
            .map(|sdk| format!(" · Android {sdk}"))
            .unwrap_or_default();
        ui.label(
            RichText::new(format!(
                "RustProjector Remote {}{android}",
                env!("CARGO_PKG_VERSION")
            ))
            .size(10.0)
            .color(theme::muted(&visuals)),
        );

        self.apply_actions(actions, ctx);
    }

    fn songs_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let visuals = ui.visuals().clone();
        let mut actions = PendingActions::default();
        let Some(library) = self.library.as_ref() else {
            loading_card(ui, &visuals, "Завантаження бібліотеки пісень…");
            if ui.button("Оновити").clicked() {
                actions.refresh_library = true;
            }
            self.apply_actions(actions, ctx);
            return;
        };

        if let Some(song_id) = self.open_song {
            if let Some(song) = library.songs.iter().find(|song| song.id == song_id) {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("‹ Усі пісні").color(theme::accent(&visuals)),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    actions.open_song = Some(None);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("№{}  {}", song.number, song.title))
                        .size(24.0)
                        .strong(),
                );
                ui.label(
                    RichText::new(if song.book.is_empty() {
                        "Без збірника".to_string()
                    } else {
                        song.book.clone()
                    })
                    .color(theme::muted(&visuals))
                    .size(13.0),
                );
                ui.add_space(10.0);
                if accent_button(
                    ui,
                    &visuals,
                    "Показати з початку",
                    Vec2::new(ui.available_width(), 50.0),
                )
                .clicked()
                {
                    actions.project_song = Some((song.id, 0));
                }
                ui.add_space(14.0);
                section_title(ui, &format!("КУПЛЕТИ  ·  {}", song.slides.len()), &visuals);
                for (index, label) in song.slides.iter().enumerate() {
                    let button = egui::Button::new(
                        RichText::new(format!("{}  ·  {}", index + 1, label))
                            .size(15.0)
                            .color(visuals.text_color()),
                    )
                    .wrap()
                    .min_size(Vec2::new(ui.available_width(), 44.0))
                    .fill(visuals.window_fill)
                    .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals)))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add(button).clicked() {
                        actions.project_song = Some((song.id, index));
                    }
                }
                self.apply_actions(actions, ctx);
                return;
            }
        }

        let books: Vec<String> = {
            let mut list: Vec<String> =
                library.songs.iter().map(|song| song.book.clone()).collect();
            list.sort();
            list.dedup();
            list
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Пісні  ·  {}", library.songs.len()))
                    .size(17.0)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Оновити").color(theme::muted(&visuals)))
                            .frame(false),
                    )
                    .clicked()
                {
                    actions.refresh_library = true;
                }
            });
        });
        if !books.is_empty() {
            ui.add_space(2.0);
            egui::ScrollArea::horizontal()
                .id_salt("song-book-chips")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if chip(ui, &visuals, "Усі", self.song_book.is_none()).clicked() {
                            actions.song_book = Some(None);
                        }
                        for book in &books {
                            let selected = self.song_book.as_deref() == Some(book.as_str());
                            let title = if book.is_empty() {
                                "Без збірника"
                            } else {
                                book.as_str()
                            };
                            if chip(ui, &visuals, title, selected).clicked() {
                                actions.song_book = Some(Some(book.clone()));
                            }
                        }
                    });
                });
        }
        ui.add_space(6.0);

        let mut current_book: Option<&str> = None;
        for song in &library.songs {
            if let Some(book) = &self.song_book {
                if &song.book != book {
                    continue;
                }
            } else if self.song_book.is_none() {
                let name = if song.book.is_empty() {
                    "Без збірника"
                } else {
                    song.book.as_str()
                };
                if current_book != Some(name) {
                    current_book = Some(name);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(name)
                            .size(12.0)
                            .strong()
                            .color(theme::muted(&visuals)),
                    );
                }
            }
            let title = if song.title.trim().is_empty() {
                "Без назви".to_string()
            } else {
                song.title.clone()
            };
            let text = RichText::new(format!("{:>3}   {}", song.number, title))
                .size(16.0)
                .color(visuals.text_color());
            let button = egui::Button::new(text)
                .wrap()
                .min_size(Vec2::new(ui.available_width(), 46.0))
                .fill(visuals.window_fill)
                .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals)))
                .corner_radius(CornerRadius::same(9));
            if ui.add(button).clicked() {
                actions.open_song = Some(Some(song.id));
            }
        }
        if library.songs.is_empty() {
            empty_card(ui, &visuals, "У бібліотеці ще немає пісень.");
        }
        self.apply_actions(actions, ctx);
    }

    fn slides_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let visuals = ui.visuals().clone();
        let mut actions = PendingActions::default();
        let Some(library) = self.library.as_ref() else {
            loading_card(ui, &visuals, "Завантаження слайд-шоу…");
            self.apply_actions(actions, ctx);
            return;
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Слайд-шоу  ·  {}", library.slideshows.len()))
                    .size(17.0)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Оновити").color(theme::muted(&visuals)))
                            .frame(false),
                    )
                    .clicked()
                {
                    actions.refresh_library = true;
                }
            });
        });
        ui.add_space(6.0);

        for show in &library.slideshows {
            card(ui, &visuals, |ui| {
                ui.label(RichText::new(&show.name).size(18.0).strong());
                if !show.info.trim().is_empty() {
                    ui.label(
                        RichText::new(&show.info)
                            .size(13.0)
                            .color(theme::muted(&visuals)),
                    );
                }
                ui.add_space(6.0);
                if accent_button(
                    ui,
                    &visuals,
                    "Показати",
                    Vec2::new(ui.available_width(), 44.0),
                )
                .clicked()
                {
                    actions.project_slideshow = Some(show.id);
                }
            });
            ui.add_space(6.0);
        }
        if library.slideshows.is_empty() {
            empty_card(ui, &visuals, "На комп'ютері ще немає слайд-шоу.");
        }
        self.apply_actions(actions, ctx);
    }

    fn bible_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let visuals = ui.visuals().clone();
        let mut actions = PendingActions::default();

        let primary = self
            .library
            .as_ref()
            .map(|library| library.primary_bible_id)
            .unwrap_or(0);
        if primary == 0 && self.library.is_some() {
            empty_card(
                ui,
                &visuals,
                "Основну версію Біблії не вибрано на комп'ютері. Виберіть її в налаштуваннях RustProjector.",
            );
            self.apply_actions(actions, ctx);
            return;
        }

        let Some(books) = self.books.as_ref() else {
            loading_card(ui, &visuals, "Завантаження книг Біблії…");
            if ui.button("Спробувати ще").clicked() {
                actions.books = true;
            }
            self.apply_actions(actions, ctx);
            return;
        };

        if self.bible_book.is_none() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Біблія  ·  {}", books.version.name))
                        .size(17.0)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Оновити").color(theme::muted(&visuals)),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        actions.books = true;
                    }
                });
            });
            ui.add_space(6.0);
            for book in &books.books {
                let text = RichText::new(format!("{}    {} розд.", book.name, book.chapters))
                    .size(16.0)
                    .color(visuals.text_color());
                let button = egui::Button::new(text)
                    .wrap()
                    .min_size(Vec2::new(ui.available_width(), 46.0))
                    .fill(visuals.window_fill)
                    .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals)))
                    .corner_radius(CornerRadius::same(9));
                if ui.add(button).clicked() {
                    actions.open_book = Some(book.id);
                }
            }
            self.apply_actions(actions, ctx);
            return;
        }

        let book_id = self.bible_book.unwrap_or(0);
        let book = books.books.iter().find(|book| book.id == book_id);
        let Some(book) = book else {
            self.bible_book = None;
            self.apply_actions(actions, ctx);
            return;
        };

        if ui
            .add(
                egui::Button::new(RichText::new("‹ Книги").color(theme::accent(&visuals)))
                    .frame(false),
            )
            .clicked()
        {
            self.bible_book = None;
            self.bible_chapter = None;
            self.chapter = None;
            self.bible_selection.clear();
        }
        ui.label(RichText::new(&book.name).size(22.0).strong());
        ui.label(
            RichText::new(format!("{} розділів", book.chapters))
                .size(13.0)
                .color(theme::muted(&visuals)),
        );

        if let Some(chapter_number) = self.bible_chapter {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(chapter_number > 1, egui::Button::new("‹ Попередній"))
                    .clicked()
                {
                    actions.open_chapter = Some(chapter_number - 1);
                }
                if ui
                    .add_enabled(
                        chapter_number < book.chapters,
                        egui::Button::new("Наступний ›"),
                    )
                    .clicked()
                {
                    actions.open_chapter = Some(chapter_number + 1);
                }
            });
            ui.add_space(6.0);

            let loaded = self
                .chapter
                .as_ref()
                .filter(|chapter| chapter.book_id == book_id && chapter.chapter == chapter_number);
            if let Some(chapter) = loaded {
                ui.horizontal(|ui| {
                    section_title(
                        ui,
                        &format!("{} {}", chapter.book_name.to_uppercase(), chapter.chapter),
                        &visuals,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("віршів: {}", chapter.verses.len()))
                                .size(12.0)
                                .color(theme::muted(&visuals)),
                        );
                    });
                });
                ui.add_space(2.0);
                for (index, verse) in chapter.verses.iter().enumerate() {
                    let selected = self.bible_selection.contains(&index);
                    let text = RichText::new(format!("{}  {}", verse.number, verse.text))
                        .size(15.5)
                        .color(if selected {
                            theme::on_accent(&visuals)
                        } else {
                            visuals.text_color()
                        });
                    let button = egui::Button::new(text)
                        .wrap()
                        .min_size(Vec2::new(ui.available_width(), 44.0))
                        .fill(if selected {
                            theme::accent(&visuals)
                        } else {
                            visuals.window_fill
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if selected {
                                theme::accent(&visuals)
                            } else {
                                theme::card_stroke(&visuals)
                            },
                        ))
                        .corner_radius(CornerRadius::same(9));
                    if ui.add(button).clicked() {
                        actions.toggle_verse = Some(index);
                    }
                }
                ui.add_space(10.0);
                let selected_count = self.bible_selection.len();
                let label = if selected_count == 0 {
                    "Проєктувати вибране".to_string()
                } else {
                    format!("Проєктувати вибране  ·  {selected_count}")
                };
                if accent_button(ui, &visuals, &label, Vec2::new(ui.available_width(), 50.0))
                    .clicked()
                {
                    let ids: Vec<String> = self
                        .bible_selection
                        .iter()
                        .filter_map(|index| chapter.verses.get(*index))
                        .map(|verse| verse.id.clone())
                        .collect();
                    actions.project_bible = Some(ids);
                }
                ui.add_space(4.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 42.0],
                        egui::Button::new("Увесь розділ на екран"),
                    )
                    .clicked()
                {
                    actions.project_bible = Some(
                        chapter
                            .verses
                            .iter()
                            .map(|verse| verse.id.clone())
                            .collect(),
                    );
                }
            } else {
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Завантаження розділу…").color(theme::muted(&visuals)));
                });
            }
        } else {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for chapter in 1..=book.chapters.max(0) {
                    let button = egui::Button::new(
                        RichText::new(chapter.to_string())
                            .size(16.0)
                            .color(visuals.text_color()),
                    )
                    .min_size(Vec2::splat(46.0))
                    .fill(visuals.window_fill)
                    .stroke(Stroke::new(1.0_f32, theme::card_stroke(&visuals)))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add(button).clicked() {
                        actions.open_chapter = Some(chapter);
                    }
                }
            });
        }

        self.apply_actions(actions, ctx);
    }

    fn connect_screen(&mut self, ctx: &egui::Context) {
        let visuals = ctx.style().visuals.clone();
        let mut actions = PendingActions::default();
        let mut code_entry = self.code_entry.clone();
        let mut host = self.connection.host.clone();
        let mut port = if self.connection.port >= 1024 {
            self.connection.port
        } else {
            rp_remote_proto::DEFAULT_HTTP_PORT
        };
        let left = (16.0 + self.safe_area.left).round().clamp(0.0, 100.0) as i8;
        let right = (16.0 + self.safe_area.right).round().clamp(0.0, 100.0) as i8;
        let bottom = self.safe_area.bottom;
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(visuals.panel_fill)
                    .inner_margin(Margin {
                        left,
                        right,
                        top: 12,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("connect-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Керуйте проєкцією з телефона")
                                .size(25.0)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(
                                "Телефон і комп'ютер мають бути в одній Wi-Fi мережі.",
                            )
                            .color(theme::muted(&visuals))
                            .size(14.0),
                        );
                        ui.add_space(12.0);

                        if self.attempted && !self.status.is_connected() {
                            match &self.status {
                                ConnectionStatus::Connecting => {
                                    card(ui, &visuals, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label("Підключення…");
                                        });
                                    });
                                }
                                ConnectionStatus::Offline(message) => {
                                    card(ui, &visuals, |ui| {
                                        ui.label(
                                            RichText::new(message)
                                                .color(theme::danger(&visuals))
                                                .size(14.0),
                                        );
                                    });
                                }
                                ConnectionStatus::Connected => {}
                            }
                            ui.add_space(10.0);
                        }

                        ui.horizontal(|ui| {
                            section_title(ui, "КОМП'ЮТЕРИ В МЕРЕЖІ", &visuals);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Оновити")
                                                    .color(theme::accent(&visuals))
                                                    .size(13.0),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        actions.refresh_discovery = true;
                                    }
                                },
                            );
                        });
                        if self.discovery_running {
                            card(ui, &visuals, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Пошук RustProjector…")
                                            .color(theme::muted(&visuals)),
                                    );
                                });
                            });
                        } else if self.discovered.is_empty() {
                            card(ui, &visuals, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Комп'ютер не знайдено. Перевірте, що пульт увімкнено в RustProjector, і натисніть «Оновити».",
                                    )
                                    .size(14.0),
                                );
                            });
                        } else {
                            for (index, server) in self.discovered.iter().enumerate() {
                                let selected = self.selected_server.as_deref()
                                    == Some(server.address().as_str());
                                let text = RichText::new(server.address())
                                    .size(16.0)
                                    .color(if selected {
                                        theme::on_accent(&visuals)
                                    } else {
                                        visuals.text_color()
                                    });
                                let button = egui::Button::new(text)
                                    .min_size(Vec2::new(ui.available_width(), 48.0))
                                    .fill(if selected {
                                        theme::accent(&visuals)
                                    } else {
                                        visuals.window_fill
                                    })
                                    .stroke(Stroke::new(
1.0_f32,
                                        if selected {
                                            theme::accent(&visuals)
                                        } else {
                                            theme::card_stroke(&visuals)
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(10));
                                if ui.add(button).clicked() {
                                    actions.select_server = Some(index);
                                }
                            }
                        }

                        ui.add_space(12.0);
                        if !host.trim().is_empty() {
                            card(ui, &visuals, |ui| {
                                section_title(ui, "КОД ДОСТУПУ", &visuals);
                                ui.label(
                                    RichText::new(
                                        "Введіть шестизначний код, який показано на комп'ютері.",
                                    )
                                    .size(13.0)
                                    .color(theme::muted(&visuals)),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}:{}",
                                        host,
                                        port
                                    ))
                                    .monospace()
                                    .size(14.0)
                                    .color(theme::accent(&visuals)),
                                );
                                ui.add_space(8.0);
                                code_slots(ui, &code_entry, &visuals);
                                ui.add_space(8.0);
                                keypad(
                                    ui,
                                    &visuals,
                                    &mut code_entry,
                                    &mut actions.connect,
                                );
                                ui.add_space(4.0);
                                let enabled = code_entry.len() == 6;
                                if ui
                                    .add_enabled(
                                        enabled,
                                        egui::Button::new(
                                            RichText::new("Підключитися")
                                                .size(17.0)
                                                .color(theme::on_accent(&visuals)),
                                        )
                                        .min_size(Vec2::new(ui.available_width(), 48.0))
                                        .fill(theme::accent(&visuals))
                                        .corner_radius(CornerRadius::same(10)),
                                    )
                                    .clicked()
                                {
                                    actions.connect = true;
                                }
                            });
                        } else {
                            empty_card(
                                ui,
                                &visuals,
                                "Виберіть комп'ютер зі списку вище. Якщо його не видно, введіть адресу вручну.",
                            );
                        }

                        ui.add_space(12.0);
                        egui::CollapsingHeader::new(
                            RichText::new("Ввести адресу вручну")
                                .color(theme::muted(&visuals))
                                .size(14.0),
                        )
                        .id_salt("manual-address")
                        .default_open(self.discovered.is_empty() && !self.discovery_running)
                        .show(ui, |ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("IP-адреса комп'ютера")
                                    .size(13.0)
                                    .color(theme::muted(&visuals)),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut host)
                                    .hint_text("192.168.0.10")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.horizontal(|ui| {
                                ui.label("Порт");
                                ui.add(
                                    egui::DragValue::new(&mut port)
                                        .range(1024..=65535)
                                        .speed(1.0),
                                );
                            });
                            ui.label(
                                RichText::new("Код доступу")
                                    .size(13.0)
                                    .color(theme::muted(&visuals)),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut code_entry)
                                    .hint_text("000000")
                                    .char_limit(6)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(120.0),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add_enabled(
                                    !host.trim().is_empty() && code_entry.len() == 6,
                                    egui::Button::new(
                                        RichText::new("Підключитися")
                                            .color(theme::on_accent(&visuals)),
                                    )
                                    .min_size(Vec2::new(ui.available_width(), 44.0))
                                    .fill(theme::accent(&visuals))
                                    .corner_radius(CornerRadius::same(10)),
                                )
                                .clicked()
                            {
                                actions.connect = true;
                            }
                        });
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            let android = crate::android_sdk_version()
                                .map(|sdk| format!(" · Android {sdk}"))
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!(
                                    "RustProjector Remote {}{android}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .size(11.0)
                                .color(theme::muted(&visuals)),
                            );
                            ui.add_space(2.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Перевірити оновлення")
                                            .size(12.0)
                                            .color(theme::accent(&visuals)),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::new(150.0, 32.0)),
                                )
                                .clicked()
                            {
                                actions.check_update = true;
                            }
                        });
                        ui.add_space(bottom + 8.0);
                    });
            });

        self.connection.host = host.trim().to_string();
        self.connection.port = port;
        self.code_entry = code_entry;
        self.connection.code = self.code_entry.clone();
        if actions.connect {
            if self.connection.host.trim().is_empty() {
                self.show_toast("Спершу виберіть комп'ютер у мережі", true);
            } else if self.code_entry.len() != 6 {
                self.show_toast("Код доступу має складатися з 6 цифр", true);
            } else {
                let host = self.connection.host.clone();
                let port = self.connection.port;
                let code = self.code_entry.clone();
                self.begin_connect(host, port, code, ctx.clone());
            }
            actions.connect = false;
        }
        self.apply_actions(actions, ctx);
    }

    fn toast_layer(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else {
            return;
        };
        let age = self.now - toast.shown_at;
        if age > 4.0 {
            self.toast = None;
            return;
        }
        let visuals = ctx.style().visuals.clone();
        let fill = if toast.error {
            Color32::from_rgb(196, 43, 28)
        } else if visuals.dark_mode {
            Color32::from_rgb(58, 58, 58)
        } else {
            Color32::from_rgb(43, 43, 43)
        };
        egui::Area::new("rp-remote-toast".into())
            .anchor(
                Align2::CENTER_BOTTOM,
                Vec2::new(0.0, -88.0 - self.safe_area.bottom),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(fill)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.set_max_width(320.0);
                        ui.label(RichText::new(&toast.text).color(Color32::WHITE).size(14.0));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

impl eframe::App for RemoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.now = ctx.input(|input| input.time);
        let screen_size = ctx.screen_rect().size();
        // Querying the system bars through JNI is cheap, but there is no need
        // to do it on every frame.  Screen-size changes catch rotation, and the
        // timed poll catches bars that appear after the first frame.
        if screen_size != self.last_screen_size || self.now - self.last_inset_check >= 0.25 {
            let (left, top, right, bottom) = crate::safe_area_insets();
            let pixels_per_point = ctx.pixels_per_point().max(0.01);
            self.safe_area = SafeArea {
                left: left.max(0) as f32 / pixels_per_point,
                top: top.max(0) as f32 / pixels_per_point,
                right: right.max(0) as f32 / pixels_per_point,
                bottom: bottom.max(0) as f32 / pixels_per_point,
            };
            self.last_screen_size = screen_size;
            self.last_inset_check = self.now;
            if left > 0 || top > 0 || right > 0 || bottom > 0 {
                self.inset_attempts = 0;
            } else {
                self.inset_attempts = self.inset_attempts.saturating_add(1);
            }
        }
        #[cfg(target_os = "android")]
        if self.inset_attempts > 0 && self.inset_attempts < 40 {
            // Insets can arrive a frame or two after the surface is created.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        self.poll_events();
        self.poll_discovery();
        self.poll_update();
        self.top_bar(ctx);
        self.update_banner(ctx);
        if self.view == View::Main {
            self.bottom_nav(ctx);
        }
        if self.view == View::Main {
            self.central(ctx);
        } else {
            self.connect_screen(ctx);
        }
        self.toast_layer(ctx);
        if self.view == View::Connect || !self.status.is_connected() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.update.needs_repaint() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn brand_badge(ui: &mut Ui, visuals: &egui::Visuals) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), theme::accent(visuals));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "RP",
        FontId::proportional(15.0),
        theme::on_accent(visuals),
    );
}

fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

fn section_title(ui: &mut Ui, text: &str, visuals: &egui::Visuals) {
    ui.label(
        RichText::new(text)
            .size(11.5)
            .strong()
            .color(theme::muted(visuals)),
    );
}

fn card(ui: &mut Ui, visuals: &egui::Visuals, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(visuals.window_fill)
        .stroke(Stroke::new(1.0_f32, theme::card_stroke(visuals)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(13))
        .show(ui, add);
}

fn accent_button(ui: &mut Ui, visuals: &egui::Visuals, text: &str, size: Vec2) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .size(16.0)
                .color(theme::on_accent(visuals)),
        )
        .min_size(size)
        .fill(theme::accent(visuals))
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10)),
    )
}

fn toggle_tile(
    ui: &mut Ui,
    visuals: &egui::Visuals,
    title: &str,
    state: &str,
    active: bool,
    width: f32,
) -> bool {
    let fill = if active {
        theme::accent(visuals)
    } else {
        visuals.window_fill
    };
    let text_color = if active {
        theme::on_accent(visuals)
    } else {
        visuals.text_color()
    };
    let button = egui::Button::new(
        RichText::new(format!("{title}\n{state}"))
            .size(14.0)
            .color(text_color),
    )
    .min_size(Vec2::new(width, 58.0))
    .fill(fill)
    .stroke(Stroke::new(
        1.0_f32,
        if active {
            theme::accent(visuals)
        } else {
            theme::card_stroke(visuals)
        },
    ))
    .corner_radius(CornerRadius::same(11));
    ui.add(button).clicked()
}

fn chip(ui: &mut Ui, visuals: &egui::Visuals, text: &str, selected: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).size(14.0).color(if selected {
        theme::on_accent(visuals)
    } else {
        visuals.text_color()
    }))
    .corner_radius(CornerRadius::same(16))
    .fill(if selected {
        theme::accent(visuals)
    } else {
        visuals.window_fill
    })
    .stroke(Stroke::new(
        1.0_f32,
        if selected {
            theme::accent(visuals)
        } else {
            theme::card_stroke(visuals)
        },
    ));
    ui.add(button)
}

fn loading_card(ui: &mut Ui, visuals: &egui::Visuals, text: &str) {
    card(ui, visuals, |ui| {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(text).color(theme::muted(visuals)));
        });
    });
}

fn empty_card(ui: &mut Ui, visuals: &egui::Visuals, text: &str) {
    card(ui, visuals, |ui| {
        ui.label(RichText::new(text).color(theme::muted(visuals)).size(14.0));
    });
}

fn code_slots(ui: &mut Ui, code: &str, visuals: &egui::Visuals) {
    let digits: Vec<char> = code.chars().collect();
    let slot = 38.0;
    let gap = 7.0;
    let total = slot * 6.0 + gap * 5.0;
    let available = ui.available_width();
    ui.horizontal(|ui| {
        ui.add_space(((available - total) / 2.0).max(0.0));
        for index in 0..6 {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(slot), Sense::hover());
            ui.painter().rect(
                rect,
                CornerRadius::same(8),
                if digits.get(index).is_some() {
                    theme::accent(visuals).gamma_multiply(0.16)
                } else {
                    visuals.extreme_bg_color
                },
                Stroke::new(
                    1.0_f32,
                    if digits.get(index).is_some() {
                        theme::accent(visuals)
                    } else {
                        theme::card_stroke(visuals)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            if let Some(digit) = digits.get(index) {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    digit.to_string(),
                    FontId::monospace(21.0),
                    theme::accent(visuals),
                );
            }
            if index < 5 {
                ui.add_space(gap);
            }
        }
    });
}

fn keypad(ui: &mut Ui, visuals: &egui::Visuals, code: &mut String, connect: &mut bool) {
    let gap = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - gap * 2.0) / 3.0).max(70.0);
    let key = |ui: &mut Ui, label: &str, enabled: bool| -> bool {
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(label).size(20.0))
                .min_size(Vec2::new(width, 48.0))
                .corner_radius(CornerRadius::same(10)),
        )
        .clicked()
    };
    ui.horizontal(|ui| {
        for label in ["1", "2", "3"] {
            if key(ui, label, true) && code.len() < 6 {
                code.push_str(label);
            }
        }
    });
    ui.horizontal(|ui| {
        for label in ["4", "5", "6"] {
            if key(ui, label, true) && code.len() < 6 {
                code.push_str(label);
            }
        }
    });
    ui.horizontal(|ui| {
        for label in ["7", "8", "9"] {
            if key(ui, label, true) && code.len() < 6 {
                code.push_str(label);
            }
        }
    });
    ui.horizontal(|ui| {
        if key(ui, "0", true) && code.len() < 6 {
            code.push('0');
        }
        if key(ui, "Стерти", true) {
            code.pop();
        }
        if ui
            .add_enabled(
                code.len() == 6,
                egui::Button::new(
                    RichText::new("OK")
                        .size(18.0)
                        .color(theme::on_accent(visuals)),
                )
                .min_size(Vec2::new(width, 48.0))
                .fill(theme::accent(visuals))
                .corner_radius(CornerRadius::same(10)),
            )
            .clicked()
        {
            *connect = true;
        }
    });
}

/// Desktop preview entry point.
pub fn run_desktop() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([430.0, 860.0])
            .with_min_inner_size([340.0, 560.0])
            .with_title("RustProjector Remote"),
        ..Default::default()
    };
    eframe::run_native(
        "RustProjector Remote",
        options,
        Box::new(|cc| Ok(Box::new(RemoteApp::new(cc)))),
    )
}
