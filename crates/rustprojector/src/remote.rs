//! Built-in LAN server that lets the RustProjector Remote phone application
//! control the projector.
//!
//! The server is intentionally small: a blocking HTTP listener on a background
//! thread, a shared command queue drained by the UI thread and the same SQLite
//! database opened a second time for library and Bible queries.  Authentication
//! is a six digit access code shown on the desktop, with a short lockout after
//! repeated failures.

use crate::project::Projected;
use rp_core::{BibleVersion, Database, Settings, SlideShow};
use rp_remote_proto::{
    RemoteBible, RemoteBibleBook, RemoteBibleBooks, RemoteBibleChapter, RemoteBibleVerse,
    RemoteChapterRequest, RemoteCommand, RemoteDiscovery, RemoteInfo, RemoteLibrary,
    RemoteProjection, RemoteReply, RemoteSlideshow, RemoteSong, RemoteState, APP_NAME, CODE_HEADER,
    DISCOVERY_PORT, DISCOVERY_REQUEST,
};
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

/// Default TCP port of the remote control server.
const MAX_BODY_BYTES: u64 = 64 * 1024;
const MAX_FAILED_ATTEMPTS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);

/// Generate a fresh six digit access code.
pub fn generate_access_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    format!("{:06}", rng.gen_range(0..=999_999u32))
}

/// Fill in a missing or malformed access code.
pub fn ensure_access_code(settings: &mut Settings) -> bool {
    let code = settings.remote.access_code.trim();
    let valid = code.len() == 6 && code.chars().all(|c| c.is_ascii_digit());
    if !valid {
        settings.remote.access_code = generate_access_code();
        true
    } else {
        false
    }
}

/// All non-loopback IPv4 addresses of this computer.
pub fn local_ipv4_addresses() -> Vec<String> {
    let mut addresses = Vec::new();
    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        for (_, ip) in interfaces {
            if let IpAddr::V4(ip) = ip {
                if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
                    addresses.push(ip.to_string());
                }
            }
        }
    }
    addresses.sort_by_key(|ip| {
        if ip.starts_with("192.168.") {
            0
        } else if ip.starts_with("10.") {
            1
        } else {
            2
        }
    });
    addresses.dedup();
    if addresses.is_empty() {
        addresses.push("127.0.0.1".into());
    }
    addresses
}

/// Human readable URLs for the phone connection screen.
pub fn local_urls(port: u16) -> Vec<String> {
    local_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect()
}

#[derive(Clone, Debug, Default)]
struct RemoteStats {
    requests: u64,
    clients: HashSet<String>,
    last_client: Option<String>,
}

struct Shared {
    access_code: String,
    state: RemoteState,
    commands: VecDeque<RemoteCommand>,
    stats: RemoteStats,
    failed_attempts: u32,
    blocked_until: Option<Instant>,
}

#[derive(Clone, PartialEq)]
struct Fingerprint {
    source: String,
    index: usize,
    count: usize,
    label: String,
    black: bool,
    projector_open: bool,
    video: bool,
    auto_next: bool,
    slide_seconds: f32,
}

struct ServerHandle {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    discovery_stop: Arc<AtomicBool>,
    discovery_thread: Option<JoinHandle<()>>,
    port: u16,
}

/// Owns the background server and the shared command queue.
pub struct RemoteService {
    shared: Arc<Mutex<Shared>>,
    db_path: PathBuf,
    server: Option<ServerHandle>,
    pub enabled: bool,
    pub port: u16,
    pub access_code: String,
    pub local_urls: Vec<String>,
    pub error: Option<String>,
    pub last_client: Option<String>,
    pub client_count: usize,
    pub request_count: u64,
    fingerprint: Option<Fingerprint>,
}

