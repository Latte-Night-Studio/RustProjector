//! In-app catalog of Bible translations hosted by bolls.life.
//!
//! The catalog downloads the complete translation JSON once (the endpoint
//! recommended by bolls.life), converts the HTML verse text to plain text and
//! imports the result through the native `.rpbible` pipeline.  All network and
//! database work runs on a background thread so the window stays responsive.

use rp_core::bible::{BibleBook, BibleVerse};
use rp_core::import_export::import_bible;
use rp_core::Database;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const API: &str = "https://bolls.life";
const USER_AGENT: &str = concat!("RustProjector/", env!("CARGO_PKG_VERSION"));

/// One translation offered by the bolls.life catalog.
#[derive(Clone, Debug, Default)]
pub struct CatalogTranslation {
    pub language: String,
    pub slug: String,
    pub name: String,
}

/// A translation that was downloaded and imported successfully.
#[derive(Clone, Debug)]
pub struct DownloadedBible {
    pub version_id: i64,
    pub slug: String,
    pub name: String,
    pub verses: usize,
}

#[derive(Deserialize)]
struct LanguageEntry {
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    translations: Vec<TranslationEntry>,
}

#[derive(Deserialize)]
struct TranslationEntry {
    #[serde(default)]
    short_name: Option<String>,
    #[serde(default)]
    full_name: Option<String>,
}

#[derive(Deserialize)]
struct SourceVerse {
    #[serde(default)]
    book: Option<i32>,
    #[serde(default)]
    chapter: Option<i32>,
    #[serde(default)]
    verse: Option<i32>,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct SourceBook {
    #[serde(default)]
    bookid: Option<i32>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    chapters: Option<i32>,
}

/// bolls.life returns either a bare array or an object with a `verses` field.
#[derive(Deserialize)]
#[serde(untagged)]
enum VersesPayload {
    List(Vec<SourceVerse>),
    Wrapped {
        #[serde(default)]
        verses: Vec<SourceVerse>,
    },
}

enum CatalogEvent {
    Listed(Result<Vec<CatalogTranslation>, String>),
    Stage(&'static str),
    Downloaded(Result<DownloadedBible, String>),
}

enum CatalogEventStep {
    Event(CatalogEvent),
    Empty,
    Disconnected,
}

/// State of the Bible catalog window and its background download job.
#[derive(Default)]
pub struct BibleCatalog {
    pub open: bool,
    pub translations: Vec<CatalogTranslation>,
    pub languages: Vec<String>,
    /// Empty means "all languages".
    pub language_filter: String,
    pub search: String,
    pub loading_list: bool,
    pub list_error: Option<String>,
    pub selected: Option<String>,
    pub downloading: Option<CatalogTranslation>,
    pub stage: String,
    pub download_started: Option<Instant>,
    pub download_error: Option<String>,
    pub last_imported: Option<String>,
    language_initialized: bool,
    receiver: Option<Receiver<CatalogEvent>>,
}

impl BibleCatalog {
    /// True while the catalog or a translation is being fetched.
    pub fn is_busy(&self) -> bool {
        self.loading_list || self.downloading.is_some()
    }

    /// Fetch the catalog the first time the window is opened.
    pub fn ensure_loaded(&mut self) {
        if self.translations.is_empty()
            && !self.is_busy()
            && self.list_error.is_none()
            && self.receiver.is_none()
        {
            self.load_list();
        }
    }

    /// Reload the catalog, keeping the current search and language filter.
    pub fn refresh(&mut self) {
        if !self.is_busy() {
            self.load_list();
        }
    }

    fn load_list(&mut self) {
        self.loading_list = true;
        self.list_error = None;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(CatalogEvent::Listed(fetch_catalog()));
        });
    }

