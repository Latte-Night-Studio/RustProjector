//! Automatic updates from GitHub releases for RustProjector Remote.
//!
//! The phone app checks the latest GitHub release at startup.  When a newer
//! version exists the APK is downloaded into the application's private
//! storage, verified against the `.sha256` asset when the release provides
//! one, and handed to Android's package installer for confirmation.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const REPO: &str = "Latte-Night-Studio/RustProjector";
const USER_AGENT: &str = concat!("RustProjectorRemote/", env!("CARGO_PKG_VERSION"));
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Information about a release newer than the running application.
#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
    pub sha256_url: Option<String>,
}

/// A message to show as a toast after a background update task finishes.
pub struct UpdateNotice {
    pub text: String,
    pub error: bool,
}

enum UpdateEvent {
    Checked(Result<Option<UpdateInfo>, String>),
    Downloaded(Result<PathBuf, String>),
    Installed(Result<(), String>),
}

/// Background update state shared by the update banner and the connect screen.
#[derive(Default)]
pub struct UpdateState {
    pub info: Option<UpdateInfo>,
    pub error: Option<String>,
    pub checking: bool,
    pub downloading: bool,
    pub installing: bool,
    pub ready: Option<PathBuf>,
    /// When the download finished.  The install button stays disabled for a
    /// moment so that the tap which started the download cannot also trigger
    /// the installation.
    pub ready_at: Option<Instant>,
    /// True after at least one check has finished (successfully or not).
    pub checked: bool,
    /// True when the user hid the update banner.
    pub dismissed: bool,
    /// True when the running check was started automatically at startup.
    silent: bool,
    /// True when the user explicitly asked for a check and wants a toast.
    manual: bool,
    receiver: Option<Receiver<UpdateEvent>>,
}

impl UpdateState {
    /// Start the automatic startup check.  Does nothing if a task is running.
    pub fn check_at_startup(&mut self) {
        self.start_check(true);
    }

    /// Check for updates from a user action.
    pub fn check_now(&mut self) {
        self.start_check(false);
    }

    fn start_check(&mut self, silent: bool) {
        if self.checking || self.downloading || self.installing {
            return;
        }
        self.checking = true;
        self.error = None;
        self.dismissed = false;
        self.silent = silent;
        self.manual = !silent;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(UpdateEvent::Checked(check_for_update()));
        });
    }

    /// Download the release APK and verify its checksum when available.
    pub fn download(&mut self) {
        let Some(info) = self.info.clone() else {
            return;
        };
        if self.checking || self.downloading || self.installing {
            return;
        }
        self.downloading = true;
        self.error = None;
        self.ready = None;
        self.ready_at = None;
        self.dismissed = false;
        self.silent = false;
        self.manual = false;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(UpdateEvent::Downloaded(download_and_stage(
                &info,
                &updates_dir(),
            )));
        });
    }

    /// Hand the downloaded APK to the system installer.
    pub fn install(&mut self) {
        let Some(path) = self.ready.clone() else {
            return;
        };
        if self.checking || self.downloading || self.installing {
            return;
        }
        self.installing = true;
        self.error = None;
        self.dismissed = false;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(UpdateEvent::Installed(install_update_apk(&path)));
        });
    }

    /// Handle messages from the background worker.
    pub fn poll(&mut self) -> Vec<UpdateNotice> {
        let mut notices = Vec::new();
        let Some(receiver) = self.receiver.as_ref() else {
            return notices;
        };
        let message = match receiver.try_recv() {
            Ok(message) => Some(message),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                let was_silent = self.silent;
                self.checking = false;
                self.downloading = false;
                self.installing = false;
                self.manual = false;
                if !was_silent {
                    let message = "Фонове завдання оновлення несподівано завершилося.".to_string();
                    self.error = Some(message.clone());
                    notices.push(UpdateNotice {
                        text: message,
                        error: true,
                    });
                }
                return notices;
            }
        };
        let Some(message) = message else {
            return notices;
        };
        self.receiver = None;
        match message {
            UpdateEvent::Checked(result) => {
                let notify = self.manual;
                let silent = self.silent;
                self.checking = false;
                self.manual = false;
                self.checked = true;
                match result {
                    Ok(info) => {
                        let changed = match (&self.info, &info) {
                            (Some(previous), Some(next)) => previous.version != next.version,
                            _ => info.is_some(),
                        };
                        if changed {
                            self.ready = None;
                            self.ready_at = None;
                        }
                        let available = info.as_ref().map(|info| info.version.clone());
                        self.info = info;
                        self.error = None;
                        if notify {
                            let text = match available {
                                Some(version) => {
                                    format!("Доступне оновлення RustProjector Remote {version}")
                                }
                                None => "У вас остання версія RustProjector Remote".to_string(),
                            };
                            notices.push(UpdateNotice { text, error: false });
                        }
                    }
                    Err(error) => {
                        if !silent {
                            self.error = Some(error.clone());
                            if notify {
                                notices.push(UpdateNotice {
                                    text: error,
                                    error: true,
                                });
                            }
                        }
                    }
                }
            }
            UpdateEvent::Downloaded(result) => {
                self.downloading = false;
                match result {
                    Ok(path) => {
                        self.ready = Some(path);
                        self.ready_at = Some(Instant::now());
                        self.error = None;
                    }
                    Err(error) => {
                        self.error = Some(error.clone());
                        notices.push(UpdateNotice {
                            text: error,
                            error: true,
                        });
                    }
                }
            }
            UpdateEvent::Installed(result) => {
                self.installing = false;
                match result {
                    Ok(()) => notices.push(UpdateNotice {
                        text: "Відкрито системне встановлення оновлення. Підтвердьте його у вікні Android."
                            .to_string(),
                        error: false,
                    }),
                    Err(error) => {
                        self.error = Some(error.clone());
                        notices.push(UpdateNotice {
                            text: error,
                            error: true,
                        });
                    }
                }
            }
        }
        notices
    }

    /// True once a downloaded update has been available long enough for a
    /// deliberate tap.
    pub fn can_install(&self) -> bool {
        self.ready.is_some()
            && self
                .ready_at
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(600))
    }

    /// True when the update banner should be drawn.
    pub fn is_visible(&self) -> bool {
        !self.dismissed
            && (self.info.is_some()
                || self.error.is_some()
                || self.downloading
                || self.installing
                || self.ready.is_some()
                || (self.checking && !self.silent))
    }

    /// True while the UI needs to keep polling the background worker.
    pub fn needs_repaint(&self) -> bool {
        self.checking
            || self.downloading
            || self.installing
            || (self.ready.is_some() && !self.can_install())
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(30))
        .build()
}

