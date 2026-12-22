//! Segoe Fluent Icons with a portable fallback.
//!
//! Windows 11 uses the Fluent icon font throughout its Settings app.  We load
//! the same font as a private family so navigation and setting rows look like
//! the reference; other platforms fall back to ordinary Unicode symbols.

use eframe::egui::{self, FontFamily, FontId, RichText};
use std::sync::atomic::{AtomicBool, Ordering};

/// Font family name used for Fluent glyphs.
pub const FAMILY: &str = "fluent-icons";

static AVAILABLE: AtomicBool = AtomicBool::new(false);

/// A glyph with a Fluent variant and a portable fallback.
#[derive(Clone, Copy)]
pub struct Icon {
    fluent: &'static str,
    fallback: &'static str,
}

impl Icon {
    const fn new(fluent: &'static str, fallback: &'static str) -> Self {
        Self { fluent, fallback }
    }

    /// The glyph to draw for the current platform.
    pub fn glyph(self) -> &'static str {
        if AVAILABLE.load(Ordering::Relaxed) {
            self.fluent
        } else {
            self.fallback
        }
    }

    /// Font that can render [`Self::glyph`].
    pub fn font(self, size: f32) -> FontId {
        if AVAILABLE.load(Ordering::Relaxed) {
            FontId::new(size, FontFamily::Name(FAMILY.into()))
        } else {
            FontId::proportional(size)
        }
    }

    /// Rich text using the icon font.
    pub fn rich(self, size: f32) -> RichText {
        RichText::new(self.glyph()).font(self.font(size))
    }
}

/// Add the Fluent icon font to `fonts` when it is installed.
pub fn add_to(fonts: &mut egui::FontDefinitions) {
    let candidates = [
        "C:\\Windows\\Fonts\\SegoeIcons.ttf",
        "C:\\Windows\\Fonts\\segmdl2.ttf",
    ];
    let Some(data) = candidates.iter().find_map(|path| std::fs::read(path).ok()) else {
        return;
    };
    let name = FAMILY.to_owned();
    fonts.font_data.insert(
        name.clone(),
        std::sync::Arc::new(egui::FontData::from_owned(data)),
    );
    fonts
        .families
        .insert(FontFamily::Name(FAMILY.into()), vec![name]);
    AVAILABLE.store(true, Ordering::Relaxed);
}

pub const SETTINGS: Icon = Icon::new("\u{e713}", "⚙");
pub const DISPLAY: Icon = Icon::new("\u{e7f4}", "🖥");
pub const LIBRARY: Icon = Icon::new("\u{e8f1}", "📚");
pub const SLIDESHOW: Icon = Icon::new("\u{e786}", "🖼");
pub const PHONE: Icon = Icon::new("\u{e8ea}", "📱");
pub const UPDATE: Icon = Icon::new("\u{e895}", "⟳");
pub const INFO: Icon = Icon::new("\u{e946}", "ℹ");
pub const SEARCH: Icon = Icon::new("\u{e721}", "🔍");
pub const COLOR: Icon = Icon::new("\u{e790}", "🎨");
pub const MUSIC: Icon = Icon::new("\u{ec4f}", "♪");
pub const MEGAPHONE: Icon = Icon::new("\u{e789}", "📢");
pub const CALENDAR: Icon = Icon::new("\u{e787}", "📅");
pub const CHEVRON_LEFT: Icon = Icon::new("\u{e76b}", "‹");
pub const CHEVRON_RIGHT: Icon = Icon::new("\u{e76c}", "›");
pub const BRIGHTNESS: Icon = Icon::new("\u{e706}", "☀");
pub const PIN: Icon = Icon::new("\u{e840}", "📌");
pub const REFRESH: Icon = Icon::new("\u{e72c}", "↻");
pub const PHOTO: Icon = Icon::new("\u{e91b}", "🖼");
pub const PAGE: Icon = Icon::new("\u{e7c3}", "📄");
pub const DOCUMENT: Icon = Icon::new("\u{e8a5}", "📄");
pub const FOLDER: Icon = Icon::new("\u{e8b7}", "📁");
pub const LINK: Icon = Icon::new("\u{e71b}", "🔗");
pub const CHECK: Icon = Icon::new("\u{e73e}", "✓");
pub const PLAY: Icon = Icon::new("\u{e768}", "▶");
pub const STOP: Icon = Icon::new("\u{e71a}", "■");
pub const ADD: Icon = Icon::new("\u{e710}", "＋");
pub const DELETE: Icon = Icon::new("\u{e74d}", "🗑");
pub const EDIT: Icon = Icon::new("\u{e70f}", "✎");
pub const SAVE: Icon = Icon::new("\u{e74e}", "💾");
pub const DOWNLOAD: Icon = Icon::new("\u{e896}", "↓");
pub const UPLOAD: Icon = Icon::new("\u{e898}", "↑");
pub const GLOBE: Icon = Icon::new("\u{e909}", "🌐");
pub const MORE: Icon = Icon::new("\u{e712}", "⋯");
pub const CLOSE: Icon = Icon::new("\u{e711}", "✕");
pub const FULLSCREEN: Icon = Icon::new("\u{e740}", "⛶");
pub const FOLDER_OPEN: Icon = Icon::new("\u{e838}", "📂");
pub const VIDEO: Icon = Icon::new("\u{e714}", "🎞");
pub const COPY: Icon = Icon::new("\u{e8c8}", "⧉");
pub const CHEVRON_DOWN: Icon = Icon::new("\u{e70d}", "▾");
pub const CHEVRON_UP: Icon = Icon::new("\u{e70e}", "▴");