    /// Start downloading and importing one translation.
    pub fn start_download(&mut self, db_path: PathBuf, translation: CatalogTranslation) {
        if self.is_busy() {
            return;
        }
        self.download_error = None;
        self.last_imported = None;
        self.stage = "Підключення до bolls.life...".into();
        self.download_started = Some(Instant::now());
        self.downloading = Some(translation.clone());
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let result = download_and_import(&db_path, &translation, &sender);
            let _ = sender.send(CatalogEvent::Downloaded(result));
        });
    }

    /// Process background events.  Returns the import result once a download
    /// finishes, so the application can report both success and failure.
    pub fn poll(&mut self) -> Option<Result<DownloadedBible, String>> {
        loop {
            let event = match self.next_event() {
                CatalogEventStep::Event(event) => event,
                CatalogEventStep::Empty => break,
                CatalogEventStep::Disconnected => {
                    self.receiver = None;
                    if self.loading_list {
                        self.loading_list = false;
                        self.list_error = Some(
                            "Не вдалося завантажити каталог: фонове завдання \
                             завершилося несподівано."
                                .into(),
                        );
                    }
                    if self.downloading.take().is_some() {
                        self.download_started = None;
                        let error = "Завантаження перервалося несподівано.".to_string();
                        self.download_error = Some(error.clone());
                        return Some(Err(error));
                    }
                    break;
                }
            };
            match event {
                CatalogEvent::Listed(result) => {
                    self.receiver = None;
                    self.loading_list = false;
                    match result {
                        Ok(list) => self.apply_list(list),
                        Err(error) => self.list_error = Some(error),
                    }
                }
                CatalogEvent::Stage(stage) => self.stage = stage.into(),
                CatalogEvent::Downloaded(result) => {
                    self.receiver = None;
                    self.downloading = None;
                    self.download_started = None;
                    self.stage.clear();
                    match result {
                        Ok(downloaded) => {
                            self.last_imported = Some(downloaded.slug.clone());
                            return Some(Ok(downloaded));
                        }
                        Err(error) => {
                            self.download_error = Some(error.clone());
                            return Some(Err(error));
                        }
                    }
                }
            }
        }
        None
    }

    fn next_event(&mut self) -> CatalogEventStep {
        let Some(receiver) = self.receiver.as_ref() else {
            return CatalogEventStep::Empty;
        };
        match receiver.try_recv() {
            Ok(event) => CatalogEventStep::Event(event),
            Err(TryRecvError::Empty) => CatalogEventStep::Empty,
            Err(TryRecvError::Disconnected) => CatalogEventStep::Disconnected,
        }
    }

    /// Translations matching the current language filter and search query.
    pub fn filtered(&self) -> impl Iterator<Item = &CatalogTranslation> {
        let query = self.search.trim().to_lowercase();
        let language = self.language_filter.clone();
        self.translations.iter().filter(move |translation| {
            (language.is_empty() || translation.language == language)
                && (query.is_empty()
                    || translation.name.to_lowercase().contains(&query)
                    || translation.slug.to_lowercase().contains(&query))
        })
    }

    pub fn selected_translation(&self) -> Option<&CatalogTranslation> {
        let slug = self.selected.as_deref()?;
        self.translations
            .iter()
            .find(|translation| translation.slug == slug)
    }

    /// Apply a language chosen in the catalog window.
    pub fn choose_language(&mut self, language: String) {
        self.language_filter = language;
        self.language_initialized = true;
        self.download_error = None;
    }

    fn apply_list(&mut self, list: Vec<CatalogTranslation>) {
        let mut languages: Vec<String> = list
            .iter()
            .map(|translation| translation.language.clone())
            .filter(|language| !language.is_empty())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        languages.sort_by_key(|language| language.to_lowercase());
        self.languages = languages;

        if !self.language_initialized {
            self.language_initialized = true;
            self.language_filter = self
                .languages
                .iter()
                .find(|language| language.contains("Україн"))
                .cloned()
                .unwrap_or_default();
        } else if !self.language_filter.is_empty()
            && !self.languages.contains(&self.language_filter)
        {
            self.language_filter.clear();
        }

        if self
            .selected
            .as_ref()
            .is_none_or(|slug| !list.iter().any(|translation| &translation.slug == slug))
        {
            self.selected = list.first().map(|translation| translation.slug.clone());
        }
        self.translations = list;
    }
}