fn http_text(url: &str) -> Result<String, String> {
    let response = agent()
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Не вдалося зв'язатися з GitHub: {error}"))?;
    response
        .into_string()
        .map_err(|error| format!("Не вдалося прочитати відповідь GitHub: {error}"))
}

fn http_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|error| format!("Не вдалося завантажити файл: {error}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Не вдалося прочитати файл: {error}"))?;
    Ok(bytes)
}

/// Query the latest GitHub release and return it when it is newer than us.
fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = http_text(&url)?;
    parse_release(&body, CURRENT_VERSION)
}

/// Parse a GitHub release response and select the Android update APK.
fn parse_release(body: &str, current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let release: serde_json::Value = serde_json::from_str(body)
        .map_err(|error| format!("Некоректна відповідь GitHub: {error}"))?;

    let tag = release["tag_name"]
        .as_str()
        .ok_or_else(|| "У відповіді GitHub немає тегу релізу.".to_string())?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if !is_newer(&version, current_version) {
        return Ok(None);
    }

    let assets = release["assets"]
        .as_array()
        .ok_or_else(|| "У відповіді GitHub немає списку файлів.".to_string())?;

    let apk = assets
        .iter()
        .find(|asset| {
            let name = asset["name"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase();
            name.ends_with(".apk") && (name.contains("remote") || name.contains("android"))
        })
        .or_else(|| {
            assets.iter().find(|asset| {
                asset["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .ends_with(".apk")
            })
        })
        .ok_or_else(|| "У релізі немає APK для Android.".to_string())?;

    let asset_name = apk["name"].as_str().unwrap_or_default().to_string();
    let download_url = apk["browser_download_url"]
        .as_str()
        .ok_or_else(|| "Не вдалося отримати посилання на APK оновлення.".to_string())?
        .to_string();
    let sha256_name = format!("{asset_name}.sha256");
    let sha256_url = assets.iter().find_map(|asset| {
        (asset["name"].as_str() == Some(sha256_name.as_str()))
            .then(|| asset["browser_download_url"].as_str().map(str::to_string))
            .flatten()
    });

    Ok(Some(UpdateInfo {
        version,
        download_url,
        sha256_url,
    }))
}

fn updates_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        if let Some(mut dir) = crate::android_data_dir() {
            dir.push("updates");
            return dir;
        }
    }
    let mut dir = std::env::temp_dir();
    dir.push("RustProjectorRemote");
    dir.push("updates");
    dir
}

