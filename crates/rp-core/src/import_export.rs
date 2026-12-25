//! Native RustProjector file formats.
//!
//! Songbooks (`.rpsong`), Bibles (`.rpbible`) and themes (`.rptheme`) are
//! human-readable JSON files. Schedules are handled by [`crate::schedule`].

use crate::bible::{BibleBook, BibleVerse};
use crate::database::Database;
use crate::error::{Result, RpError};
use crate::format::{
    check_format, check_version, read_json, write_json, BIBLE_FORMAT, FORMAT_VERSION,
    SONGBOOK_FORMAT, THEME_FORMAT,
};
use crate::song::{Song, Songbook};
use crate::theme::Theme;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize)]
struct SongbookFile {
    format: String,
    version: u32,
    name: String,
    info: String,
    #[serde(default)]
    songs: Vec<Song>,
}

#[derive(Serialize, Deserialize)]
struct BibleFile {
    format: String,
    version: u32,
    name: String,
    abbreviation: String,
    information: String,
    right_to_left: bool,
    #[serde(default)]
    books: Vec<BibleBook>,
    #[serde(default)]
    verses: Vec<BibleVerse>,
}

#[derive(Serialize, Deserialize)]
struct ThemeFile {
    format: String,
    version: u32,
    #[serde(default)]
    themes: Vec<Theme>,
}

/// Export a songbook to a `.rpsong` file.
pub fn export_songbook(db: &Database, songbook_id: i64, path: impl AsRef<Path>) -> Result<()> {
    let (name, info): (String, String) = db
        .conn()
        .query_row(
            "SELECT name, info FROM Songbooks WHERE id = ?1",
            params![songbook_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                ))
            },
        )
        .optional()?
        .ok_or_else(|| RpError::InvalidData("songbook not found".into()))?;

    let id_text = songbook_id.to_string();
    let songs = Song::load_all(db)?
        .into_iter()
        .filter(|song| song.songbook_id == id_text)
        .collect();

    write_json(
        path.as_ref(),
        &SongbookFile {
            format: SONGBOOK_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            info,
            songs,
        },
    )
}

/// Import a songbook from a `.rpsong` file. Returns the new songbook id.
pub fn import_songbook(db: &Database, path: impl AsRef<Path>) -> Result<i64> {
    let file: SongbookFile = read_json(path.as_ref())?;
    check_format(&file.format, SONGBOOK_FORMAT)?;
    check_version(file.version)?;

    let songbook_id = Songbook::add(db, &file.name, &file.info)?;
    let songbook_id_text = songbook_id.to_string();
    for mut song in file.songs {
        song.song_id = 0;
        song.songbook_id = songbook_id_text.clone();
        song.songbook_name = file.name.clone();
        song.save_new(db)?;
    }
    Ok(songbook_id)
}