fn fetch_catalog() -> Result<Vec<CatalogTranslation>, String> {
    let bytes = http_bytes(&format!("{API}/static/bolls/app/views/languages.json"))?;
    let languages: Vec<LanguageEntry> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Некоректний список перекладів bolls.life: {error}"))?;

    let mut list = Vec::new();
    let mut seen = HashSet::new();
    for language in languages {
        let language_name = language.language.unwrap_or_default().trim().to_string();
        for translation in language.translations {
            let slug = translation
                .short_name
                .unwrap_or_default()
                .trim()
                .to_string();
            let name = translation.full_name.unwrap_or_default().trim().to_string();
            if slug.is_empty() || name.is_empty() || !seen.insert(slug.to_uppercase()) {
                continue;
            }
            list.push(CatalogTranslation {
                language: language_name.clone(),
                slug,
                name,
            });
        }
    }
    if list.is_empty() {
        return Err("bolls.life не повернув жодного перекладу.".into());
    }
    list.sort_by(|left, right| {
        left.language
            .to_lowercase()
            .cmp(&right.language.to_lowercase())
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(list)
}

fn download_and_import(
    db_path: &Path,
    translation: &CatalogTranslation,
    sender: &Sender<CatalogEvent>,
) -> Result<DownloadedBible, String> {
    let _ = sender.send(CatalogEvent::Stage("Завантаження тексту перекладу..."));
    let verses = http_bytes(&format!(
        "{API}/static/translations/{}.json",
        translation.slug
    ))?;

    let _ = sender.send(CatalogEvent::Stage("Завантаження списку книг..."));
    let books = http_bytes(&format!("{API}/get-books/{}/", translation.slug))?;

    let _ = sender.send(CatalogEvent::Stage("Підготовка тексту..."));
    let (payload, verse_count) = build_payload(translation, &verses, &books)?;

    let path = temp_path(&translation.slug);
    std::fs::write(&path, payload)
        .map_err(|error| format!("Не вдалося записати тимчасовий файл: {error}"))?;

    let _ = sender.send(CatalogEvent::Stage("Імпорт у базу даних..."));
    let imported = (|| {
        let db = Database::open(db_path)
            .map_err(|error| format!("Не вдалося відкрити базу даних: {error}"))?;
        import_bible(&db, &path).map_err(|error| format!("Не вдалося імпортувати Біблію: {error}"))
    })();
    let _ = std::fs::remove_file(&path);
    let version_id = imported?;

    Ok(DownloadedBible {
        version_id,
        slug: translation.slug.clone(),
        name: translation.name.clone(),
        verses: verse_count,
    })
}

fn build_payload(
    translation: &CatalogTranslation,
    verses_bytes: &[u8],
    books_bytes: &[u8],
) -> Result<(Vec<u8>, usize), String> {
    let payload: VersesPayload = serde_json::from_slice(verses_bytes)
        .map_err(|error| format!("Некоректний текст перекладу: {error}"))?;
    let source_verses = match payload {
        VersesPayload::List(verses) => verses,
        VersesPayload::Wrapped { verses } => verses,
    };
    let source_books: Vec<SourceBook> = serde_json::from_slice(books_bytes)
        .map_err(|error| format!("Некоректний список книг: {error}"))?;

    let mut books_by_id = BTreeMap::new();
    for book in source_books {
        if let Some(id) = book.bookid.filter(|id| *id > 0) {
            books_by_id.insert(id, book);
        }
    }

    let mut seen = HashSet::new();
    let mut chapter_max: BTreeMap<i32, i32> = BTreeMap::new();
    let mut verses = Vec::with_capacity(source_verses.len());
    for row in source_verses {
        let (Some(book), Some(chapter), Some(verse)) = (row.book, row.chapter, row.verse) else {
            continue;
        };
        if book <= 0 || chapter <= 0 || verse <= 0 {
            continue;
        }
        if !seen.insert((book, chapter, verse)) {
            continue;
        }
        let text = clean_verse_text(row.text.as_deref().unwrap_or_default());
        if text.is_empty() {
            continue;
        }
        verses.push(BibleVerse {
            verse_id: format!("{book}:{chapter}:{verse}"),
            book,
            chapter,
            verse_number: verse,
            verse_text: text,
        });
        chapter_max
            .entry(book)
            .and_modify(|max| *max = (*max).max(chapter))
            .or_insert(chapter);
    }
    if verses.is_empty() {
        return Err("У цьому перекладі не знайдено жодного вірша.".into());
    }
    verses.sort_by_key(|verse| (verse.book, verse.chapter, verse.verse_number));

    let mut book_ids: Vec<i32> = books_by_id
        .keys()
        .copied()
        .chain(chapter_max.keys().copied())
        .collect();
    book_ids.sort_unstable();
    book_ids.dedup();

    let books: Vec<BibleBook> = book_ids
        .into_iter()
        .map(|id| {
            let info = books_by_id.get(&id);
            let name = info
                .and_then(|book| book.name.as_deref())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Книга {id}"));
            let chapter_count = info
                .and_then(|book| book.chapters)
                .unwrap_or(0)
                .max(chapter_max.get(&id).copied().unwrap_or(0));
            BibleBook {
                book: name,
                book_id: id,
                chapter_count,
            }
        })
        .collect();

    let language = if translation.language.trim().is_empty() {
        "не вказана"
    } else {
        translation.language.trim()
    };
    let information = format!(
        "{}. Мова: {language}. Джерело: bolls.life ({}). \
         Права на текст належать правовласнику перекладу; перед розповсюдженням \
         перевірте умови використання.",
        translation.name, translation.slug
    );

    let verse_count = verses.len();
    let payload = serde_json::json!({
        "format": rp_core::BIBLE_FORMAT,
        "version": rp_core::FORMAT_VERSION,
        "name": translation.name,
        "abbreviation": translation.slug.to_uppercase(),
        "information": information,
        "right_to_left": is_right_to_left(&translation.language),
        "books": books,
        "verses": verses,
    });
    let bytes = serde_json::to_vec(&payload)
        .map_err(|error| format!("Не вдалося підготувати файл Біблії: {error}"))?;
    Ok((bytes, verse_count))
}

fn is_right_to_left(language: &str) -> bool {
    let language = language.to_lowercase();
    [
        "hebrew", "arabic", "persian", "urdu", "syriac", "aramaic", "yiddish",
    ]
    .iter()
    .any(|name| language.contains(name))
}

fn temp_path(slug: &str) -> PathBuf {
    let safe_slug: String = slug
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "rustprojector-{safe_slug}-{stamp}-{}.rpbible",
        std::process::id()
    ))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .timeout_write(Duration::from_secs(60))
        .build()
}

