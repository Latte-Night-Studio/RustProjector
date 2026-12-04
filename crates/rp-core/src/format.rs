use crate::error::{Result, RpError};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::path::Path;

/// Version of the native JSON file formats.
pub const FORMAT_VERSION: u32 = 1;

pub const SONGBOOK_FORMAT: &str = "rustprojector.songbook";
pub const BIBLE_FORMAT: &str = "rustprojector.bible";
pub const THEME_FORMAT: &str = "rustprojector.theme";
pub const SCHEDULE_FORMAT: &str = "rustprojector.schedule";

pub const SONGBOOK_EXTENSION: &str = "rpsong";
pub const BIBLE_EXTENSION: &str = "rpbible";
pub const THEME_EXTENSION: &str = "rptheme";
pub const SCHEDULE_EXTENSION: &str = "rpschedule";

pub(crate) fn check_format(found: &str, expected: &str) -> Result<()> {
    if found == expected {
        Ok(())
    } else {
        Err(RpError::InvalidData(format!(
            "unsupported file format \"{found}\" (expected \"{expected}\")"
        )))
    }
}

pub(crate) fn check_version(version: u32) -> Result<()> {
    if version == FORMAT_VERSION {
        Ok(())
    } else {
        Err(RpError::InvalidData(format!(
            "unsupported file version {version} (expected {FORMAT_VERSION})"
        )))
    }
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let file = std::fs::File::open(path)?;
    let reader = std::io::BufReader::new(file);
    Ok(serde_json::from_reader(reader)?)
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = std::fs::File::create(path)?;
    let mut writer = std::io::BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, value)?;
    writer.flush()?;
    Ok(())
}