fn download_and_stage(info: &UpdateInfo, directory: &Path) -> Result<PathBuf, String> {
    let bytes = http_bytes(&info.download_url)?;

    if let Some(checksum_url) = &info.sha256_url {
        let checksum_text = http_text(checksum_url)?;
        let expected = checksum_text
            .split_whitespace()
            .next()
            .ok_or_else(|| "Файл контрольної суми порожній.".to_string())?;
        let actual = hex_sha256(&bytes);
        if !expected.eq_ignore_ascii_case(&actual) {
            return Err(format!(
                "Контрольна сума оновлення не збігається (очікувано {expected}, отримано {actual})."
            ));
        }
    }

    if !bytes.starts_with(b"PK") {
        return Err("Завантажений файл не є APK-архівом.".to_string());
    }

    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Не вдалося створити теку оновлення: {error}"))?;
    let filename = format!("RustProjectorRemote-v{}.apk", info.version);
    let target = directory.join(filename);
    let temporary = directory.join(format!("RustProjectorRemote-v{}.apk.part", info.version));
    std::fs::write(&temporary, &bytes)
        .map_err(|error| format!("Не вдалося зберегти оновлення: {error}"))?;
    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    if let Err(error) = std::fs::rename(&temporary, &target) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("Не вдалося зберегти оновлення: {error}"));
    }
    Ok(target)
}

fn install_update_apk(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::android_install_update(path)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = path;
        Err("Автоматичне встановлення оновлень доступне лише на Android.".to_string())
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Compare numeric version components: `0.10.0` is newer than `0.9.9`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let candidate = version_parts(candidate);
    let current = version_parts(current);
    let length = candidate.len().max(current.len());
    for index in 0..length {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim_start_matches(['v', 'V'])
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.10.6", "0.10.5"));
        assert!(is_newer("0.11.0", "0.10.99"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.10.6", "0.10.6"));
        assert!(!is_newer("0.10.5", "0.10.6"));
    }

    #[test]
    fn formats_sha256() {
        assert_eq!(
            hex_sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_newer_android_release() {
        let body = r#"{
            "tag_name": "v0.10.7",
            "html_url": "https://example.test/release",
            "body": "Нотатки до випуску",
            "assets": [
                {
                    "name": "RustProjector-v0.10.7-windows-x64.zip",
                    "browser_download_url": "https://example.test/app.zip"
                },
                {
                    "name": "RustProjectorRemote-v0.10.7-android.apk",
                    "browser_download_url": "https://example.test/remote.apk"
                },
                {
                    "name": "RustProjectorRemote-v0.10.7-android.apk.sha256",
                    "browser_download_url": "https://example.test/remote.apk.sha256"
                }
            ]
        }"#;
        let info = parse_release(body, "0.10.6").unwrap().unwrap();
        assert_eq!(info.version, "0.10.7");
        assert_eq!(info.download_url, "https://example.test/remote.apk");
        assert_eq!(
            info.sha256_url.as_deref(),
            Some("https://example.test/remote.apk.sha256")
        );
    }

    #[test]
    fn skips_current_release() {
        let body = r#"{
            "tag_name": "v0.10.6",
            "html_url": "https://example.test/release",
            "body": "",
            "assets": [
                {
                    "name": "RustProjectorRemote-v0.10.6-android.apk",
                    "browser_download_url": "https://example.test/remote.apk"
                }
            ]
        }"#;
        assert!(parse_release(body, "0.10.6").unwrap().is_none());
    }

    #[test]
    fn install_needs_downloaded_apk() {
        let mut state = UpdateState::default();
        state.install();
        assert!(!state.installing);
        state.ready = Some(PathBuf::from("remote.apk"));
        assert!(!state.can_install());
        state.ready_at = Some(Instant::now() - Duration::from_secs(1));
        assert!(state.can_install());
    }

    #[test]
    fn downloads_and_verifies_apk() {
        use std::io::Write;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let directory =
            std::env::temp_dir().join(format!("rp-remote-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let apk = b"PK\x03\x04test-apk".to_vec();
        let checksum = format!(
            "{}  RustProjectorRemote-v0.10.7-android.apk\n",
            hex_sha256(&apk)
        );
        let served_apk = apk.clone();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 1024];
                let count = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..count]);
                let body: &[u8] = if request.starts_with("GET /app.apk ") {
                    &served_apk
                } else {
                    checksum.as_bytes()
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(header.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let info = UpdateInfo {
            version: "0.10.7".to_string(),
            download_url: format!("http://{address}/app.apk"),
            sha256_url: Some(format!("http://{address}/app.apk.sha256")),
        };
        let path = download_and_stage(&info, &directory).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), apk);
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&directory);
    }
}
