//! Service schedule and its native `.rpschedule` JSON format.

use crate::announcement::Announcement;
use crate::bible::BibleHistory;
use crate::error::Result;
use crate::format::{
    check_format, check_version, read_json, write_json, FORMAT_VERSION, SCHEDULE_FORMAT,
};
use crate::media::MediaItem;
use crate::slideshow::SlideShow;
use crate::song::Song;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A single entry of the projection schedule.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleItem {
    /// Database id when the schedule has been saved, `-1` for new entries.
    #[serde(skip_serializing, default)]
    pub scid: i64,
    pub name: String,
    pub kind: ScheduleKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum ScheduleKind {
    Bible(BibleHistory),
    Song(Song),
    SlideShow(SlideShow),
    Media(MediaItem),
    Announce(Announcement),
}

impl Default for ScheduleKind {
    fn default() -> Self {
        Self::Bible(BibleHistory::default())
    }
}

#[derive(Serialize, Deserialize)]
struct ScheduleFile {
    format: String,
    version: u32,
    #[serde(default)]
    items: Vec<ScheduleItem>,
}

impl ScheduleItem {
    pub fn stype(&self) -> &'static str {
        match self.kind {
            ScheduleKind::Bible(_) => "bible",
            ScheduleKind::Song(_) => "song",
            ScheduleKind::SlideShow(_) => "slideshow",
            ScheduleKind::Media(_) => "media",
            ScheduleKind::Announce(_) => "announce",
        }
    }

    pub fn from_bible(history: BibleHistory) -> Self {
        let name = history.caption.clone();
        Self {
            scid: -1,
            name,
            kind: ScheduleKind::Bible(history),
        }
    }

    pub fn from_song(song: Song) -> Self {
        let name = format!("{} - {}", song.number, song.title);
        Self {
            scid: -1,
            name,
            kind: ScheduleKind::Song(song),
        }
    }

    pub fn from_slideshow(show: SlideShow) -> Self {
        let name = show.name.clone();
        Self {
            scid: -1,
            name,
            kind: ScheduleKind::SlideShow(show),
        }
    }

    pub fn from_media(media: MediaItem) -> Self {
        let name = media.short_path.clone();
        Self {
            scid: -1,
            name,
            kind: ScheduleKind::Media(media),
        }
    }

    pub fn from_announcement(announcement: Announcement) -> Self {
        let name = announcement.title.clone();
        Self {
            scid: -1,
            name,
            kind: ScheduleKind::Announce(announcement),
        }
    }
}

/// Save a schedule to a `.rpschedule` JSON file.
pub fn save_schedule(path: impl AsRef<Path>, schedule: &mut [ScheduleItem]) -> Result<()> {
    let file = ScheduleFile {
        format: SCHEDULE_FORMAT.into(),
        version: FORMAT_VERSION,
        items: schedule.to_vec(),
    };
    write_json(path.as_ref(), &file)?;
    for item in schedule {
        item.scid = -1;
    }
    Ok(())
}

/// Read a `.rpschedule` schedule file.
pub fn open_schedule(path: impl AsRef<Path>) -> Result<Vec<ScheduleItem>> {
    let file: ScheduleFile = read_json(path.as_ref())?;
    check_format(&file.format, SCHEDULE_FORMAT)?;
    check_version(file.version)?;
    let mut items = file.items;
    for (index, item) in items.iter_mut().enumerate() {
        item.scid = index as i64 + 1;
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.rpschedule");
        let mut items = vec![
            ScheduleItem::from_bible(BibleHistory {
                verse_ids: "1,2".into(),
                caption: "John 3:16-17".into(),
                caption_long: "John 3:16-17 (KJV)".into(),
            }),
            ScheduleItem::from_song(Song {
                title: "Amazing Grace".into(),
                number: 5,
                ..Default::default()
            }),
        ];
        save_schedule(&path, &mut items).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(SCHEDULE_FORMAT));
        let loaded = open_schedule(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "John 3:16-17");
        assert!(matches!(loaded[1].kind, ScheduleKind::Song(_)));
    }
}