fn http_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|error| format!("Не вдалося зв'язатися з bolls.life: {error}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Не вдалося прочитати відповідь bolls.life: {error}"))?;
    Ok(bytes)
}

/// Convert the small HTML fragments used by bolls.life to plain text.
fn clean_verse_text(raw: &str) -> String {
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    let mut skip_depth = 0usize;

    while let Some(start) = rest.find('<') {
        if skip_depth == 0 {
            output.push_str(&rest[..start]);
        }
        let after = &rest[start + 1..];
        let looks_like_tag = after.chars().next().is_some_and(|character| {
            character.is_ascii_alphabetic() || character == '/' || character == '!'
        });
        if !looks_like_tag {
            if skip_depth == 0 {
                output.push('<');
            }
            rest = after;
            continue;
        }
        let Some(end_offset) = rest[start..].find('>') else {
            if skip_depth == 0 {
                output.push_str(&rest[start..]);
            }
            rest = "";
            break;
        };
        let end = start + end_offset;
        let tag = &rest[start + 1..end];
        let closing = tag.trim_start().starts_with('/');
        let name = tag
            .trim()
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_ascii_lowercase();

        if matches!(name.as_str(), "sup" | "script" | "style") {
            if closing {
                skip_depth = skip_depth.saturating_sub(1);
            } else if !tag.trim_end().ends_with('/') {
                skip_depth += 1;
            }
        } else if skip_depth == 0 && matches!(name.as_str(), "br" | "p" | "div" | "li") {
            output.push(' ');
        }
        rest = &rest[end + 1..];
    }
    if skip_depth == 0 {
        output.push_str(rest);
    }

    let decoded = decode_entities(&output);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position..];
        let Some(end) = after.find(';').filter(|end| *end <= 12) else {
            output.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end];
        if let Some(character) = entity_character(entity) {
            output.push(character);
            rest = &after[end + 1..];
        } else {
            output.push('&');
            rest = &after[1..];
        }
    }
    output.push_str(rest);
    output
}

