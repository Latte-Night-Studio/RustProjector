//! RustProjector Remote - a Rust phone application for controlling
//! RustProjector over the local network.
//!
//! The same UI compiles for Android (as a `NativeActivity` shared library),
//! for iOS (as a static library entry point) and as a desktop binary that is
//! convenient for development and for trying the phone layout on a PC.

mod app;
mod client;
mod theme;

pub use app::{run_desktop, RemoteApp};

#[cfg(target_os = "android")]
mod android_support {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

    pub fn data_dir() -> Option<PathBuf> {
        DATA_DIR.get().cloned()
    }

    pub fn run(app: winit::platform::android::activity::AndroidApp) -> eframe::Result {
        if let Some(path) = app.internal_data_path() {
            let _ = DATA_DIR.set(path);
        }
        let options = eframe::NativeOptions {
            android_app: Some(app),
            ..Default::default()
        };
        eframe::run_native(
            "RustProjector Remote",
            options,
            Box::new(|cc| Ok(Box::new(crate::RemoteApp::new(cc)))),
        )
    }
}

#[cfg(target_os = "android")]
pub(crate) fn android_data_dir() -> Option<std::path::PathBuf> {
    android_support::data_dir()
}

#[cfg(target_os = "android")]
#[no_mangle]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = android_support::run(app) {
        eprintln!("RustProjector Remote failed to start: {error}");
    }
}

/// Entry point used by iOS packaging.  The iOS application delegate is
/// supplied by the packaging project; this keeps the same Rust UI.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn rp_remote_ios_main() -> std::os::raw::c_int {
    match run_ios() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("RustProjector Remote failed to start: {error}");
            1
        }
    }
}

#[cfg(target_os = "ios")]
fn run_ios() -> eframe::Result {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: eframe::egui::ViewportBuilder::default().with_title("RustProjector Remote"),
        ..Default::default()
    };
    eframe::run_native(
        "RustProjector Remote",
        options,
        Box::new(|cc| Ok(Box::new(RemoteApp::new(cc)))),
    )
}