impl RemoteService {
    pub fn new(settings: &rp_core::RemoteSettings, db_path: &Path) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            access_code: settings.access_code.clone(),
            state: RemoteState {
                app: APP_NAME.into(),
                version: rp_core::APP_VERSION.into(),
                projection: RemoteProjection::default(),
                primary_bible_id: 0,
            },
            commands: VecDeque::new(),
            stats: RemoteStats::default(),
            failed_attempts: 0,
            blocked_until: None,
        }));
        let mut service = Self {
            shared,
            db_path: db_path.to_path_buf(),
            server: None,
            enabled: settings.enabled,
            port: settings.port.max(1024),
            access_code: settings.access_code.clone(),
            local_urls: local_urls(settings.port.max(1024)),
            error: None,
            last_client: None,
            client_count: 0,
            request_count: 0,
            fingerprint: None,
        };
        if service.enabled {
            service.start();
        }
        service
    }

    pub fn is_running(&self) -> bool {
        self.server.is_some()
    }

    /// Apply settings changed in the remote control dialog.
    pub fn configure(&mut self, enabled: bool, port: u16, access_code: &str) {
        let port = port.max(1024);
        let code_changed = !access_code.is_empty() && access_code != self.access_code;
        if code_changed {
            self.access_code = access_code.to_string();
            let mut shared = lock(&self.shared);
            shared.access_code = self.access_code.clone();
            shared.failed_attempts = 0;
            shared.blocked_until = None;
        }

        let restart = self
            .server
            .as_ref()
            .is_some_and(|server| server.port != port);
        if restart {
            self.stop();
        }
        self.enabled = enabled;
        self.port = port;
        self.local_urls = local_urls(port);
        if enabled {
            if self.server.is_none() {
                self.start();
            }
        } else {
            self.stop();
            self.error = None;
        }
    }

    fn start(&mut self) {
        self.stop();
        let address = ("0.0.0.0", self.port);
        let server = match Server::http(address) {
            Ok(server) => server,
            Err(error) => {
                self.error = Some(format!("Не вдалося відкрити порт {}: {error}", self.port));
                return;
            }
        };

        let shared = self.shared.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let db_path = self.db_path.clone();
        let thread = std::thread::Builder::new()
            .name("rustprojector-remote".into())
            .spawn(move || server_loop(server, shared, stop_thread, db_path));
        match thread {
            Ok(thread) => {
                let discovery_stop = Arc::new(AtomicBool::new(false));
                let discovery_port = self.port;
                let discovery_flag = discovery_stop.clone();
                let discovery_thread = std::thread::Builder::new()
                    .name("rustprojector-discovery".into())
                    .spawn(move || discovery_loop(discovery_port, discovery_flag))
                    .ok();
                self.server = Some(ServerHandle {
                    stop,
                    thread,
                    discovery_stop,
                    discovery_thread,
                    port: self.port,
                });
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Не вдалося запустити пульт: {error}"));
            }
        }
    }

    fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            server.stop.store(true, Ordering::Relaxed);
            server.discovery_stop.store(true, Ordering::Relaxed);
            let _ = server.thread.join();
            if let Some(thread) = server.discovery_thread {
                let _ = thread.join();
            }
        }
    }

    /// Refresh the state served to phones.  The projection labels are rebuilt
    /// only when something visible changed, not on every frame.
    pub fn update_snapshot(
        &mut self,
        presentation: &crate::project::Presentation,
        projector_open: bool,
    ) {
        let current = presentation.current();
        let label = current
            .map(|item| item.label().to_string())
            .unwrap_or_default();
        let video = matches!(current, Some(Projected::Video { .. }));
        let fingerprint = Fingerprint {
            source: presentation.source.clone(),
            index: presentation.index,
            count: presentation.slides.len(),
            label,
            black: presentation.black,
            projector_open,
            video,
            auto_next: presentation.auto_next,
            slide_seconds: presentation.slide_seconds,
        };
        if self.fingerprint.as_ref() == Some(&fingerprint) {
            return;
        }

        let projection = RemoteProjection {
            active: !presentation.slides.is_empty(),
            source: presentation.source.clone(),
            index: presentation.index,
            count: presentation.slides.len(),
            label: fingerprint.label.clone(),
            labels: presentation
                .slides
                .iter()
                .map(|slide| slide.label().to_string())
                .collect(),
            black: presentation.black,
            projector_open,
            video,
            auto_next: presentation.auto_next,
            slide_seconds: presentation.slide_seconds,
        };
        let mut shared = lock(&self.shared);
        shared.state.projection = projection;
        drop(shared);
        self.refresh_stats();
        self.fingerprint = Some(fingerprint);
    }

    /// Commands queued by phones since the previous frame.
    pub fn take_commands(&mut self) -> Vec<RemoteCommand> {
        let mut shared = lock(&self.shared);
        let commands = shared.commands.drain(..).collect();
        drop(shared);
        self.refresh_stats();
        commands
    }

    pub fn refresh_stats(&mut self) {
        let shared = lock(&self.shared);
        self.client_count = shared.stats.clients.len();
        self.last_client = shared.stats.last_client.clone();
        self.request_count = shared.stats.requests;
    }
}

