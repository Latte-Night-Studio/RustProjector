use crate::error::{Result, RpError};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

/// Name of the main RustProjector database file.
pub const DB_FILE: &str = "rustprojector.rpdb";

/// Name used by earlier builds. It is only used to find and migrate existing
/// data; new installations never create this file.
const LEGACY_DB_FILE: &str = "spData.sqlite";
const LEGACY_BACKUP_FILE: &str = "rustprojector-legacy-backup.sqlite";
const DATA_ENV: &str = "RUSTPROJECTOR_DATA";

/// Return the directory where [`DB_FILE`] should live.
///
/// The database is stored next to the executable, except when the application
/// is installed into `C:\Program Files`, in which case it uses
/// `C:\ProgramData\RustProjector`.
///
/// For development and testing the `RUSTPROJECTOR_DATA` environment variable
/// can be used to override the directory.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var(DATA_ENV) {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let exe_text = exe.to_string_lossy().to_lowercase();

    if exe_text.contains("program files") {
        if let Ok(program_data) = std::env::var("PROGRAMDATA") {
            let dir = PathBuf::from(program_data).join("RustProjector");
            if std::fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
        if let Ok(public) = std::env::var("PUBLIC") {
            let dir = PathBuf::from(public).join("RustProjector");
            if std::fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
    }

    // When launched with `cargo run` the executable lives in target/debug.
    // Prefer a database in the current working directory if one exists there,
    // otherwise keep everything next to the executable.
    let cwd = std::env::current_dir().ok();
    if let Some(cwd) = cwd {
        let cwd_db = cwd.join(DB_FILE);
        let cwd_legacy = cwd.join(LEGACY_DB_FILE);
        if (cwd_db.exists() || cwd_legacy.exists()) && !exe_dir.join(DB_FILE).exists() {
            return cwd;
        }
    }

    exe_dir
}

/// A connection to the main RustProjector database.
pub struct Database {
    conn: Connection,
    path: PathBuf,
}

impl Database {
    /// Open the database from the platform default location, creating it when
    /// necessary. Existing data from earlier builds is migrated automatically.
    pub fn open_default() -> Result<Self> {
        let dir = data_dir();
        let path = dir.join(DB_FILE);
        if !path.exists() {
            if let Some(legacy) = find_legacy_database(&dir) {
                migrate_database(&legacy, &path)?;
            }
        }
        Self::open(path)
    }

    /// Open (or create) the database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let existed = path.exists();
        let conn = Connection::open(&path)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;

        if !existed {
            create_schema(&conn)?;
        } else {
            let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            if version == 0 && !has_schema(&conn)? {
                create_schema(&conn)?;
            } else if version == 2 {
                // Version 2 databases from earlier builds are fully compatible;
                // the version bump only marks the native RustProjector format.
                conn.execute_batch("PRAGMA user_version = 3;")?;
            } else if version != crate::DB_VERSION {
                return Err(RpError::DatabaseVersion {
                    found: version,
                    expected: crate::DB_VERSION,
                });
            }
            // Make sure a partially created database is still usable.
            create_schema_if_missing(&conn)?;
        }

        Ok(Self { conn, path })
    }

    /// Open a fresh in-memory database, used by tests and the demo mode.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        create_schema(&conn)?;
        Ok(Self {
            conn,
            path: PathBuf::from(":memory:"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn transaction(&mut self) -> Result<rusqlite::Transaction<'_>> {
        Ok(self.conn.transaction()?)
    }

    /// Read a setting blob by type, e.g. `general` or `bible1`.
    pub fn setting_blob(&self, kind: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT sets FROM Settings WHERE type = ?1 LIMIT 1")?;
        let mut rows = stmt.query([kind])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get::<_, Option<String>>(0)?.unwrap_or_default()))
        } else {
            Ok(None)
        }
    }

    /// Replace a setting blob by type.
    pub fn set_setting_blob(&self, kind: &str, value: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM Settings WHERE type = ?1", [kind])?;
        self.conn.execute(
            "INSERT INTO Settings (type, sets) VALUES (?1, ?2)",
            (kind, value),
        )?;
        Ok(())
    }
}

