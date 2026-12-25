use crate::database::Database;
use crate::error::Result;
use crate::settings::BibleVersionSettings;
use crate::theme::BibleSettings;
use regex::RegexBuilder;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleVersion {
    pub id: i64,
    pub name: String,
    pub abbreviation: String,
    pub information: String,
    pub right_to_left: bool,
}

impl BibleVersion {
    pub fn load_all(db: &Database) -> Result<Vec<BibleVersion>> {
        let conn = db.conn();
        let mut stmt = conn.prepare(
            "SELECT id, bible_name, abbreviation, information, right_to_left \
             FROM BibleVersions ORDER BY bible_name",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(BibleVersion {
                id: row.get(0)?,
                name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                abbreviation: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                information: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                right_to_left: row.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
            })
        })?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    pub fn load(db: &Database, id: i64) -> Result<Option<BibleVersion>> {
        Ok(Self::load_all(db)?.into_iter().find(|v| v.id == id))
    }

    pub fn delete(db: &Database, id: i64) -> Result<()> {
        let conn = db.conn();
        conn.execute("DELETE FROM BibleVersions WHERE id = ?1", params![id])?;
        conn.execute(
            "DELETE FROM BibleBooks WHERE bible_id = ?1",
            params![id.to_string()],
        )?;
        conn.execute(
            "DELETE FROM BibleVerse WHERE bible_id = ?1",
            params![id.to_string()],
        )?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleBook {
    pub book: String,
    pub book_id: i32,
    pub chapter_count: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleVerse {
    pub verse_id: String,
    pub book: i32,
    pub chapter: i32,
    pub verse_number: i32,
    pub verse_text: String,
}

#[derive(Clone, Debug, Default)]
pub struct BibleSearch {
    pub book: String,
    pub chapter: String,
    pub verse: String,
    pub verse_text: String,
    pub verse_id: String,
    pub display_text: String,
    pub first_v: i32,
    pub last_v: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BibleHistory {
    pub verse_ids: String,
    pub caption: String,
    pub caption_long: String,
}

/// Text and captions for one or more Bible versions at the same time.
#[derive(Clone, Debug, Default)]
pub struct Verse {
    pub primary_text: String,
    pub secondary_text: String,
    pub primary_caption: String,
    pub secondary_caption: String,
    pub trinary_text: String,
    pub trinary_caption: String,
}

/// Loaded Bible used for browsing and searching.
#[derive(Clone, Debug, Default)]
pub struct BibleSession {
    pub version: BibleVersion,
    pub books: Vec<BibleBook>,
    pub verses: Vec<BibleVerse>,
    pub preview_id_list: Vec<String>,
    pub current_id_list: Vec<String>,
}

impl BibleSession {
    /// Load a complete Bible version into memory, ready for browsing.
    pub fn load(db: &Database, version_id: i64) -> Result<Option<BibleSession>> {
        let Some(version) = BibleVersion::load(db, version_id)? else {
            return Ok(None);
        };
        let conn = db.conn();
        let mut books = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, book_name, chapter_count FROM BibleBooks WHERE bible_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![version_id.to_string()], |row| {
                Ok(BibleBook {
                    book_id: row.get::<_, Option<i64>>(0)?.unwrap_or(0) as i32,
                    book: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    chapter_count: row.get::<_, Option<i64>>(2)?.unwrap_or(0) as i32,
                })
            })?;
            for row in rows {
                books.push(row?);
            }
        }
        let mut verses = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT verse_id, book, chapter, verse, verse_text FROM BibleVerse WHERE bible_id = ?1 \
                 ORDER BY CAST(book AS INTEGER), chapter, verse, rowid",
            )?;
            let rows = stmt.query_map(params![version_id.to_string()], |row| {
                Ok(BibleVerse {
                    verse_id: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    book: row
                        .get::<_, Option<String>>(1)?
                        .unwrap_or_default()
                        .trim()
                        .parse()
                        .unwrap_or(0),
                    chapter: row.get::<_, Option<i64>>(2)?.unwrap_or(0) as i32,
                    verse_number: row.get::<_, Option<i64>>(3)?.unwrap_or(0) as i32,
                    verse_text: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                })
            })?;
            for row in rows {
                verses.push(row?);
            }
        }
        Ok(Some(BibleSession {
            version,
            books,
            verses,
            preview_id_list: Vec::new(),
            current_id_list: Vec::new(),
        }))
    }