impl Drop for RemoteService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn lock(shared: &Arc<Mutex<Shared>>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn server_loop(
    server: Server,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    db_path: PathBuf,
) {
    let db = Database::open(&db_path).ok();
    while !stop.load(Ordering::Relaxed) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => handle_request(request, &shared, db.as_ref()),
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

/// Answer UDP discovery probes from the phone application.
fn discovery_loop(port: u16, stop: Arc<AtomicBool>) {
    let Ok(socket) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else {
        return;
    };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(200)));
    let reply = RemoteDiscovery {
        app: APP_NAME.into(),
        version: rp_core::APP_VERSION.into(),
        port,
    };
    let Ok(reply) = serde_json::to_vec(&reply) else {
        return;
    };
    let mut buffer = [0u8; 512];
    while !stop.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buffer) {
            Ok((length, source)) => {
                if &buffer[..length] == DISCOVERY_REQUEST.as_bytes() {
                    let _ = socket.send_to(&reply, source);
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
    }
}

fn handle_request(mut request: Request, shared: &Arc<Mutex<Shared>>, db: Option<&Database>) {
    let method = request.method().clone();
    let path = request.url().split('?').next().unwrap_or("").to_string();

    if method == Method::Options {
        respond_empty(request);
        return;
    }

    if method == Method::Get && path == "/api/ping" {
        let info = RemoteInfo {
            app: APP_NAME.into(),
            version: rp_core::APP_VERSION.into(),
        };
        respond_json(request, 200, &info);
        return;
    }

    let code = request
        .headers()
        .iter()
        .find(|header| header.field.equiv(CODE_HEADER))
        .map(|header| header.value.as_str().to_string());
    let authorized = match code {
        Some(code) => check_code(shared, &code),
        None => AuthResult::Unauthorized,
    };
    match authorized {
        AuthResult::Blocked => {
            respond_error(
                request,
                429,
                "Забагато невдалих спроб. Спробуйте через 30 секунд.",
            );
            return;
        }
        AuthResult::Unauthorized => {
            respond_error(request, 401, "Невірний код доступу.");
            return;
        }
        AuthResult::Ok => {}
    }

    {
        let mut shared = lock(shared);
        shared.stats.requests += 1;
        if let Some(peer) = request.remote_addr().map(|addr| addr.ip().to_string()) {
            shared.stats.clients.insert(peer.clone());
            shared.stats.last_client = Some(peer);
        }
    }

    match (method, path.as_str()) {
        (Method::Get, "/api/state") => {
            // Read the primary Bible straight from the database on every
            // poll: the desktop persists it whenever another version is
            // browsed, and the phone uses the change to refresh its books.
            let primary = db
                .and_then(|db| primary_bible(db).ok())
                .flatten()
                .map(|(_, id)| id)
                .unwrap_or(0);
            let state = {
                let mut shared = lock(shared);
                shared.state.primary_bible_id = primary;
                shared.state.clone()
            };
            respond_json(request, 200, &state);
        }
        (Method::Get, "/api/library") => match db {
            Some(db) => match load_library(db) {
                Ok(library) => respond_json(request, 200, &library),
                Err(error) => respond_error(request, 500, &error),
            },
            None => respond_error(request, 500, "База даних недоступна."),
        },
        (Method::Post, "/api/command") => {
            let mut body = String::new();
            if request
                .as_reader()
                .take(MAX_BODY_BYTES)
                .read_to_string(&mut body)
                .is_err()
            {
                respond_error(request, 400, "Не вдалося прочитати команду.");
                return;
            }
            match serde_json::from_str::<RemoteCommand>(&body) {
                Ok(command) => {
                    lock(shared).commands.push_back(command);
                    respond_json(
                        request,
                        200,
                        &RemoteReply {
                            ok: true,
                            error: String::new(),
                        },
                    );
                }
                Err(error) => respond_error(request, 400, &format!("Невірна команда: {error}")),
            }
        }
        (Method::Post, "/api/bible/books") => match db {
            Some(db) => match load_books(db) {
                Ok(Some(books)) => respond_json(request, 200, &books),
                Ok(None) => respond_error(request, 404, "Основну версію Біблії не вибрано."),
                Err(error) => respond_error(request, 500, &error),
            },
            None => respond_error(request, 500, "База даних недоступна."),
        },
        (Method::Post, "/api/bible/chapter") => {
            let mut body = String::new();
            if request
                .as_reader()
                .take(MAX_BODY_BYTES)
                .read_to_string(&mut body)
                .is_err()
            {
                respond_error(request, 400, "Не вдалося прочитати запит.");
                return;
            }
            let chapter: RemoteChapterRequest = match serde_json::from_str(&body) {
                Ok(chapter) => chapter,
                Err(error) => {
                    respond_error(request, 400, &format!("Невірний запит: {error}"));
                    return;
                }
            };
            match db {
                Some(db) => match load_chapter(db, chapter.book, chapter.chapter) {
                    Ok(Some(chapter)) => respond_json(request, 200, &chapter),
                    Ok(None) => respond_error(request, 404, "Розділ не знайдено."),
                    Err(error) => respond_error(request, 500, &error),
                },
                None => respond_error(request, 500, "База даних недоступна."),
            }
        }
        _ => respond_error(request, 404, "Невідомий запит."),
    }
}

enum AuthResult {
    Ok,
    Unauthorized,
    Blocked,
}

fn check_code(shared: &Arc<Mutex<Shared>>, code: &str) -> AuthResult {
    let mut shared = lock(shared);
    let now = Instant::now();
    if let Some(until) = shared.blocked_until {
        if now < until {
            return AuthResult::Blocked;
        }
        shared.blocked_until = None;
        shared.failed_attempts = 0;
    }
    if code == shared.access_code {
        shared.failed_attempts = 0;
        AuthResult::Ok
    } else {
        shared.failed_attempts += 1;
        if shared.failed_attempts >= MAX_FAILED_ATTEMPTS {
            shared.failed_attempts = 0;
            shared.blocked_until = Some(now + LOCKOUT);
            AuthResult::Blocked
        } else {
            AuthResult::Unauthorized
        }
    }
}

fn json_header() -> Header {
    Header::from_bytes(
        &b"Content-Type"[..],
        &b"application/json; charset=utf-8"[..],
    )
    .expect("static header")
}

fn cors_header() -> Header {
    Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).expect("static header")
}