fn entity_character(entity: &str) -> Option<char> {
    match entity {
        "nbsp" => Some(' '),
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "hellip" => Some('…'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_html_tags_and_keeps_text() {
        assert_eq!(
            clean_verse_text("Привіт<br>світ <b>Божий</b>"),
            "Привіт світ Божий"
        );
        assert_eq!(
            clean_verse_text("  Перший\nрядок<br/>другий  "),
            "Перший рядок другий"
        );
    }

    #[test]
    fn skips_footnotes() {
        assert_eq!(clean_verse_text("Слово<sup>1</sup> істини"), "Слово істини");
        assert_eq!(
            clean_verse_text("Текст<sup /> і далі a < b"),
            "Текст і далі a < b"
        );
    }

    #[test]
    fn decodes_html_entities() {
        assert_eq!(
            clean_verse_text("A &amp; B&nbsp;&#39;C&#39; &laquo;D&raquo;"),
            "A & B 'C' «D»"
        );
    }

    #[test]
    fn builds_valid_payload() {
        let translation = CatalogTranslation {
            language: "Ukrainian".into(),
            slug: "TEST".into(),
            name: "Тестовий переклад".into(),
        };
        let verses = r#"[
            {"book":1,"chapter":1,"verse":1,"text":"На початку<br>Бог"},
            {"book":1,"chapter":1,"verse":1,"text":"дубль"},
            {"book":1,"chapter":2,"verse":1,"text":"Далі"}
        ]"#
        .as_bytes();
        let books = r#"[{"bookid":1,"name":"Буття","chapters":50}]"#.as_bytes();

        let (bytes, count) = build_payload(&translation, verses, books).unwrap();
        assert_eq!(count, 2);

        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["format"], rp_core::BIBLE_FORMAT);
        assert_eq!(value["version"], rp_core::FORMAT_VERSION);
        assert_eq!(value["abbreviation"], "TEST");
        assert_eq!(value["books"][0]["chapter_count"], 50);
        assert_eq!(value["verses"][0]["verse_id"], "1:1:1");
        assert_eq!(value["verses"][0]["verse_text"], "На початку Бог");
        assert_eq!(value["verses"][1]["verse_id"], "1:2:1");
    }

    #[test]
    #[ignore = "queries the bolls.life catalog"]
    fn fetches_catalog() {
        let list = fetch_catalog().unwrap();
        assert!(list.len() > 100);
        let umt = list
            .iter()
            .find(|translation| translation.slug == "UMT")
            .expect("UMT in catalog");
        assert!(umt.language.contains("Україн"));
        assert!(!umt.name.is_empty());
    }

    #[test]
    #[ignore = "downloads ~20 MB from bolls.life"]
    fn downloads_and_imports_public_domain_translation() {
        let test_dir =
            std::env::temp_dir().join(format!("rustprojector-catalog-test-{}", std::process::id()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db_path = test_dir.join("catalog-test.rpdb");
        let _ = std::fs::remove_file(&db_path);
        let db = Database::open(&db_path).unwrap();
        let translation = CatalogTranslation {
            language: "Ukrainian Українська / Церковнослав'янська".into(),
            slug: "UKRK".into(),
            name: "Біблія (Куліш, Нечуй-Левицький, Пулюй, 1903)".into(),
        };

        let mut catalog = BibleCatalog::default();
        catalog.start_download(db_path.clone(), translation);
        let deadline = Instant::now() + Duration::from_secs(180);
        let downloaded = loop {
            if let Some(result) = catalog.poll() {
                break result.unwrap_or_else(|error| panic!("catalog download failed: {error}"));
            }
            assert!(Instant::now() < deadline, "catalog download timed out");
            std::thread::sleep(Duration::from_millis(25));
        };
        assert!(downloaded.verses > 30_000);
        assert_eq!(downloaded.slug, "UKRK");
        assert_eq!(catalog.last_imported.as_deref(), Some("UKRK"));
        assert!(!catalog.is_busy());

        let session = rp_core::bible::BibleSession::load(&db, downloaded.version_id)
            .unwrap()
            .unwrap();
        assert_eq!(session.books.len(), 66);
        assert!(session
            .verses
            .iter()
            .any(|verse| { verse.book == 43 && verse.chapter == 3 && verse.verse_number == 16 }));
        assert!(session
            .verses
            .iter()
            .all(|verse| !verse.verse_text.is_empty() && !verse.verse_text.contains('<')));

        drop(session);
        drop(db);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir(&test_dir);
    }
}