    pub fn books(&self) -> Vec<String> {
        self.books.iter().map(|b| b.book.clone()).collect()
    }

    pub fn book_name(&self, id: i32) -> String {
        self.books
            .iter()
            .find(|b| b.book_id == id)
            .map(|b| b.book.clone())
            .unwrap_or_default()
    }

    pub fn book_id(&self, name: &str) -> Option<i32> {
        self.books
            .iter()
            .find(|b| b.book == name)
            .map(|b| b.book_id)
    }

    pub fn book_row(&self, name: &str) -> Option<usize> {
        self.books.iter().position(|b| b.book == name)
    }

    /// Return the verses of a chapter as display strings.  Rows with the same
    /// verse number are merged, as in the original `Bible::getChapter`.
    pub fn chapter(&mut self, book: i32, chapter: i32) -> Vec<String> {
        let mut list = Vec::new();
        self.preview_id_list.clear();

        let mut verse_text = String::new();
        let mut id = String::new();
        let mut verse_old = 0;
        for bv in self
            .verses
            .iter()
            .filter(|v| v.book == book && v.chapter == chapter)
        {
            if bv.verse_number == verse_old {
                verse_text = format!(
                    "{} {}",
                    verse_text.split_whitespace().collect::<Vec<_>>().join(" "),
                    bv.verse_text
                );
                id.push(',');
                id.push_str(&bv.verse_id);
                list.pop();
                self.preview_id_list.pop();
            } else {
                verse_text = bv.verse_text.clone();
                id = bv.verse_id.clone();
            }
            list.push(format!("{}. {}", bv.verse_number, verse_text));
            self.preview_id_list.push(id.clone());
            verse_old = bv.verse_number;
        }
        list
    }

    pub fn verse_ref(&self, verse_id: &str) -> Option<(String, i32, i32)> {
        let id = verse_id.split(',').next().unwrap_or(verse_id);
        let bv = self.verses.iter().find(|v| v.verse_id == id)?;
        Some((self.book_name(bv.book), bv.chapter, bv.verse_number))
    }

    pub fn last_verse_number(&self, verse_id: &str) -> i32 {
        let id = verse_id.split(',').next_back().unwrap_or(verse_id);
        self.verses
            .iter()
            .find(|v| v.verse_id == id)
            .map(|v| v.verse_number)
            .unwrap_or(0)
    }

    /// Search the loaded Bible.  `pattern` uses the same convention as the
    /// original application: spaces in the user query become `\\W*`.
    pub fn search(
        &self,
        all_words: bool,
        pattern: &str,
        book: Option<i32>,
        chapter: Option<i32>,
    ) -> Vec<BibleSearch> {
        let re = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .or_else(|_| {
                RegexBuilder::new(&regex::escape(pattern))
                    .case_insensitive(true)
                    .build()
            })
            .ok();

        let Some(re) = re else { return Vec::new() };

        let mut words = Vec::new();
        if all_words {
            let stripped = pattern
                .replace("\\b(", "")
                .replace(")\\b", "")
                .replace('(', "")
                .replace(')', "");
            for word in stripped.split('|') {
                if word.is_empty() {
                    continue;
                }
                if let Ok(w) = RegexBuilder::new(&format!("\\b{}\\b", regex::escape(word)))
                    .case_insensitive(true)
                    .build()
                {
                    words.push(w);
                }
            }
        }

        let mut results = Vec::new();
        for bv in &self.verses {
            if let Some(b) = book {
                if bv.book != b {
                    continue;
                }
            }
            if let Some(c) = chapter {
                if bv.chapter != c {
                    continue;
                }
            }
            if !re.is_match(&bv.verse_text) {
                continue;
            }
            if all_words && !words.iter().all(|w| w.is_match(&bv.verse_text)) {
                continue;
            }

            let book_name = self.book_name(bv.book);
            results.push(BibleSearch {
                book: book_name.clone(),
                chapter: bv.chapter.to_string(),
                verse: bv.verse_number.to_string(),
                verse_text: bv.verse_text.clone(),
                verse_id: bv.verse_id.clone(),
                display_text: format!(
                    "{} {}:{} {}",
                    book_name, bv.chapter, bv.verse_number, bv.verse_text
                ),
                first_v: bv.verse_number,
                last_v: bv.verse_number,
            });
        }
        results
    }
}