/// Export a Bible version to a `.rpbible` file.
pub fn export_bible(db: &Database, bible_id: i64, path: impl AsRef<Path>) -> Result<()> {
    let conn = db.conn();
    let (name, abbreviation, information, right_to_left): (String, String, String, i64) = conn
        .query_row(
            "SELECT bible_name, abbreviation, information, right_to_left \
             FROM BibleVersions WHERE id = ?1",
            params![bible_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    row.get::<_, Option<i64>>(3)?.unwrap_or(0),
                ))
            },
        )
        .optional()?
        .ok_or_else(|| RpError::InvalidData("Bible version not found".into()))?;

    let id_text = bible_id.to_string();
    let books = conn
        .prepare(
            "SELECT id, book_name, chapter_count FROM BibleBooks \
             WHERE bible_id = ?1 ORDER BY id",
        )?
        .query_map(params![id_text], |row| {
            Ok(BibleBook {
                book_id: row.get::<_, Option<i64>>(0)?.unwrap_or(0) as i32,
                book: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                chapter_count: row.get::<_, Option<i64>>(2)?.unwrap_or(0) as i32,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let verses = conn
        .prepare(
            "SELECT verse_id, book, chapter, verse, verse_text FROM BibleVerse \
             WHERE bible_id = ?1 ORDER BY CAST(book AS INTEGER), chapter, verse, rowid",
        )?
        .query_map(params![id_text], |row| {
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
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    write_json(
        path.as_ref(),
        &BibleFile {
            format: BIBLE_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            abbreviation,
            information,
            right_to_left: right_to_left != 0,
            books,
            verses,
        },
    )
}

/// Import a Bible version from a `.rpbible` file. Returns the new version id.
pub fn import_bible(db: &Database, path: impl AsRef<Path>) -> Result<i64> {
    let file: BibleFile = read_json(path.as_ref())?;
    check_format(&file.format, BIBLE_FORMAT)?;
    check_version(file.version)?;

    let tx = db.conn().unchecked_transaction()?;
    tx.execute(
        "INSERT INTO BibleVersions (bible_name, abbreviation, information, right_to_left) \
         VALUES (?1,?2,?3,?4)",
        params![
            file.name,
            file.abbreviation,
            file.information,
            file.right_to_left
        ],
    )?;
    let bible_id = tx.last_insert_rowid();
    let bible_id_text = bible_id.to_string();

    for book in file.books {
        tx.execute(
            "INSERT INTO BibleBooks (bible_id, id, book_name, chapter_count) VALUES (?1,?2,?3,?4)",
            params![bible_id_text, book.book_id, book.book, book.chapter_count],
        )?;
    }
    for verse in file.verses {
        tx.execute(
            "INSERT INTO BibleVerse (verse_id, bible_id, book, chapter, verse, verse_text) \
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                verse.verse_id,
                bible_id_text,
                verse.book,
                verse.chapter,
                verse.verse_number,
                verse.verse_text
            ],
        )?;
    }
    tx.commit()?;
    Ok(bible_id)
}

/// Export one theme (`theme_id = Some(id)`) or all themes to a `.rptheme` file.
pub fn export_themes(db: &Database, path: impl AsRef<Path>, theme_id: Option<i64>) -> Result<()> {
    let infos = Theme::list(db)?;
    let ids: Vec<i64> = match theme_id {
        Some(id) if infos.iter().any(|theme| theme.theme_id == id) => vec![id],
        Some(id) => return Err(RpError::InvalidData(format!("theme {id} not found"))),
        None => infos.into_iter().map(|theme| theme.theme_id).collect(),
    };

    let mut themes = Vec::with_capacity(ids.len());
    for id in ids {
        themes.push(Theme::load(db, id)?);
    }

    write_json(
        path.as_ref(),
        &ThemeFile {
            format: THEME_FORMAT.into(),
            version: FORMAT_VERSION,
            themes,
        },
    )
}

/// Import themes from a `.rptheme` file. Returns the number of imported themes.
pub fn import_themes(db: &Database, path: impl AsRef<Path>) -> Result<usize> {
    let file: ThemeFile = read_json(path.as_ref())?;
    check_format(&file.format, THEME_FORMAT)?;
    check_version(file.version)?;

    let count = file.themes.len();
    for mut theme in file.themes {
        theme.theme_id = 0;
        theme.save_new(db)?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::{BibleSession, BibleVersion};
    use crate::font::FontSpec;

    #[test]
    fn songbook_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let songbook_id = Songbook::add(&db, "Test Book", "Info").unwrap();
        let mut song = Song {
            songbook_id: songbook_id.to_string(),
            songbook_name: "Test Book".into(),
            number: 7,
            title: "First".into(),
            song_text: "Verse\n\nChorus".into(),
            background: Some(vec![1, 2, 3]),
            ..Default::default()
        };
        song.save_new(&db).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.rpsong");
        export_songbook(&db, songbook_id, &path).unwrap();
        let json = std::fs::read_to_string(&path).unwrap();
        assert!(json.contains(SONGBOOK_FORMAT));

        let target = Database::open_in_memory().unwrap();
        let imported_id = import_songbook(&target, &path).unwrap();
        let songs = Song::load_all(&target).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "First");
        assert_eq!(songs[0].background, Some(vec![1, 2, 3]));
        assert_eq!(Songbook::load_all(&target).unwrap()[0].id, imported_id);
    }

    #[test]
    fn bible_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let bible_id = {
            let conn = db.conn();
            conn.execute(
                "INSERT INTO BibleVersions (bible_name, abbreviation, information, right_to_left) \
                 VALUES ('Test', 'TST', 'Info', 0)",
                [],
            )
            .unwrap();
            let id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO BibleBooks (bible_id, id, book_name, chapter_count) \
                 VALUES (?1, 1, 'John', 1)",
                params![id.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO BibleVerse (verse_id, bible_id, book, chapter, verse, verse_text) \
                 VALUES ('1', ?1, '1', 1, 1, 'In the beginning')",
                params![id.to_string()],
            )
            .unwrap();
            id
        };

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bible.rpbible");
        export_bible(&db, bible_id, &path).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains(BIBLE_FORMAT));

        let target = Database::open_in_memory().unwrap();
        let imported_id = import_bible(&target, &path).unwrap();
        let versions = BibleVersion::load_all(&target).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].name, "Test");
        let session = BibleSession::load(&target, imported_id).unwrap().unwrap();
        assert_eq!(session.verses.len(), 1);
        assert_eq!(session.verses[0].verse_text, "In the beginning");
    }

    #[test]
    fn themes_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let mut theme = Theme::default();
        theme.name = "Test theme".into();
        theme.comments = "Comment".into();
        theme.bible.text_font = FontSpec::new("Segoe UI", 40);
        theme.passive.background = Some(vec![9, 8, 7]);
        theme.save_new(&db).unwrap();

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.rptheme");
        export_themes(&db, &path, Some(theme.theme_id)).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains(THEME_FORMAT));

        let target = Database::open_in_memory().unwrap();
        assert_eq!(import_themes(&target, &path).unwrap(), 1);
        let infos = Theme::list(&target).unwrap();
        assert_eq!(infos[0].name, "Test theme");
        let loaded = Theme::load(&target, infos[0].theme_id).unwrap();
        assert_eq!(loaded.passive.background, Some(vec![9, 8, 7]));
        assert_eq!(loaded.bible.text_font.family, "Segoe UI");
    }

    #[test]
    fn rejects_unknown_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.rpsong");
        std::fs::write(
            &path,
            r#"{"format":"something.else","version":1,"name":"X","info":"","songs":[]}"#,
        )
        .unwrap();
        let db = Database::open_in_memory().unwrap();
        assert!(import_songbook(&db, &path).is_err());
    }
}