/// Find a database created by an earlier build, if one exists.
fn find_legacy_database(data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![data_dir.join(LEGACY_DB_FILE)];
    if let Ok(program_data) = std::env::var("PROGRAMDATA") {
        candidates.push(
            PathBuf::from(program_data)
                .join("SoftProjector")
                .join(LEGACY_DB_FILE),
        );
    }
    if let Ok(public) = std::env::var("PUBLIC") {
        candidates.push(
            PathBuf::from(public)
                .join("SoftProjector")
                .join(LEGACY_DB_FILE),
        );
    }
    if let Ok(app_data) = std::env::var("APPDATA") {
        candidates.push(
            PathBuf::from(app_data)
                .join("SoftProjector")
                .join(LEGACY_DB_FILE),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Copy an existing database into the new native database file, then keep the
/// old file as a clearly named backup.
fn migrate_database(source: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let source_conn = Connection::open(source)?;
    source_conn.busy_timeout(std::time::Duration::from_secs(10))?;
    let target_text = target.to_string_lossy().to_string();
    let vacuum = source_conn.execute("VACUUM INTO ?1", params![target_text]);
    drop(source_conn);

    if vacuum.is_err() {
        // `VACUUM INTO` is the safest way to include data from a WAL. Fall
        // back to a plain copy for old or unusual database files.
        let bytes = std::fs::read(source)?;
        if !bytes.starts_with(b"SQLite format 3\0") {
            return Err(RpError::InvalidData(
                "the existing data file is not a SQLite database".into(),
            ));
        }
        let _ = std::fs::remove_file(target);
        std::fs::copy(source, target)?;
        for suffix in ["-wal", "-shm"] {
            let from = PathBuf::from(format!("{}{suffix}", source.display()));
            if from.exists() {
                let to = PathBuf::from(format!("{}{suffix}", target.display()));
                let _ = std::fs::copy(from, to);
            }
        }
    }

    let backup = target.with_file_name(LEGACY_BACKUP_FILE);
    if backup.exists() {
        let _ = std::fs::remove_file(&backup);
    }
    if std::fs::rename(source, &backup).is_err() {
        let _ = std::fs::copy(source, &backup);
        let _ = std::fs::remove_file(source);
    }
    for suffix in ["-wal", "-shm"] {
        let path = PathBuf::from(format!("{}{suffix}", source.display()));
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

fn has_schema(conn: &Connection) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'Songs'",
        [],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// Create the complete RustProjector schema.
pub fn create_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA user_version = 3;
        CREATE TABLE IF NOT EXISTS 'Announcements' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL  UNIQUE , 'title' TEXT, 'text' TEXT, 'usePrivate' BOOL, 'useAuto' BOOL, 'loop' BOOL, 'slideTime' INTEGER, 'useBackground' BOOL, 'backgoundPath' TEXT, 'font' TEXT, 'color' TEXT, 'alignment' TEXT);
        CREATE TABLE IF NOT EXISTS 'BibleBooks' ('bible_id' INTEGER, 'id' INTEGER, 'book_name' TEXT, 'chapter_count' INTEGER DEFAULT 0);
        CREATE TABLE IF NOT EXISTS 'BibleVerse' ('verse_id' TEXT, 'bible_id' TEXT, 'book' TEXT, 'chapter' INTEGER, 'verse' INTEGER, 'verse_text' TEXT);
        CREATE TABLE IF NOT EXISTS 'BibleVersions' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL, 'bible_name' TEXT, 'abbreviation' TEXT, 'information' TEXT, 'right_to_left' INTEGER DEFAULT 0);
        CREATE TABLE IF NOT EXISTS 'Media' ('long_path' TEXT, 'short_path' TEXT);
        CREATE TABLE IF NOT EXISTS 'Settings' ('type' TEXT, 'sets' TEXT);
        CREATE TABLE IF NOT EXISTS 'SlideShows' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL , 'name' TEXT, 'info' TEXT);
        CREATE TABLE IF NOT EXISTS 'Slides' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL , 'ss_id' INTEGER, 'p_order' INTEGER, 'name' TEXT, 'path' TEXT, 'pix' BLOB, 'pix_small' BLOB, 'pix_prev' BLOB);
        CREATE TABLE IF NOT EXISTS 'Songbooks' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL , 'name' TEXT, 'info' TEXT);
        CREATE TABLE IF NOT EXISTS 'Songs' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL , 'songbook_id' INTEGER, 'number' INTEGER, 'title' TEXT, 'category' INTEGER DEFAULT 0, 'tune' TEXT, 'words' TEXT, 'music' TEXT, 'song_text' TEXT, 'notes' TEXT, 'use_private' BOOL, 'alignment_v' INTEGER, 'alignment_h' INTEGER, 'color' INTEGER, 'font' TEXT, 'info_color' INTEGER, 'info_font' TEXT, 'ending_color' INTEGER, 'ending_font' TEXT, 'use_background' BOOL, 'background_name' TEXT, 'background' BLOB, 'count' INTEGER DEFAULT 0, 'date' TEXT);
        CREATE TABLE IF NOT EXISTS 'ThemeAnnounce' ('theme_id' INTEGER, 'disp' INTEGER, 'use_shadow' BOOL, 'use_fading' BOOL, 'use_blur_shadow' BOOL, 'use_background' BOOL, 'background_name' TEXT, 'background' BLOB, 'text_font' TEXT, 'text_color' INTEGER, 'text_align_v' INTEGER, 'text_align_h' INTEGER, 'use_disp_2' BOOL);
        CREATE TABLE IF NOT EXISTS 'ThemeBible' ('theme_id' INTEGER, 'disp' INTEGER, 'use_shadow' BOOL, 'use_fading' BOOL, 'use_blur_shadow' BOOL, 'use_background' BOOL, 'background_name' TEXT, 'background' BLOB, 'text_font' TEXT, 'text_color' INTEGER, 'text_align_v' INTEGER, 'text_align_h' INTEGER, 'caption_font' TEXT, 'caption_color' INTEGER, 'caption_align' INTEGER, 'caption_position' INTEGER, 'use_abbr' BOOL, 'screen_use' INTEGER, 'screen_position' INTEGER, 'use_disp_2' BOOL);
        CREATE TABLE IF NOT EXISTS 'ThemePassive' ('theme_id' INTEGER, 'disp' INTEGER, 'use_background' BOOL, 'background_name' TEXT, 'background' BLOB, 'use_disp_2' BOOL);
        CREATE TABLE IF NOT EXISTS 'ThemeSong' ('theme_id' INTEGER, 'disp' INTEGER, 'use_shadow' BOOL, 'use_fading' BOOL, 'use_blur_shadow' BOOL, 'show_stanza_title' BOOL, 'show_key' BOOL, 'show_number' BOOL, 'info_color' INTEGER, 'info_font' TEXT, 'info_align' INTEGER, 'show_song_ending' BOOL, 'ending_color' INTEGER, 'ending_font' TEXT, 'ending_type' INTEGER, 'ending_position' INTEGER, 'use_background' BOOL, 'background_name' TEXT, 'background' BLOB, 'text_font' TEXT, 'text_color' INTEGER, 'text_align_v' INTEGER, 'text_align_h' INTEGER, 'screen_use' INTEGER, 'screen_position' INTEGER, 'use_disp_2' BOOL);
        CREATE TABLE IF NOT EXISTS 'Themes' ('id' INTEGER PRIMARY KEY  AUTOINCREMENT  NOT NULL , 'name' TEXT, 'comment' TEXT);
        CREATE INDEX IF NOT EXISTS idx_songs_songbook ON Songs(songbook_id);
        CREATE INDEX IF NOT EXISTS idx_verse_bible ON BibleVerse(bible_id, book, chapter);
        CREATE INDEX IF NOT EXISTS idx_books_bible ON BibleBooks(bible_id);
        "#,
    )?;
    Ok(())
}