fn respond_json<T: Serialize>(request: Request, status: u16, value: &T) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| {
        r#"{"ok":false,"error":"Помилка серіалізації відповіді."}"#.to_string()
    });
    let response = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(json_header())
        .with_header(cors_header())
        .with_header(
            Header::from_bytes(
                &b"Access-Control-Allow-Headers"[..],
                &b"Content-Type, X-Remote-Code"[..],
            )
            .expect("static header"),
        );
    let _ = request.respond(response);
}

fn respond_error(request: Request, status: u16, message: &str) {
    respond_json(
        request,
        status,
        &RemoteReply {
            ok: false,
            error: message.to_string(),
        },
    );
}

fn respond_empty(request: Request) {
    let response = Response::empty(StatusCode(204))
        .with_header(cors_header())
        .with_header(
            Header::from_bytes(
                &b"Access-Control-Allow-Headers"[..],
                &b"Content-Type, X-Remote-Code"[..],
            )
            .expect("static header"),
        )
        .with_header(
            Header::from_bytes(
                &b"Access-Control-Allow-Methods"[..],
                &b"GET, POST, OPTIONS"[..],
            )
            .expect("static header"),
        );
    let _ = request.respond(response);
}

fn load_library(db: &Database) -> Result<RemoteLibrary, String> {
    let mut songs: Vec<RemoteSong> = rp_core::Song::load_all(db)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|song| {
            let count = song.text_list().len();
            let slides = (0..count)
                .map(|index| {
                    let title = song.stanza(index).stanza_title;
                    let title = title.trim().trim_start_matches('&').trim();
                    if title.is_empty() {
                        format!("Куплет {}", index + 1)
                    } else {
                        title.to_string()
                    }
                })
                .collect();
            RemoteSong {
                id: song.song_id,
                number: song.number,
                title: song.title,
                book: song.songbook_name,
                slides,
            }
        })
        .collect();
    songs.sort_by(|a, b| {
        a.book
            .cmp(&b.book)
            .then(a.number.cmp(&b.number))
            .then(a.title.cmp(&b.title))
    });

    let slideshows = SlideShow::load_all(db)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|show| RemoteSlideshow {
            id: show.id,
            name: show.name,
            info: show.info,
        })
        .collect();

    let bibles: Vec<RemoteBible> = BibleVersion::load_all(db)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|bible| RemoteBible {
            id: bible.id,
            name: bible.name,
            abbreviation: bible.abbreviation,
        })
        .collect();

    let settings = Settings::load(db).map_err(|error| error.to_string())?;
    let primary_bible_id = settings
        .bible_sets
        .primary_bible
        .parse::<i64>()
        .ok()
        .filter(|id| bibles.iter().any(|bible| bible.id == *id))
        .unwrap_or(0);

    Ok(RemoteLibrary {
        songs,
        slideshows,
        bibles,
        primary_bible_id,
    })
}