/// Build the regular expression passed to [`BibleSession::search`] for a user
/// query. Leading/trailing punctuation is ignored so pasted words such as
/// `Бог,` still match; returns `None` when the query has no searchable words.
pub fn search_pattern(query: &str, all_words: bool) -> Option<String> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|character: char| !character.is_alphanumeric())
                .trim()
        })
        .filter(|word| !word.is_empty())
        .map(regex::escape)
        .collect();
    if words.is_empty() {
        return None;
    }
    if all_words {
        Some(format!("\\b({})\\b", words.join("|")))
    } else {
        Some(words.join("\\W*"))
    }
}

fn normalize_verse_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn marked_verse(number: i32, text: &str) -> String {
    if text.is_empty() {
        format!("({number})")
    } else {
        format!("({number}) {text}")
    }
}

/// Build the text and caption for one Bible version from a comma separated list
/// of verse ids.  This is a port of `Bible::getVerseAndCaption`, extended to
/// keep selections in canonical order and to handle verses from more than one
/// chapter or book.
pub fn build_verse_and_caption(
    verses: &[BibleVerse],
    books: &[BibleBook],
    abbreviation: &str,
    verse_ids: &str,
    use_abbr: bool,
) -> (String, String) {
    if !verse_ids.split(',').any(|id| !id.trim().is_empty()) {
        return (String::new(), String::new());
    }

    // A merged chapter row joins the ids of its database rows with commas.
    // Usually those ids are distinct, but a legacy database may split one
    // verse across rows that share the same verse id: in that case the n-th
    // occurrence of an id selects the n-th matching row.  Extra repeated ids
    // without a matching row are ignored.
    let mut occurrences: Vec<(&str, usize)> = Vec::new();
    let mut selected: Vec<(usize, &BibleVerse)> = Vec::new();
    for id in verse_ids
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        let occurrence =
            if let Some((_, count)) = occurrences.iter_mut().find(|(known, _)| *known == id) {
                let current = *count;
                *count += 1;
                current
            } else {
                occurrences.push((id, 1));
                0
            };
        if let Some((index, verse)) = verses
            .iter()
            .enumerate()
            .filter(|(_, verse)| verse.verse_id == id)
            .nth(occurrence)
        {
            selected.push((index, verse));
        }
    }
    if selected.is_empty() {
        return (String::new(), String::new());
    }
    // Selection order is click order, not Bible order.  Sorting also makes a
    // merged row list (`verse_id` with commas) independent of how the rows
    // were entered.
    selected.sort_by_key(|(index, verse)| (verse.book, verse.chapter, verse.verse_number, *index));

    let mut groups: Vec<((i32, i32), Vec<&BibleVerse>)> = Vec::new();
    for (_, verse) in selected {
        let key = (verse.book, verse.chapter);
        if let Some((last_key, list)) = groups.last_mut() {
            if *last_key == key {
                list.push(verse);
                continue;
            }
        }
        groups.push((key, vec![verse]));
    }

    let multiple_groups = groups.len() > 1;
    let mut text_groups: Vec<String> = Vec::with_capacity(groups.len());
    let mut captions: Vec<String> = Vec::with_capacity(groups.len());

    for ((book, chapter), group) in &groups {
        let mut lines: Vec<(i32, String)> = Vec::new();
        for verse in group {
            let part = normalize_verse_text(&verse.verse_text);
            if let Some((number, text)) = lines.last_mut() {
                if *number == verse.verse_number {
                    if !part.is_empty() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(&part);
                    }
                    continue;
                }
            }
            lines.push((verse.verse_number, part));
        }

        let first = lines.first().map(|(number, _)| *number).unwrap_or(0);
        let last = lines.last().map(|(number, _)| *number).unwrap_or(first);
        let reference = if lines.len() <= 1 || first == last {
            format!("{chapter}:{first}")
        } else {
            format!("{chapter}:{first}-{last}")
        };
        let book_name = books
            .iter()
            .find(|item| item.book_id == *book)
            .map(|item| normalize_verse_text(&item.book))
            .unwrap_or_default();
        if book_name.is_empty() {
            captions.push(reference);
        } else {
            captions.push(format!("{book_name} {reference}"));
        }

        let group_text = if lines.len() <= 1 && !multiple_groups {
            lines
                .first()
                .map(|(_, text)| text.clone())
                .unwrap_or_default()
        } else {
            lines
                .iter()
                .map(|(number, text)| marked_verse(*number, text))
                .collect::<Vec<_>>()
                .join(" ")
        };
        text_groups.push(group_text);
    }

    let mut caption_full = captions.join("; ");
    if use_abbr && !abbreviation.trim().is_empty() {
        caption_full = format!("{} ({})", caption_full, abbreviation.trim());
    }

    (text_groups.join("\n\n"), caption_full)
}

