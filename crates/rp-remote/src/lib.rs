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

    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str, JavaVM};
    use winit::platform::android::activity::AndroidApp;

    /// `WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()`.
    /// The constants are stable public API values and avoid calling two more
    /// Java methods for every query.
    const SYSTEM_BARS_OR_CUTOUT: i32 = 7 | 128;

    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
    static APP: OnceLock<AndroidApp> = OnceLock::new();

    pub fn data_dir() -> Option<PathBuf> {
        DATA_DIR.get().cloned()
    }

    pub fn run(app: AndroidApp) -> eframe::Result {
        if let Some(path) = app.internal_data_path() {
            let _ = DATA_DIR.set(path);
        }
        let _ = APP.set(app.clone());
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

    /// Window insets reserved by the status bar, navigation bar and display
    /// cutout, in physical pixels.
    ///
    /// Android 15 draws apps targeting SDK 35 edge-to-edge, which means the
    /// system bars are painted on top of the native window instead of shrinking
    /// it.  `AndroidApp::content_rect` cannot help here because NativeActivity
    /// reports the full content view; the real insets come from `WindowInsets`.
    /// The window is only padded when it really covers the whole display, so
    /// older releases and multi-window modes that already fit the content
    /// between the bars are left untouched.
    pub fn safe_area() -> (i32, i32, i32, i32) {
        let Some(app) = APP.get() else {
            return (0, 0, 0, 0);
        };
        // SAFETY: `vm_as_ptr` exposes the JavaVM that owns this process, and the
        // AndroidApp handle is kept alive in `APP` for the lifetime of the UI.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        vm.attach_current_thread(|env| -> jni::errors::Result<Option<(i32, i32, i32, i32)>> {
            let result = (|| {
                let sdk = env
                    .get_static_field(
                        jni_str!("android/os/Build$VERSION"),
                        jni_str!("SDK_INT"),
                        jni_sig!("I"),
                    )?
                    .i()?;
                if sdk < 35 {
                    return Ok(None);
                }

                let raw_activity = app.activity_as_ptr() as jni::sys::jobject;
                // SAFETY: activity_as_ptr returns a JNI global reference
                // owned by AndroidApp, which outlives this call.
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw_activity)? };

                let window = env
                    .call_method(
                        activity.as_ref(),
                        jni_str!("getWindow"),
                        jni_sig!("()Landroid/view/Window;"),
                        &[],
                    )?
                    .l()?;
                if window.is_null() {
                    return Ok(None);
                }

                let decor = env
                    .call_method(
                        &window,
                        jni_str!("getDecorView"),
                        jni_sig!("()Landroid/view/View;"),
                        &[],
                    )?
                    .l()?;
                if decor.is_null() {
                    return Ok(None);
                }

                // Only edge-to-edge windows cover the full display.  If the
                // system already fitted the window between the bars, adding
                // their height here would leave a double gap.
                let window_manager = env
                    .call_method(
                        activity.as_ref(),
                        jni_str!("getWindowManager"),
                        jni_sig!("()Landroid/view/WindowManager;"),
                        &[],
                    )?
                    .l()?;
                let display = env
                    .call_method(
                        &window_manager,
                        jni_str!("getDefaultDisplay"),
                        jni_sig!("()Landroid/view/Display;"),
                        &[],
                    )?
                    .l()?;
                let real_size =
                    env.new_object(jni_str!("android/graphics/Point"), jni_sig!("()V"), &[])?;
                env.call_method(
                    &display,
                    jni_str!("getRealSize"),
                    jni_sig!("(Landroid/graphics/Point;)V"),
                    &[JValue::Object(&real_size)],
                )?;
                let real_width = env
                    .get_field(&real_size, jni_str!("x"), jni_sig!("I"))?
                    .i()?;
                let real_height = env
                    .get_field(&real_size, jni_str!("y"), jni_sig!("I"))?
                    .i()?;
                let decor_width = env
                    .call_method(&decor, jni_str!("getWidth"), jni_sig!("()I"), &[])?
                    .i()?;
                let decor_height = env
                    .call_method(&decor, jni_str!("getHeight"), jni_sig!("()I"), &[])?
                    .i()?;
                if decor_width + 4 < real_width || decor_height + 4 < real_height {
                    return Ok(None);
                }

                let insets = env
                    .call_method(
                        &decor,
                        jni_str!("getRootWindowInsets"),
                        jni_sig!("()Landroid/view/WindowInsets;"),
                        &[],
                    )?
                    .l()?;
                if insets.is_null() {
                    return Ok(None);
                }

                let values = env
                    .call_method(
                        &insets,
                        jni_str!("getInsets"),
                        jni_sig!("(I)Landroid/graphics/Insets;"),
                        &[JValue::Int(SYSTEM_BARS_OR_CUTOUT)],
                    )?
                    .l()?;
                if values.is_null() {
                    return Ok(None);
                }

                let mut read = |name| -> jni::errors::Result<i32> {
                    env.get_field(&values, name, jni_sig!("I"))?.i()
                };
                Ok(Some((
                    read(jni_str!("left"))?,
                    read(jni_str!("top"))?,
                    read(jni_str!("right"))?,
                    read(jni_str!("bottom"))?,
                )))
            })();

            if result.is_err() {
                // Do not leave a pending Java exception behind; JNI calls
                // on the next frame would all fail.
                env.exception_clear();
            }
            result
        })
        .ok()
        .flatten()
        .unwrap_or((0, 0, 0, 0))
    }
}

/// Safe-area insets in physical pixels.  Only Android currently reports real
/// values; on desktop the window is already laid out between the system bars.
#[cfg(target_os = "android")]
pub(crate) fn safe_area_insets() -> (i32, i32, i32, i32) {
    android_support::safe_area()
}

#[cfg(not(target_os = "android"))]
pub(crate) fn safe_area_insets() -> (i32, i32, i32, i32) {
    (0, 0, 0, 0)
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