fn create_schema_if_missing(conn: &Connection) -> Result<()> {
    if !has_schema(conn)? {
        create_schema(conn)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema() {
        let db = Database::open_in_memory().unwrap();
        let count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(count >= 15);
        let version: i64 = db
            .conn()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::DB_VERSION);
    }

    #[test]
    fn upgrades_version_two_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE);
        let db = Database::open(&path).unwrap();
        db.conn().execute_batch("PRAGMA user_version = 2;").unwrap();
        drop(db);

        let db = Database::open(&path).unwrap();
        let version: i64 = db
            .conn()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::DB_VERSION);
    }

    #[test]
    fn migrates_legacy_database() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join(LEGACY_DB_FILE);
        let db = Database::open(&legacy).unwrap();
        db.conn()
            .execute(
                "INSERT INTO Songbooks (name, info) VALUES ('Test', 'Info')",
                [],
            )
            .unwrap();
        db.conn().execute_batch("PRAGMA user_version = 2;").unwrap();
        drop(db);

        let target = dir.path().join(DB_FILE);
        migrate_database(&legacy, &target).unwrap();
        assert!(!legacy.exists());
        assert!(dir.path().join(LEGACY_BACKUP_FILE).exists());

        let db = Database::open(&target).unwrap();
        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM Songbooks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }
}