/// Compose up to three Bible versions into the display structure used by the
/// projection window.
pub fn compose_verse(
    primary: Option<&BibleSession>,
    secondary: Option<&BibleSession>,
    trinary: Option<&BibleSession>,
    verse_ids: &str,
    sets: &BibleSettings,
    versions: &BibleVersionSettings,
) -> Verse {
    let mut out = Verse::default();

    if let Some(session) = primary {
        let (text, caption) = build_verse_and_caption(
            &session.verses,
            &session.books,
            &session.version.abbreviation,
            verse_ids,
            sets.use_abbriviations,
        );
        out.primary_text = text;
        out.primary_caption = caption;
    }
    if versions.secondary_bible != versions.primary_bible && versions.secondary_bible != "none" {
        if let Some(session) = secondary {
            let (text, caption) = build_verse_and_caption(
                &session.verses,
                &session.books,
                &session.version.abbreviation,
                verse_ids,
                sets.use_abbriviations,
            );
            out.secondary_text = text;
            out.secondary_caption = caption;
        }
    }
    if versions.trinary_bible != versions.primary_bible
        && versions.trinary_bible != versions.secondary_bible
        && versions.trinary_bible != "none"
    {
        if let Some(session) = trinary {
            let (text, caption) = build_verse_and_caption(
                &session.verses,
                &session.books,
                &session.version.abbreviation,
                verse_ids,
                sets.use_abbriviations,
            );
            out.trinary_text = text;
            out.trinary_caption = caption;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn books() -> Vec<BibleBook> {
        vec![
            BibleBook {
                book: "Від Івана".into(),
                book_id: 43,
                chapter_count: 21,
            },
            BibleBook {
                book: "Марка".into(),
                book_id: 41,
                chapter_count: 16,
            },
        ]
    }

    fn verse(id: &str, book: i32, chapter: i32, number: i32, text: &str) -> BibleVerse {
        BibleVerse {
            verse_id: id.into(),
            book,
            chapter,
            verse_number: number,
            verse_text: text.into(),
        }
    }

    fn search_session() -> BibleSession {
        BibleSession {
            version: BibleVersion {
                id: 1,
                name: "Тест".into(),
                abbreviation: "TST".into(),
                ..Default::default()
            },
            books: books(),
            verses: vec![
                verse(
                    "43:3:16",
                    43,
                    3,
                    16,
                    "Так бо Бог полюбив світ, що дав Сина Свого Однородженого",
                ),
                verse("43:3:17", 43, 3, 17, "Ім'я Ісуса — спасіння для народу."),
                verse("43:4:1", 43, 4, 1, "Полюбив Бог людей, але не світ."),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn merges_verse_rows() {
        let books = vec![BibleBook {
            book: "John".into(),
            book_id: 43,
            chapter_count: 21,
        }];
        let verses = vec![
            BibleVerse {
                verse_id: "1".into(),
                book: 43,
                chapter: 3,
                verse_number: 16,
                verse_text: "For God".into(),
            },
            BibleVerse {
                verse_id: "2".into(),
                book: 43,
                chapter: 3,
                verse_number: 16,
                verse_text: "so loved".into(),
            },
        ];
        let (text, caption) = build_verse_and_caption(&verses, &books, "KJV", "1,2", false);
        assert_eq!(text, "For God so loved");
        assert_eq!(caption, "John 3:16");
    }

    #[test]
    fn single_verse_has_no_marker_and_appends_abbreviation() {
        let verses = vec![verse("43:3:16", 43, 3, 16, "Так бо Бог полюбив світ")];
        let (text, caption) = build_verse_and_caption(&verses, &books(), "UBIO", "43:3:16", false);
        assert_eq!(text, "Так бо Бог полюбив світ");
        assert_eq!(caption, "Від Івана 3:16");

        let (_, caption) = build_verse_and_caption(&verses, &books(), "UBIO", "43:3:16", true);
        assert_eq!(caption, "Від Івана 3:16 (UBIO)");
    }

    #[test]
    fn multiple_verses_use_canonical_order_and_range_caption() {
        let verses = vec![
            verse("43:3:16", 43, 3, 16, "Перший вірш"),
            verse("43:3:17", 43, 3, 17, "Другий вірш"),
        ];
        // Clicked in reverse order, displayed in Bible order.
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:3:17,43:3:16", false);
        assert_eq!(text, "(16) Перший вірш (17) Другий вірш");
        assert_eq!(caption, "Від Івана 3:16-17");
    }

    #[test]
    fn merged_rows_with_adjacent_verse_keep_single_marker_per_verse() {
        let verses = vec![
            verse("a", 43, 3, 16, "For God"),
            verse("b", 43, 3, 16, "so loved"),
            verse("c", 43, 3, 17, "the world"),
        ];
        let (text, caption) = build_verse_and_caption(&verses, &books(), "KJV", "a,b,c", false);
        assert_eq!(text, "(16) For God so loved (17) the world");
        assert_eq!(caption, "Від Івана 3:16-17");
    }

    #[test]
    fn merged_rows_sharing_a_verse_id_keep_all_parts() {
        let verses = vec![
            verse("43:3:16", 43, 3, 16, "Для Бога"),
            verse("43:3:16", 43, 3, 16, "так полюбив"),
            verse("43:3:17", 43, 3, 17, "Ім'я"),
        ];
        // `BibleSession::chapter` joins the ids of the two 3:16 rows into
        // `43:3:16,43:3:16`; each occurrence must select its own row.
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:3:16,43:3:16", false);
        assert_eq!(text, "Для Бога так полюбив");
        assert_eq!(caption, "Від Івана 3:16");

        // A repeated single id without a second database row must not double
        // the verse.
        let (text, caption) =
            build_verse_and_caption(&verses[2..], &books(), "UBIO", "43:3:17,43:3:17", false);
        assert_eq!(text, "Ім'я");
        assert_eq!(caption, "Від Івана 3:17");
    }

    #[test]
    fn non_contiguous_verses_keep_a_range_caption() {
        let verses = vec![
            verse("43:3:16", 43, 3, 16, "Перший"),
            verse("43:3:18", 43, 3, 18, "Третій"),
        ];
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:3:18,43:3:16", false);
        assert_eq!(text, "(16) Перший (18) Третій");
        assert_eq!(caption, "Від Івана 3:16-18");
    }

    #[test]
    fn cross_chapter_selection_gets_one_caption_per_chapter() {
        let verses = vec![
            verse("43:3:16", 43, 3, 16, "Так бо Бог полюбив світ"),
            verse("43:4:1", 43, 4, 1, "Полюбив Бог людей"),
            verse("43:4:2", 43, 4, 2, "але не світ"),
        ];
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:4:2,43:3:16,43:4:1", false);
        assert_eq!(
            text,
            "(16) Так бо Бог полюбив світ\n\n(1) Полюбив Бог людей (2) але не світ"
        );
        assert_eq!(caption, "Від Івана 3:16; Від Івана 4:1-2");
    }

    #[test]
    fn cross_book_selection_uses_each_book_name() {
        let verses = vec![
            verse("43:3:16", 43, 3, 16, "Так бо Бог полюбив світ"),
            verse("41:1:1", 41, 1, 1, "Початок Євангелії"),
        ];
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:3:16,41:1:1", true);
        // Mark (book id 41) precedes John (book id 43) in canonical order.
        assert_eq!(
            text,
            "(1) Початок Євангелії\n\n(16) Так бо Бог полюбив світ"
        );
        assert_eq!(caption, "Марка 1:1; Від Івана 3:16 (UBIO)");
    }

    #[test]
    fn duplicate_and_missing_ids_are_ignored() {
        let verses = vec![verse("43:3:16", 43, 3, 16, "Так бо Бог полюбив світ")];
        let (text, caption) =
            build_verse_and_caption(&verses, &books(), "UBIO", "43:3:16,43:3:16,missing", false);
        assert_eq!(text, "Так бо Бог полюбив світ");
        assert_eq!(caption, "Від Івана 3:16");
    }

    #[test]
    fn search_pattern_rejects_punctuation_only() {
        assert!(search_pattern("", true).is_none());
        assert!(search_pattern(" !!! ... ", false).is_none());

        let session = search_session();
        let pattern = search_pattern("ім'я", true).unwrap();
        let results = session.search(true, &pattern, None, None);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].verse_id, "43:3:17");
    }

    #[test]
    fn search_all_words_and_phrase_order() {
        let session = search_session();

        let pattern = search_pattern("Бог полюбив", false).unwrap();
        let phrase = session.search(false, &pattern, None, None);
        assert_eq!(phrase.len(), 1);
        assert_eq!(phrase[0].verse_id, "43:3:16");

        let pattern = search_pattern("Бог полюбив", true).unwrap();
        let all = session.search(true, &pattern, None, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].verse_id, "43:3:16");
        assert_eq!(all[1].verse_id, "43:4:1");

        let pattern = search_pattern("полюбив Бог", false).unwrap();
        let reversed = session.search(false, &pattern, None, None);
        assert_eq!(reversed.len(), 1);
        assert_eq!(reversed[0].verse_id, "43:4:1");
    }

    #[test]
    fn search_ignores_pasted_punctuation_and_respects_scope() {
        let session = search_session();

        let pattern = search_pattern("Бог, полюбив.", true).unwrap();
        let all = session.search(true, &pattern, None, None);
        assert_eq!(all.len(), 2);

        let pattern = search_pattern("Бог, полюбив.", false).unwrap();
        let phrase = session.search(false, &pattern, None, None);
        assert_eq!(phrase.len(), 1);
        assert_eq!(phrase[0].chapter, "3");

        let pattern = search_pattern("Бог", true).unwrap();
        let chapter = session.search(true, &pattern, Some(43), Some(4));
        assert_eq!(chapter.len(), 1);
        assert_eq!(chapter[0].verse_id, "43:4:1");
    }
}