fn primary_bible(db: &Database) -> Result<Option<(BibleVersion, i64)>, String> {
    let settings = Settings::load(db).map_err(|error| error.to_string())?;
    let Some(id) = settings.bible_sets.primary_bible.parse::<i64>().ok() else {
        return Ok(None);
    };
    let Some(version) = BibleVersion::load(db, id).map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    Ok(Some((version, id)))
}

fn load_books(db: &Database) -> Result<Option<RemoteBibleBooks>, String> {
    let Some((version, id)) = primary_bible(db)? else {
        return Ok(None);
    };
    let mut books = Vec::new();
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, book_name, chapter_count FROM BibleBooks \
             WHERE bible_id = ?1 ORDER BY id",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([id.to_string()], |row| {
            Ok(RemoteBibleBook {
                id: row.get::<_, Option<i64>>(0)?.unwrap_or(0) as i32,
                name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                chapters: row.get::<_, Option<i64>>(2)?.unwrap_or(0) as i32,
            })
        })
        .map_err(|error| error.to_string())?;
    for row in rows {
        books.push(row.map_err(|error| error.to_string())?);
    }
    Ok(Some(RemoteBibleBooks {
        version: RemoteBible {
            id: version.id,
            name: version.name,
            abbreviation: version.abbreviation,
        },
        books,
    }))
}

