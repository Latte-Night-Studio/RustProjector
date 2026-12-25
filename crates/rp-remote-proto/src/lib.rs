//! JSON protocol used between the RustProjector desktop application and the
//! RustProjector Remote phone application.
//!
//! The desktop application runs a small HTTP server on the local network.  The
//! phone polls [`RemoteState`] and sends [`RemoteCommand`] values.  Keeping the
//! types in a tiny crate without database or GUI dependencies makes it possible
//! to compile the phone client for Android and iOS.

use serde::{Deserialize, Serialize};

/// Header used to authenticate every request except `/api/ping`.
pub const CODE_HEADER: &str = "X-Remote-Code";

/// Name reported by `/api/ping` and in [`RemoteState::app`].
pub const APP_NAME: &str = "RustProjector";

/// Default TCP port of the desktop remote control server.
pub const DEFAULT_HTTP_PORT: u16 = 47654;

/// UDP port used to discover RustProjector installations on the local network.
pub const DISCOVERY_PORT: u16 = 47655;

/// Datagram sent by the phone to discover a desktop installation.
pub const DISCOVERY_REQUEST: &str = "RUSTPROJECTOR_DISCOVER_V1";

/// Live state of the projector, returned by `/api/state`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteState {
    pub app: String,
    pub version: String,
    pub projection: RemoteProjection,
    /// Installed id of the primary Bible version selected on the desktop, or
    /// zero when none is selected.  The phone watches this value so its cached
    /// book list and open chapter are refreshed when the desktop switches
    /// versions.
    pub primary_bible_id: i64,
}

/// What is currently on the projector.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteProjection {
    /// True when a presentation with at least one slide is loaded.
    pub active: bool,
    /// Source description, for example `Пісня 12 — Великий Бог`.
    pub source: String,
    /// Zero-based index of the current slide.
    pub index: usize,
    /// Number of slides in the presentation.
    pub count: usize,
    /// Label of the current slide.
    pub label: String,
    /// Labels of all slides; used for the slide list on the phone.
    pub labels: Vec<String>,
    /// True while the projector is showing a black screen.
    pub black: bool,
    /// True while the projector window is open.
    pub projector_open: bool,
    /// True when the current item is a video played by an external player.
    pub video: bool,
    /// Automatic slide advance is enabled.
    pub auto_next: bool,
    /// Delay between slides when automatic advance is enabled.
    pub slide_seconds: f32,
}

impl RemoteProjection {
    pub fn counter(&self) -> String {
        if self.count == 0 {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.index + 1, self.count)
        }
    }
}

/// Library data used to build the song, slideshow and Bible pickers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteLibrary {
    pub songs: Vec<RemoteSong>,
    pub slideshows: Vec<RemoteSlideshow>,
    pub bibles: Vec<RemoteBible>,
    /// Bible version used by the desktop for projection.  Bible browsing is
    /// limited to this version so verse ids always match.
    pub primary_bible_id: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteSong {
    pub id: i64,
    pub number: i32,
    pub title: String,
    pub book: String,
    /// Labels of the song stanzas, in projection order.
    pub slides: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteSlideshow {
    pub id: i64,
    pub name: String,
    pub info: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteBible {
    pub id: i64,
    pub name: String,
    pub abbreviation: String,
}

/// Books of the primary Bible version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteBibleBooks {
    pub version: RemoteBible,
    pub books: Vec<RemoteBibleBook>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteBibleBook {
    pub id: i32,
    pub name: String,
    pub chapters: i32,
}

/// One chapter of the primary Bible version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteBibleChapter {
    pub book_id: i32,
    pub book_name: String,
    pub chapter: i32,
    pub verses: Vec<RemoteBibleVerse>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteBibleVerse {
    /// Value passed back in [`RemoteCommand::ProjectBible`].
    pub id: String,
    pub number: i32,
    pub text: String,
}

/// Request body for `/api/bible/chapter`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteChapterRequest {
    pub book: i32,
    pub chapter: i32,
}

/// Commands accepted by `POST /api/command`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum RemoteCommand {
    Next,
    Previous,
    First,
    Last,
    Goto {
        index: usize,
    },
    SetBlack {
        value: bool,
    },
    SetProjector {
        value: bool,
    },
    Stop,
    ProjectSong {
        id: i64,
        #[serde(default)]
        index: usize,
    },
    ProjectSlideshow {
        id: i64,
        #[serde(default)]
        index: usize,
    },
    ProjectBible {
        verse_ids: String,
        #[serde(default)]
        source: String,
    },
    SetAutoAdvance {
        value: bool,
        #[serde(default)]
        seconds: f32,
    },
}

/// Response returned by most API calls.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteReply {
    pub ok: bool,
    pub error: String,
}

/// Response returned by `/api/ping`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteInfo {
    pub app: String,
    pub version: String,
}

/// Reply to [`DISCOVERY_REQUEST`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteDiscovery {
    pub app: String,
    pub version: String,
    pub port: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_wire_format() {
        let next: RemoteCommand = serde_json::from_str(r#"{"command":"next"}"#).unwrap();
        assert_eq!(next, RemoteCommand::Next);

        let goto: RemoteCommand = serde_json::from_str(r#"{"command":"goto","index":4}"#).unwrap();
        assert_eq!(goto, RemoteCommand::Goto { index: 4 });

        let song: RemoteCommand =
            serde_json::from_str(r#"{"command":"project_song","id":7}"#).unwrap();
        assert_eq!(song, RemoteCommand::ProjectSong { id: 7, index: 0 });

        let encoded = serde_json::to_string(&RemoteCommand::SetBlack { value: true }).unwrap();
        assert_eq!(encoded, r#"{"command":"set_black","value":true}"#);
    }

    #[test]
    fn counter_text() {
        let projection = RemoteProjection {
            count: 4,
            index: 1,
            ..Default::default()
        };
        assert_eq!(projection.counter(), "2 / 4");
        assert_eq!(RemoteProjection::default().counter(), "0 / 0");
    }
}
