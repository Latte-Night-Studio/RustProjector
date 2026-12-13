//! Core library of RustProjector.
//!
//! The library is intentionally GUI independent. It implements the
//! RustProjector SQLite schema, data models, song/announcement stanza
//! formatting, Bible lookups, themes, settings, schedules and the native
//! JSON-based file formats.

mod base64_serde;
mod format;

pub mod announcement;
pub mod bible;
pub mod color;
pub mod database;
pub mod error;
pub mod font;
pub mod import_export;
pub mod media;
pub mod schedule;
pub mod settings;
pub mod slideshow;
pub mod song;
pub mod theme;

pub use announcement::{AnnounceSlide, Announcement};
pub use bible::{
    BibleBook, BibleHistory, BibleSearch, BibleSession, BibleVerse, BibleVersion, Verse,
};
pub use color::RgbColor;
pub use database::{data_dir, Database};
pub use error::{Result, RpError};
pub use font::FontSpec;
pub use format::{
    BIBLE_EXTENSION, BIBLE_FORMAT, FORMAT_VERSION, SCHEDULE_EXTENSION, SCHEDULE_FORMAT,
    SONGBOOK_EXTENSION, SONGBOOK_FORMAT, THEME_EXTENSION, THEME_FORMAT,
};
pub use media::MediaItem;
pub use schedule::{ScheduleItem, ScheduleKind};
pub use settings::{
    BibleVersionSettings, DisplayControlsSettings, GeneralSettings, RemoteSettings, Settings,
    SlideShowSettings,
};
pub use slideshow::{SlideShow, SlideShowInfo, SlideShowItem};
pub use song::{
    category_name_uk, song_blocks, song_blocks_to_text, stanza_marker, Song, SongBlock, Songbook,
    Stanza, StanzaKind, CATEGORIES, CATEGORIES_UK,
};
pub use theme::{AnnounceSettings, BibleSettings, PassiveSettings, SongSettings, Theme, ThemeInfo};

/// The database schema version understood by RustProjector.
pub const DB_VERSION: i64 = 3;

/// Version string shown by the application.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