fn load_chapter(
    db: &Database,
    book_id: i32,
    chapter: i32,
) -> Result<Option<RemoteBibleChapter>, String> {
    let Some((_, id)) = primary_bible(db)? else {
        return Ok(None);
    };
    let book_name: Option<String> = db
        .conn()
        .query_row(
            "SELECT book_name FROM BibleBooks WHERE bible_id = ?1 AND id = ?2 LIMIT 1",
            (id.to_string(), book_id),
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten();
    let Some(book_name) = book_name else {
        return Ok(None);
    };

    let mut verses: Vec<RemoteBibleVerse> = Vec::new();
    let mut stmt = db
        .conn()
        .prepare(
            "SELECT verse_id, verse, verse_text FROM BibleVerse \
             WHERE bible_id = ?1 AND CAST(book AS INTEGER) = ?2 AND chapter = ?3 \
             ORDER BY verse, rowid",
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map((id.to_string(), book_id, chapter), |row| {
            Ok(RemoteBibleVerse {
                id: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                number: row.get::<_, Option<i64>>(1)?.unwrap_or(0) as i32,
                text: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            })
        })
        .map_err(|error| error.to_string())?;
    for row in rows {
        let row = row.map_err(|error| error.to_string())?;
        // Match `BibleSession::chapter`: rows that share a verse number are
        // one versified verse split across database rows.  The desktop joins
        // their ids with commas and their text with spaces; the phone must
        // receive the same shape or it shows duplicate verses and sends only
        // half of a split verse back for projection.
        if let Some(last) = verses.last_mut() {
            if last.number == row.number {
                if !row.id.trim().is_empty() {
                    if !last.id.is_empty() {
                        last.id.push(',');
                    }
                    last.id.push_str(row.id.trim());
                }
                let part = row.text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !part.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push(' ');
                    }
                    last.text.push_str(&part);
                }
                continue;
            }
        }
        verses.push(RemoteBibleVerse {
            id: row.id.trim().to_string(),
            number: row.number,
            text: row.text.split_whitespace().collect::<Vec<_>>().join(" "),
        });
    }
    if verses.is_empty() {
        return Ok(None);
    }
    Ok(Some(RemoteBibleChapter {
        book_id,
        book_name,
        chapter,
        verses,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Presentation, Projected, TextSlide};
    use std::net::TcpListener;

    fn decode<T: serde::de::DeserializeOwned>(response: ureq::Response) -> T {
        let text = response.into_string().unwrap();
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}"))
    }

    fn free_port() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    }

    fn test_service(dir: &Path, code: &str) -> (RemoteService, PathBuf) {
        let path = dir.join("remote-test.rpdb");
        let _db = Database::open(&path).unwrap();
        let settings = rp_core::RemoteSettings {
            enabled: false,
            port: free_port(),
            access_code: code.into(),
        };
        let mut service = RemoteService::new(&settings, &path);
        service.configure(true, settings.port, code);
        assert!(service.is_running(), "{:?}", service.error);
        (service, path)
    }

    #[test]
    fn http_api_requires_the_access_code() {
        let dir = std::env::temp_dir().join(format!(
            "rustprojector-remote-api-{}",
            rand::random::<u32>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut service, _path) = test_service(&dir, "123456");
        let base = format!("http://127.0.0.1:{}", service.port);

        let info: RemoteInfo = decode(ureq::get(&format!("{base}/api/ping")).call().unwrap());
        assert_eq!(info.app, APP_NAME);

        assert!(ureq::get(&format!("{base}/api/state")).call().is_err());

        let state: RemoteState = decode(
            ureq::get(&format!("{base}/api/state"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert_eq!(state.app, APP_NAME);
        assert!(!state.projection.active);

        let presentation = Presentation {
            source: "Тест".into(),
            slides: ["Перший", "Другий"]
                .into_iter()
                .map(|label| {
                    Projected::Text(TextSlide {
                        label: label.into(),
                        ..Default::default()
                    })
                })
                .collect(),
            index: 1,
            black: true,
            ..Default::default()
        };
        service.update_snapshot(&presentation, true);

        let state: RemoteState = decode(
            ureq::get(&format!("{base}/api/state"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert!(state.projection.active);
        assert_eq!(state.projection.index, 1);
        assert_eq!(state.projection.count, 2);
        assert_eq!(
            state.projection.labels,
            vec!["Перший".to_string(), "Другий".to_string()]
        );
        assert!(state.projection.black);
        assert!(state.projection.projector_open);

        let reply: RemoteReply = decode(
            ureq::post(&format!("{base}/api/command"))
                .set(CODE_HEADER, "123456")
                .send_string(r#"{"command":"next"}"#)
                .unwrap(),
        );
        assert!(reply.ok);

        let mut commands = Vec::new();
        for _ in 0..50 {
            commands = service.take_commands();
            if !commands.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(commands, vec![RemoteCommand::Next]);

        let library: RemoteLibrary = decode(
            ureq::get(&format!("{base}/api/library"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert!(library.songs.is_empty());

        drop(service);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wrong_code_is_rejected() {
        let dir = std::env::temp_dir().join(format!(
            "rustprojector-remote-auth-{}",
            rand::random::<u32>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (service, _path) = test_service(&dir, "654321");
        let base = format!("http://127.0.0.1:{}", service.port);
        let error = ureq::get(&format!("{base}/api/state"))
            .set(CODE_HEADER, "000000")
            .call()
            .unwrap_err();
        match error {
            ureq::Error::Status(401, _) => {}
            other => panic!("unexpected error: {other:?}"),
        }
        drop(service);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn insert_test_bible(
        db: &Database,
        name: &str,
        book_id: i32,
        book_name: &str,
        chapter_count: i32,
        rows: &[(i32, i32, &str, &str)],
    ) -> i64 {
        let conn = db.conn();
        conn.execute(
            "INSERT INTO BibleVersions (bible_name, abbreviation, information, right_to_left) \
             VALUES (?1, 'TST', '', 0)",
            (name,),
        )
        .unwrap();
        let version_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO BibleBooks (bible_id, id, book_name, chapter_count) \
             VALUES (?1, ?2, ?3, ?4)",
            (version_id.to_string(), book_id, book_name, chapter_count),
        )
        .unwrap();
        for (chapter, verse, verse_id, text) in rows {
            conn.execute(
                "INSERT INTO BibleVerse (verse_id, bible_id, book, chapter, verse, verse_text) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    *verse_id,
                    version_id.to_string(),
                    book_id.to_string(),
                    *chapter,
                    *verse,
                    *text,
                ),
            )
            .unwrap();
        }
        version_id
    }

    fn set_test_primary(db: &Database, primary: &str) {
        let mut settings = Settings::load(db).unwrap();
        settings.bible_sets.primary_bible = primary.to_string();
        settings.save(db).unwrap();
    }

    #[test]
    fn remote_bible_api_merges_split_verses_and_tracks_primary() {
        let dir = std::env::temp_dir().join(format!(
            "rustprojector-remote-bible-{}",
            rand::random::<u32>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("remote-test.rpdb");
        let (first_id, second_id) = {
            let db = Database::open(&path).unwrap();
            let first = insert_test_bible(
                &db,
                "Перша",
                43,
                "Від Івана",
                21,
                &[
                    (3, 16, "16a", "Так бо Бог"),
                    (3, 16, "16b", "полюбив світ"),
                    (3, 17, "17", "Ім'я Ісуса"),
                ],
            );
            let second = insert_test_bible(
                &db,
                "Друга",
                41,
                "Марка",
                16,
                &[(1, 1, "41:1:1", "Друга версія")],
            );
            set_test_primary(&db, &first.to_string());
            (first, second)
        };

        let remote_settings = rp_core::RemoteSettings {
            enabled: false,
            port: free_port(),
            access_code: "123456".into(),
        };
        let mut service = RemoteService::new(&remote_settings, &path);
        service.configure(true, remote_settings.port, "123456");
        assert!(service.is_running(), "{:?}", service.error);
        let base = format!("http://127.0.0.1:{}", service.port);

        let state: RemoteState = decode(
            ureq::get(&format!("{base}/api/state"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert_eq!(state.primary_bible_id, first_id);

        let library: RemoteLibrary = decode(
            ureq::get(&format!("{base}/api/library"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert_eq!(library.primary_bible_id, first_id);
        assert_eq!(library.bibles.len(), 2);

        let books: RemoteBibleBooks = decode(
            ureq::post(&format!("{base}/api/bible/books"))
                .set(CODE_HEADER, "123456")
                .send_string("{}")
                .unwrap(),
        );
        assert_eq!(books.version.id, first_id);
        assert_eq!(books.books.len(), 1);
        assert_eq!(books.books[0].id, 43);
        assert_eq!(books.books[0].name, "Від Івана");

        let chapter: RemoteBibleChapter = decode(
            ureq::post(&format!("{base}/api/bible/chapter"))
                .set(CODE_HEADER, "123456")
                .send_string(r#"{"book":43,"chapter":3}"#)
                .unwrap(),
        );
        assert_eq!(chapter.verses.len(), 2);
        assert_eq!(chapter.verses[0].id, "16a,16b");
        assert_eq!(chapter.verses[0].number, 16);
        assert_eq!(chapter.verses[0].text, "Так бо Бог полюбив світ");
        assert_eq!(chapter.verses[1].id, "17");
        assert_eq!(chapter.verses[1].text, "Ім'я Ісуса");

        // Switching the persisted primary version must be visible to the
        // phone immediately, and the books/chapter endpoints must follow it.
        {
            let db = Database::open(&path).unwrap();
            set_test_primary(&db, &second_id.to_string());
        }
        let state: RemoteState = decode(
            ureq::get(&format!("{base}/api/state"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert_eq!(state.primary_bible_id, second_id);

        let books: RemoteBibleBooks = decode(
            ureq::post(&format!("{base}/api/bible/books"))
                .set(CODE_HEADER, "123456")
                .send_string("{}")
                .unwrap(),
        );
        assert_eq!(books.version.id, second_id);
        assert_eq!(books.books[0].id, 41);

        let chapter: RemoteBibleChapter = decode(
            ureq::post(&format!("{base}/api/bible/chapter"))
                .set(CODE_HEADER, "123456")
                .send_string(r#"{"book":41,"chapter":1}"#)
                .unwrap(),
        );
        assert_eq!(chapter.verses[0].id, "41:1:1");
        assert_eq!(chapter.verses[0].text, "Друга версія");

        {
            let db = Database::open(&path).unwrap();
            set_test_primary(&db, "none");
        }
        let state: RemoteState = decode(
            ureq::get(&format!("{base}/api/state"))
                .set(CODE_HEADER, "123456")
                .call()
                .unwrap(),
        );
        assert_eq!(state.primary_bible_id, 0);
        match ureq::post(&format!("{base}/api/bible/books"))
            .set(CODE_HEADER, "123456")
            .send_string("{}")
        {
            Err(ureq::Error::Status(404, _)) => {}
            other => panic!("expected 404, got {other:?}"),
        }

        drop(service);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn library_contains_song_metadata() {
        let db = Database::open_in_memory().unwrap();
        let book_id = rp_core::Songbook::add(&db, "Тестовий збірник", "").unwrap();
        let mut song = rp_core::Song {
            song_id: 0,
            songbook_id: book_id.to_string(),
            number: 7,
            title: "Великий Бог".into(),
            song_text: "Куплет 1\nПерший рядок\n\nПриспів\nДругий рядок".into(),
            ..Default::default()
        };
        song.save(&db).unwrap();

        let library = load_library(&db).unwrap();
        assert_eq!(library.songs.len(), 1);
        assert_eq!(library.songs[0].title, "Великий Бог");
        assert_eq!(library.songs[0].number, 7);
        assert_eq!(library.songs[0].book, "Тестовий збірник");
        assert_eq!(library.songs[0].slides, vec!["Куплет 1", "Приспів"]);
    }

    #[test]
    fn access_code_is_normalized() {
        let mut settings = Settings::default();
        assert!(ensure_access_code(&mut settings));
        assert_eq!(settings.remote.access_code.len(), 6);
        assert!(!ensure_access_code(&mut settings));
    }
}
