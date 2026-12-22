//! Importing PowerPoint and HTML presentations into a slideshow.
//!
//! RustProjector slideshows store rendered slide images. This keeps projection
//! reliable and makes saved schedules portable. PowerPoint is rendered through
//! its automation interface, and HTML pages are captured by the Edge/Chromium
//! headless renderer that ships with Windows.

use crate::icons::{self, Icon};
use rp_core::slideshow::{make_slide_item, SlideShowItem};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff"];
const PPTX_EXTENSIONS: &[&str] = &["pptx", "pptm", "ppsx", "ppsm"];
const HTML_EXTENSIONS: &[&str] = &["html", "htm"];

/// The type of file selected for a slideshow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationKind {
    Image,
    PowerPoint,
    Html,
}

impl PresentationKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Зображення",
            Self::PowerPoint => "PowerPoint",
            Self::Html => "HTML",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Image => icons::PHOTO,
            Self::PowerPoint => icons::PAGE,
            Self::Html => icons::GLOBE,
        }
    }
}

pub fn kind_for_path(path: impl AsRef<Path>) -> Option<PresentationKind> {
    let extension = path
        .as_ref()
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        Some(PresentationKind::Image)
    } else if PPTX_EXTENSIONS.contains(&extension.as_str()) {
        Some(PresentationKind::PowerPoint)
    } else if HTML_EXTENSIONS.contains(&extension.as_str()) {
        Some(PresentationKind::Html)
    } else {
        None
    }
}

