//! Network client, LAN discovery and saved connection settings for the
//! RustProjector Remote phone application.

use eframe::egui;
use rp_remote_proto::{
    RemoteBibleBooks, RemoteBibleChapter, RemoteChapterRequest, RemoteCommand, RemoteDiscovery,
    RemoteLibrary, RemoteReply, RemoteState, APP_NAME, CODE_HEADER, DISCOVERY_PORT,
    DISCOVERY_REQUEST,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Offline(String),
}

impl ConnectionStatus {
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected)
    }

    pub fn is_connecting(&self) -> bool {
        matches!(self, Self::Connecting)
    }
}

#[derive(Clone, Debug)]
pub enum ClientEvent {
    Status(ConnectionStatus),
    State(RemoteState),
    Library(RemoteLibrary),
    Books(RemoteBibleBooks),
    Chapter(RemoteBibleChapter),
    ChapterFailed {
        book: i32,
        chapter: i32,
        message: String,
    },
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredServer {
    pub host: String,
    pub port: u16,
    pub version: String,
}

impl DiscoveredServer {
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

enum Request {
    Command(RemoteCommand),
    RefreshLibrary,
    Books,
    Chapter { book: i32, chapter: i32 },
}

pub struct RemoteClient {
    tx: Option<Sender<Request>>,
    rx: Receiver<ClientEvent>,
    stop: Option<Arc<AtomicBool>>,
    pub status: ConnectionStatus,
}

impl Default for RemoteClient {
    fn default() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            tx: None,
            rx,
            stop: None,
            status: ConnectionStatus::Offline("Не підключено".into()),
        }
    }
}