/// Open the native file picker for all supported presentation sources.
pub fn pick_files() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title("Додати слайди")
        .add_filter(
            "Презентації та зображення",
            &[
                "jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "pptx", "pptm", "ppsx",
                "ppsm", "html", "htm",
            ],
        )
        .add_filter("Зображення", IMAGE_EXTENSIONS)
        .add_filter("PowerPoint", PPTX_EXTENSIONS)
        .add_filter("HTML-сторінки", HTML_EXTENSIONS)
        .add_filter("Усі файли", &["*"])
        .pick_files()
        .map(|paths| {
            paths
                .into_iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Convert a list of source files into database-ready slideshow items.
pub fn import_files(paths: &[String], start_order: i32) -> Result<Vec<SlideShowItem>, String> {
    let mut items = Vec::new();
    let mut order = start_order;
    for path in paths {
        let path = Path::new(path);
        let kind = kind_for_path(path)
            .ok_or_else(|| format!("Непідтримуваний формат файлу: {}", path.display()))?;
        let mut imported = match kind {
            PresentationKind::Image => {
                vec![make_slide_item(&path.to_string_lossy(), order)
                    .map_err(|err| format!("{}: {err}", path.display()))?]
            }
            PresentationKind::PowerPoint => import_powerpoint(path, order)?,
            PresentationKind::Html => import_html(path, order)?,
        };
        order += imported.len() as i32;
        items.append(&mut imported);
    }
    Ok(items)
}

/// Create a slideshow item from a rendered image and drop the temporary file
/// reference: the JPEG copies are stored in the database and are enough for
/// projection and schedules.
fn rendered_item(
    image_path: &Path,
    display_name: String,
    order: i32,
) -> Result<SlideShowItem, String> {
    let mut item = make_slide_item(&image_path.to_string_lossy(), order)
        .map_err(|err| format!("{}: {err}", image_path.display()))?;
    item.name = display_name;
    item.path.clear();
    Ok(item)
}

fn display_stem(path: &Path) -> String {
    path.file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

fn import_powerpoint(path: &Path, start_order: i32) -> Result<Vec<SlideShowItem>, String> {
    let temp = TempDir::new("pptx")?;
    run_powerpoint_export(path, temp.path())?;

    let mut images = std::fs::read_dir(temp.path())
        .map_err(|err| format!("Не вдалося прочитати результат PowerPoint: {err}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .and_then(|value| value.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .collect::<Vec<_>>();
    if images.is_empty() {
        return Err(
            "PowerPoint не створив жодного слайда. Перевірте, чи файл не пошкоджений.".into(),
        );
    }
    images.sort_by_key(|path| natural_key(path));
    let stem = display_stem(path);
    let count = images.len();
    let mut items = Vec::with_capacity(count);
    for (index, image) in images.iter().enumerate() {
        items.push(rendered_item(
            image,
            format!("{stem} — слайд {}", index + 1),
            start_order + index as i32,
        )?);
    }
    Ok(items)
}

fn import_html(path: &Path, start_order: i32) -> Result<Vec<SlideShowItem>, String> {
    let temp = TempDir::new("html")?;
    let profile = TempDir::new("html-profile")?;
    let hint = html_slide_hint(path);
    let mut captured = Vec::new();

    let first = temp.path().join("slide-1.png");
    capture_html(path, &first, None, profile.path())?;
    captured.push(first);

    // Reveal.js and similar decks use the `#/N` hash for navigation. Reveal's
    // numbering is zero-based by default (`#/1` is the second slide), but it
    // can also be configured as one-based. Try every index and drop repeated
    // captures, so both variants work without knowing the deck's config.
    if hint > 1 {
        for number in 1..=hint + 1 {
            let screenshot = temp.path().join(format!("slide-{}.png", number + 1));
            match capture_html(path, &screenshot, Some(number), profile.path()) {
                Ok(()) if screenshot.is_file() => {
                    if images_are_similar(captured.last().unwrap(), &screenshot) {
                        let _ = std::fs::remove_file(&screenshot);
                        // `#/1` may repeat the first slide when the deck is
                        // one-based. Give the next index a chance before
                        // deciding that the deck has ended.
                        if number == 1 {
                            continue;
                        }
                        break;
                    }
                    captured.push(screenshot);
                }
                Ok(()) => break,
                Err(_) => break,
            }
        }
    }

    if !captured.first().is_some_and(|path| path.is_file()) {
        return Err(format!(
            "Не вдалося відтворити HTML-сторінку: {}",
            path.display()
        ));
    }
    let stem = display_stem(path);
    let multiple = captured.len() > 1;
    let mut items = Vec::with_capacity(captured.len());
    for (index, screenshot) in captured.iter().enumerate() {
        let name = if multiple {
            format!("{stem} — {}", index + 1)
        } else {
            stem.clone()
        };
        items.push(rendered_item(screenshot, name, start_order + index as i32)?);
    }
    Ok(items)
}

fn html_slide_hint(path: &Path) -> usize {
    let Ok(bytes) = std::fs::read(path) else {
        return 1;
    };
    if bytes.len() > 8 * 1024 * 1024 {
        return 1;
    }
    let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    let sections = text.match_indices("<section").count();
    let looks_like_reveal = text.contains("reveal.initialize")
        || text.contains("class=\"reveal")
        || text.contains("class='reveal")
        || text.contains("data-reveal");
    if sections > 1 || (looks_like_reveal && sections > 0) {
        sections.clamp(1, 60)
    } else {
        1
    }
}

fn images_are_similar(first: &Path, second: &Path) -> bool {
    let Ok(first) = image::open(first) else {
        return false;
    };
    let Ok(second) = image::open(second) else {
        return false;
    };
    let first = first.thumbnail_exact(96, 54).to_rgb8();
    let second = second.thumbnail_exact(96, 54).to_rgb8();
    if first.dimensions() != second.dimensions() {
        return false;
    }
    let mut total = 0u64;
    let mut compared = 0u64;
    for (left, right) in first.pixels().zip(second.pixels()) {
        for channel in 0..3 {
            total += left[channel].abs_diff(right[channel]) as u64;
            compared += 1;
        }
    }
    // A mean difference of 0.02/255 still tolerates minor renderer noise but
    // reliably separates slides that differ only by a line of small text.
    compared > 0 && total as f64 / compared as f64 <= 0.02
}

fn run_powerpoint_export(input: &Path, output_dir: &Path) -> Result<(), String> {
    // Do not canonicalize: Windows canonical paths start with `\\?\`, which
    // the PowerPoint automation interface rejects as a security problem.
    if !input.is_file() {
        return Err(format!("Не вдалося відкрити {}", input.display()));
    }
    if !output_dir.is_dir() {
        return Err("Не вдалося створити тимчасову папку".into());
    }
    let input = input.to_path_buf();
    let output = output_dir.to_path_buf();

    // `Presentation.Export` writes one PNG per slide and keeps the original
    // PowerPoint layout, fonts and images. The script is passed as UTF-16LE
    // base64 so Cyrillic paths never go through the command-line encoding.
    let script = r#"
$ErrorActionPreference = 'Stop'
$inputPath = $env:RUSTPROJECTOR_PPTX_INPUT
$outputDir = $env:RUSTPROJECTOR_PPTX_OUTPUT
$ppt = $null
$pres = $null
try {
    $ppt = New-Object -ComObject PowerPoint.Application
    try { $ppt.Visible = 0 } catch {}
    try { $ppt.DisplayAlerts = 1 } catch {}
    try { $ppt.AutomationSecurity = 3 } catch {}
    $pres = $ppt.Presentations.Open($inputPath, $true, $false, $false)
    $slideWidth = [double]$pres.PageSetup.SlideWidth
    $slideHeight = [double]$pres.PageSetup.SlideHeight
    $longest = [Math]::Max($slideWidth, $slideHeight)
    if ($longest -le 0) { $longest = 960 }
    $scale = 1920.0 / $longest
    $width = [int][Math]::Round($slideWidth * $scale)
    $height = [int][Math]::Round($slideHeight * $scale)
    $pres.Export($outputDir + '\', 'PNG', $width, $height)
}
finally {
    if ($null -ne $pres) { try { $pres.Close() } catch {} }
    if ($null -ne $ppt) { try { $ppt.Quit() } catch {} }
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
}
"#;
    let encoded = encode_powershell(script);
    let mut command = Command::new("powershell.exe");
    command
        .arg("-NoLogo")
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-EncodedCommand")
        .arg(encoded)
        .env("RUSTPROJECTOR_PPTX_INPUT", &input)
        .env("RUSTPROJECTOR_PPTX_OUTPUT", &output)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);

    let output = run_with_timeout(command, Duration::from_secs(90)).map_err(|err| {
        format!(
            "Не вдалося конвертувати PowerPoint. Переконайтеся, що Microsoft PowerPoint \
             установлено та файл не відкритий у режимі захисту. {err}"
        )
    })?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        let details = details.trim();
        return Err(if details.is_empty() {
            "PowerPoint завершив роботу з помилкою.".into()
        } else {
            format!("PowerPoint: {details}")
        });
    }
    Ok(())
}

fn capture_html(
    input: &Path,
    screenshot: &Path,
    slide: Option<usize>,
    profile: &Path,
) -> Result<(), String> {
    if !input.is_file() {
        return Err(format!("Не вдалося відкрити {}", input.display()));
    }
    let browser = find_browser().ok_or_else(|| {
        "Не знайдено Microsoft Edge або Google Chrome для відтворення HTML.".to_string()
    })?;
    let mut url = file_url(input);
    if let Some(number) = slide {
        url.push_str(&format!("#/{number}"));
    }
    let mut command = Command::new(browser);
    command
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--hide-scrollbars")
        .arg("--no-first-run")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        .arg("--allow-file-access-from-files")
        .arg("--force-device-scale-factor=1")
        .arg("--window-size=1920,1080")
        .arg("--virtual-time-budget=3500")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--screenshot={}", screenshot.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let output = run_with_timeout(command, Duration::from_secs(45))
        .map_err(|err| format!("Не вдалося запустити браузер для HTML: {err}"))?;
    if !screenshot.is_file() {
        let details = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Браузер не створив зображення сторінки. {}",
            details.trim()
        ));
    }
    Ok(())
}

fn find_browser() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for variable in [
        "PROGRAMFILES(X86)",
        "PROGRAMFILES",
        "PROGRAMW6432",
        "LOCALAPPDATA",
    ] {
        if let Ok(root) = std::env::var(variable) {
            let root = PathBuf::from(root);
            candidates.push(
                root.join("Microsoft")
                    .join("Edge")
                    .join("Application")
                    .join("msedge.exe"),
            );
            candidates.push(
                root.join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe"),
            );
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file:///");
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'_' | b'-' | b'~' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

fn encode_powershell(script: &str) -> String {
    use base64::Engine;
    let utf16 = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect::<Vec<_>>();
    base64::engine::general_purpose::STANDARD.encode(utf16)
}

fn natural_key(path: &Path) -> (String, u64) {
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let digits = stem
        .chars()
        .rev()
        .take_while(|character| character.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>();
    let prefix = stem
        .trim_end_matches(|character: char| character.is_ascii_digit())
        .to_string();
    (prefix.to_lowercase(), digits.parse().unwrap_or(0))
}

fn run_with_timeout(
    mut command: Command,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    let mut child = command
        .spawn()
        .map_err(|err| format!("не вдалося запустити процес: {err}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return child
                    .wait_with_output()
                    .map_err(|err| format!("не вдалося прочитати результат: {err}"));
            }
            Ok(None) if start.elapsed() >= timeout => {
                kill_child(&mut child);
                let _ = child.wait();
                return Err("перевищено час очікування".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(err) => {
                kill_child(&mut child);
                return Err(format!("помилка очікування процесу: {err}"));
            }
        }
    }
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rustprojector-{tag}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)
            .map_err(|err| format!("Не вдалося створити тимчасову папку: {err}"))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_supported_files() {
        assert_eq!(
            kind_for_path("deck.pptx"),
            Some(PresentationKind::PowerPoint)
        );
        assert_eq!(kind_for_path("page.HTML"), Some(PresentationKind::Html));
        assert_eq!(kind_for_path("photo.jpg"), Some(PresentationKind::Image));
        assert_eq!(kind_for_path("notes.txt"), None);
    }

    #[test]
    fn file_urls_are_escaped() {
        let url = file_url(Path::new(r"C:\My Files\слайд.html"));
        assert!(url.starts_with("file:///C:/My%20Files/"));
        assert!(url.ends_with(".html"));
    }

    #[test]
    fn natural_slide_order() {
        let mut paths = [
            PathBuf::from("Slide10.PNG"),
            PathBuf::from("Slide2.PNG"),
            PathBuf::from("Slide1.PNG"),
        ];
        paths.sort_by_key(|path| natural_key(path));
        assert_eq!(paths[0].to_string_lossy(), "Slide1.PNG");
        assert_eq!(paths[1].to_string_lossy(), "Slide2.PNG");
        assert_eq!(paths[2].to_string_lossy(), "Slide10.PNG");
    }

    #[test]
    fn reveal_hint_detects_sections() {
        let temp = TempDir::new("hint").unwrap();
        let path = temp.path().join("deck.html");
        std::fs::write(
            &path,
            "<html><body><div class=\"reveal\"><section>1</section><section>2</section></div></body></html>",
        )
        .unwrap();
        assert_eq!(html_slide_hint(&path), 2);
        std::fs::write(&path, "<html><body>plain page</body></html>").unwrap();
        assert_eq!(html_slide_hint(&path), 1);
    }

    #[test]
    #[ignore = "requires Microsoft Edge or Google Chrome"]
    fn html_captures_every_reveal_slide() {
        let temp = TempDir::new("test-html").unwrap();
        let path = temp.path().join("deck.html");
        std::fs::write(
            &path,
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>\
             html,body{margin:0;height:100%;background:#111;color:#fff;font:64px sans-serif}\
             section{position:fixed;inset:0;display:none;place-items:center}\
             section.active{display:grid}</style></head><body>\
             <div class=\"reveal\"><section>One</section><section>Two</section>\
             <section>Three</section></div><script>\
             const slides=[...document.querySelectorAll('section')];\
             function render(){const n=parseInt(location.hash.replace('#/',''))||0;\
             const index=Math.min(n,slides.length-1);\
             slides.forEach((slide,i)=>slide.classList.toggle('active',i===index));}\
             window.addEventListener('hashchange',render);render();\
             </script></body></html>",
        )
        .unwrap();
        let items = import_files(&[path.to_string_lossy().to_string()], 0).unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|item| item.image.is_some()));
    }

    #[test]
    #[ignore = "requires Microsoft Edge or Google Chrome"]
    fn html_captures_one_based_reveal_slides() {
        let temp = TempDir::new("test-html-one").unwrap();
        let path = temp.path().join("deck.html");
        std::fs::write(
            &path,
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>\
             html,body{margin:0;height:100%;background:#111;color:#fff;font:64px sans-serif}\
             section{position:fixed;inset:0;display:none;place-items:center}\
             section.active{display:grid}</style></head><body>\
             <div class=\"reveal\"><section>One</section><section>Two</section>\
             <section>Three</section></div><script>\
             const slides=[...document.querySelectorAll('section')];\
             function render(){const n=parseInt(location.hash.replace('#/',''))||1;\
             const index=Math.min(Math.max(n-1,0),slides.length-1);\
             slides.forEach((slide,i)=>slide.classList.toggle('active',i===index));}\
             window.addEventListener('hashchange',render);render();\
             </script></body></html>",
        )
        .unwrap();
        let items = import_files(&[path.to_string_lossy().to_string()], 0).unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|item| item.image.is_some()));
    }

    #[test]
    #[ignore = "requires Microsoft PowerPoint and RUSTPROJECTOR_TEST_PPTX"]
    fn powerpoint_export_to_slides() {
        let Ok(path) = std::env::var("RUSTPROJECTOR_TEST_PPTX") else {
            return;
        };
        let items = import_files(&[path], 0).unwrap();
        assert!(!items.is_empty());
        assert!(items.iter().all(|item| item.image.is_some()));
    }
}