impl RemoteClient {
    pub fn connect(&mut self, host: String, port: u16, code: String, ctx: egui::Context) {
        self.disconnect();
        let (tx, rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.tx = Some(tx);
        self.rx = event_rx;
        self.stop = Some(stop.clone());
        self.status = ConnectionStatus::Connecting;

        let host = host.trim().to_string();
        let code = code.trim().to_string();
        std::thread::Builder::new()
            .name("rustprojector-remote-client".into())
            .spawn(move || {
                session_loop(host, port, code, rx, event_tx, ctx, stop);
            })
            .ok();
    }

    pub fn disconnect(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.tx = None;
        self.status = ConnectionStatus::Offline("Не підключено".into());
    }

    pub fn send(&mut self, command: RemoteCommand) -> bool {
        if let Some(tx) = &self.tx {
            tx.send(Request::Command(command)).is_ok()
        } else {
            false
        }
    }

    pub fn refresh_library(&mut self) -> bool {
        if let Some(tx) = &self.tx {
            tx.send(Request::RefreshLibrary).is_ok()
        } else {
            false
        }
    }

    pub fn request_books(&mut self) -> bool {
        if let Some(tx) = &self.tx {
            tx.send(Request::Books).is_ok()
        } else {
            false
        }
    }

    pub fn request_chapter(&mut self, book: i32, chapter: i32) -> bool {
        if let Some(tx) = &self.tx {
            tx.send(Request::Chapter { book, chapter }).is_ok()
        } else {
            false
        }
    }

    /// Drain event messages produced by the background thread.
    pub fn poll(&mut self) -> Vec<ClientEvent> {
        let mut events = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(event) => {
                    if let ClientEvent::Status(status) = &event {
                        self.status = status.clone();
                    }
                    events.push(event);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        events
    }
}

fn session_loop(
    host: String,
    port: u16,
    code: String,
    rx: Receiver<Request>,
    events: Sender<ClientEvent>,
    ctx: egui::Context,
    stop: Arc<AtomicBool>,
) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(Duration::from_secs(5))
        .timeout_write(Duration::from_secs(3))
        .build();
    let base = format!("http://{host}:{port}");
    let mut connected = false;
    let mut last_status: Option<ConnectionStatus> = None;
    let mut last_state: Option<RemoteState> = None;
    let mut next_poll = Instant::now();

    let send = |event: ClientEvent| {
        let _ = events.send(event);
        ctx.request_repaint();
    };

    let set_status = |status: ConnectionStatus, last: &mut Option<ConnectionStatus>| {
        if last.as_ref() != Some(&status) {
            *last = Some(status.clone());
            send(ClientEvent::Status(status));
        }
    };

    while !stop.load(Ordering::Relaxed) {
        let wait = if connected {
            Duration::from_millis(500)
        } else {
            Duration::from_millis(900)
        };
        let until_poll = next_poll.saturating_duration_since(Instant::now());
        let timeout = wait.min(until_poll.max(Duration::from_millis(40)));

        match rx.recv_timeout(timeout) {
            Ok(Request::Command(command)) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                match post_json::<RemoteReply, _>(
                    &agent,
                    &format!("{base}/api/command"),
                    &code,
                    &command,
                ) {
                    Ok(reply) if !reply.ok => {
                        send(ClientEvent::Error(if reply.error.trim().is_empty() {
                            "Команду не виконано.".to_string()
                        } else {
                            reply.error
                        }));
                    }
                    Ok(_) => {
                        next_poll = Instant::now();
                    }
                    Err(error) => {
                        if error.is_auth() {
                            set_status(
                                ConnectionStatus::Offline(error.to_string()),
                                &mut last_status,
                            );
                            break;
                        }
                        if error.is_network() {
                            connected = false;
                            set_status(
                                ConnectionStatus::Offline(error.to_string()),
                                &mut last_status,
                            );
                        } else {
                            send(ClientEvent::Error(error.to_string()));
                        }
                        next_poll = Instant::now() + Duration::from_millis(900);
                    }
                }
            }
            Ok(Request::RefreshLibrary) => {
                match get_json::<RemoteLibrary>(&agent, &format!("{base}/api/library"), &code) {
                    Ok(library) => send(ClientEvent::Library(library)),
                    Err(error) => send(ClientEvent::Error(error.to_string())),
                }
            }
            Ok(Request::Books) => match post_json::<RemoteBibleBooks, _>(
                &agent,
                &format!("{base}/api/bible/books"),
                &code,
                &serde_json::json!({}),
            ) {
                Ok(books) => send(ClientEvent::Books(books)),
                Err(error) => send(ClientEvent::Error(error.to_string())),
            },
            Ok(Request::Chapter { book, chapter }) => {
                match post_json::<RemoteBibleChapter, _>(
                    &agent,
                    &format!("{base}/api/bible/chapter"),
                    &code,
                    &RemoteChapterRequest { book, chapter },
                ) {
                    Ok(chapter) => send(ClientEvent::Chapter(chapter)),
                    Err(error) => {
                        let auth = error.is_auth();
                        send(ClientEvent::ChapterFailed {
                            book,
                            chapter,
                            message: error.to_string(),
                        });
                        if auth {
                            set_status(
                                ConnectionStatus::Offline(error.to_string()),
                                &mut last_status,
                            );
                            break;
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if stop.load(Ordering::Relaxed) {
            break;
        }
        let now = Instant::now();
        if now < next_poll {
            continue;
        }
        match get_json::<RemoteState>(&agent, &format!("{base}/api/state"), &code) {
            Ok(state) => {
                if !connected {
                    connected = true;
                    last_state = None;
                    set_status(ConnectionStatus::Connected, &mut last_status);
                    if let Ok(library) =
                        get_json::<RemoteLibrary>(&agent, &format!("{base}/api/library"), &code)
                    {
                        send(ClientEvent::Library(library));
                    }
                    if let Ok(books) = post_json::<RemoteBibleBooks, _>(
                        &agent,
                        &format!("{base}/api/bible/books"),
                        &code,
                        &serde_json::json!({}),
                    ) {
                        send(ClientEvent::Books(books));
                    }
                }
                if last_state.as_ref() != Some(&state) {
                    last_state = Some(state.clone());
                    send(ClientEvent::State(state));
                }
                next_poll = now + Duration::from_millis(500);
            }
            Err(error) => {
                if error.is_auth() {
                    set_status(
                        ConnectionStatus::Offline(error.to_string()),
                        &mut last_status,
                    );
                    break;
                }
                if connected || last_status.is_none() {
                    connected = false;
                    set_status(
                        ConnectionStatus::Offline(error.to_string()),
                        &mut last_status,
                    );
                }
                next_poll = now + Duration::from_millis(900);
            }
        }
    }
}

#[derive(Debug)]
enum HttpError {
    Status(u16, String),
    Network,
    Decode(String),
}

impl HttpError {
    fn is_auth(&self) -> bool {
        matches!(self, Self::Status(401 | 429, _))
    }

    fn is_network(&self) -> bool {
        matches!(self, Self::Network)
    }
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(401, _) => write!(
                formatter,
                "Невірний код доступу. Перевірте код на комп'ютері."
            ),
            Self::Status(429, message) => write!(formatter, "{message}"),
            Self::Status(_, message) => write!(formatter, "{message}"),
            Self::Network => write!(
                formatter,
                "Немає зв'язку з комп'ютером. Перевірте Wi-Fi та адресу."
            ),
            Self::Decode(message) => write!(formatter, "Помилка відповіді: {message}"),
        }
    }
}

fn get_json<T: DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    code: &str,
) -> Result<T, HttpError> {
    match agent.get(url).set(CODE_HEADER, code).call() {
        Ok(response) => decode_response(response),
        Err(ureq::Error::Status(status, response)) => {
            Err(HttpError::Status(status, response_error(status, response)))
        }
        Err(ureq::Error::Transport(_)) => Err(HttpError::Network),
    }
}

fn post_json<T: DeserializeOwned, B: Serialize>(
    agent: &ureq::Agent,
    url: &str,
    code: &str,
    body: &B,
) -> Result<T, HttpError> {
    let body = serde_json::to_string(body).map_err(|error| HttpError::Decode(error.to_string()))?;
    match agent
        .post(url)
        .set(CODE_HEADER, code)
        .set("Content-Type", "application/json")
        .send_string(&body)
    {
        Ok(response) => decode_response(response),
        Err(ureq::Error::Status(status, response)) => {
            Err(HttpError::Status(status, response_error(status, response)))
        }
        Err(ureq::Error::Transport(_)) => Err(HttpError::Network),
    }
}

fn decode_response<T: DeserializeOwned>(response: ureq::Response) -> Result<T, HttpError> {
    let text = response
        .into_string()
        .map_err(|error| HttpError::Decode(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| HttpError::Decode(error.to_string()))
}

fn response_error(status: u16, response: ureq::Response) -> String {
    let body = response.into_string().unwrap_or_default();
    if let Ok(reply) = serde_json::from_str::<RemoteReply>(&body) {
        if !reply.error.trim().is_empty() {
            return reply.error;
        }
    }
    format!("Сервер повернув HTTP {status}.")
}

/// Broadcast a discovery probe and collect replies for about two seconds.
pub fn discover_servers(ctx: egui::Context) -> Receiver<Vec<DiscoveredServer>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("rustprojector-discovery-client".into())
        .spawn(move || {
            let mut servers = Vec::new();
            if let Ok(socket) = UdpSocket::bind(("0.0.0.0", 0)) {
                let _ = socket.set_broadcast(true);
                let _ = socket.set_read_timeout(Some(Duration::from_millis(150)));
                let message = DISCOVERY_REQUEST.as_bytes();
                let mut probes = vec![Ipv4Addr::BROADCAST];
                if let Some(local) = local_ipv4() {
                    let octets = local.octets();
                    probes.push(Ipv4Addr::new(octets[0], octets[1], octets[2], 255));
                }
                let deadline = Instant::now() + Duration::from_millis(2000);
                let mut next_probe = Instant::now();
                while Instant::now() < deadline {
                    if Instant::now() >= next_probe {
                        for probe in &probes {
                            let _ = socket.send_to(message, (*probe, DISCOVERY_PORT));
                        }
                        next_probe = Instant::now() + Duration::from_millis(450);
                    }
                    let mut buffer = [0u8; 1024];
                    match socket.recv_from(&mut buffer) {
                        Ok((length, source)) => {
                            if let Ok(info) =
                                serde_json::from_slice::<RemoteDiscovery>(&buffer[..length])
                            {
                                if info.app == APP_NAME && info.port >= 1024 {
                                    let host = source.ip().to_string();
                                    if !servers.iter().any(|server: &DiscoveredServer| {
                                        server.host == host && server.port == info.port
                                    }) {
                                        servers.push(DiscoveredServer {
                                            host,
                                            port: info.port,
                                            version: info.version,
                                        });
                                    }
                                }
                            }
                        }
                        Err(error)
                            if error.kind() == ErrorKind::WouldBlock
                                || error.kind() == ErrorKind::TimedOut => {}
                        Err(_) => break,
                    }
                }
            }
            servers.sort_by_key(|server| server.address());
            let _ = tx.send(servers);
            ctx.request_repaint();
        })
        .ok();
    rx
}

fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("8.8.8.8", 80)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedConnection {
    pub host: String,
    pub port: u16,
    pub code: String,
}

impl SavedConnection {
    pub fn is_complete(&self) -> bool {
        !self.host.trim().is_empty()
            && self.port >= 1024
            && self.code.len() == 6
            && self.code.chars().all(|c| c.is_ascii_digit())
    }
}

pub fn load_saved_connection() -> Option<SavedConnection> {
    let path = settings_path()?;
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save_connection(connection: &SavedConnection) {
    let Some(path) = settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(data) = serde_json::to_string_pretty(connection) {
        let _ = std::fs::write(path, data);
    }
}

fn settings_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        crate::android_data_dir().map(|dir| dir.join("connection.json"))
    }
    #[cfg(target_os = "ios")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("RustProjectorRemote")
                .join("connection.json")
        })
    }
    #[cfg(all(not(target_os = "android"), not(target_os = "ios")))]
    {
        dirs::config_dir().map(|dir| dir.join("RustProjectorRemote").join("connection.json"))
    }
}
