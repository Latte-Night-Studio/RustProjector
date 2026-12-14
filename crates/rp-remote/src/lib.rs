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
    static SDK_VERSION: OnceLock<i32> = OnceLock::new();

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

    pub fn sdk_version() -> Option<i32> {
        if let Some(sdk) = SDK_VERSION.get() {
            return Some(*sdk);
        }
        let app = APP.get()?;
        // SAFETY: `vm_as_ptr` exposes the JavaVM that owns this process, and
        // the AndroidApp handle is kept alive in `APP`.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let sdk = vm
            .attach_current_thread(|env| -> jni::errors::Result<i32> {
                let result = env
                    .get_static_field(
                        jni_str!("android/os/Build$VERSION"),
                        jni_str!("SDK_INT"),
                        jni_sig!("I"),
                    )
                    .and_then(|value| value.i());
                if result.is_err() {
                    env.exception_clear();
                }
                result
            })
            .ok()?;
        let _ = SDK_VERSION.set(sdk);
        Some(sdk)
    }

    /// Window insets reserved by the status bar, navigation bar and display
    /// cutout, in physical pixels.
    ///
    /// Android can draw the app edge-to-edge, so the status and navigation
    /// bars are painted on top of the window instead of shrinking it.  The
    /// insets are clipped against the decor view's real position and size, so
    /// bars already outside the window do not add padding.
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

                // NativeActivity can draw the app edge-to-edge, so the status
                // and navigation bars are painted on top of the window.  Find
                // where the window surface actually sits on the display: the
                // decor view matches the native surface, including its position
                // and size.  `content_rect` cannot be used for this because on
                // some Android versions it describes a layout area (for example
                // below a legacy action bar) that does not match the surface
                // winit renders into, which used to erase the real top inset.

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

                // The display size is needed to tell how much of a system bar
                // lies outside the window surface.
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
                if real_width <= 0 || real_height <= 0 {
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

                let (left, top, right, bottom) = if sdk >= 30 {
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
                    let left = env
                        .get_field(&values, jni_str!("left"), jni_sig!("I"))?
                        .i()?;
                    let top = env
                        .get_field(&values, jni_str!("top"), jni_sig!("I"))?
                        .i()?;
                    let right = env
                        .get_field(&values, jni_str!("right"), jni_sig!("I"))?
                        .i()?;
                    let bottom = env
                        .get_field(&values, jni_str!("bottom"), jni_sig!("I"))?
                        .i()?;
                    (left, top, right, bottom)
                } else {
                    // `getInsets` needs API 30; the stable-inset getters work
                    // on every supported Android release.
                    let left = env
                        .call_method(
                            &insets,
                            jni_str!("getStableInsetLeft"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    let top = env
                        .call_method(&insets, jni_str!("getStableInsetTop"), jni_sig!("()I"), &[])?
                        .i()?;
                    let right = env
                        .call_method(
                            &insets,
                            jni_str!("getStableInsetRight"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    let bottom = env
                        .call_method(
                            &insets,
                            jni_str!("getStableInsetBottom"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    (left, top, right, bottom)
                };

                // Clip the system-bar insets against the window's actual screen
                // rectangle.  Bars already outside the window need no padding.
                let location = env.new_int_array(2)?;
                env.call_method(
                    &decor,
                    jni_str!("getLocationOnScreen"),
                    jni_sig!("([I)V"),
                    &[JValue::Object(&location)],
                )?;
                let mut location_values = [0i32; 2];
                env.get_int_array_region(&location, 0, &mut location_values)?;
                let decor_width = env
                    .call_method(&decor, jni_str!("getWidth"), jni_sig!("()I"), &[])?
                    .i()?;
                let decor_height = env
                    .call_method(&decor, jni_str!("getHeight"), jni_sig!("()I"), &[])?
                    .i()?;
                if decor_width <= 0 || decor_height <= 0 {
                    return Ok(None);
                }

                let window_left = location_values[0].max(0);
                let window_top = location_values[1].max(0);
                let window_right = location_values[0].saturating_add(decor_width);
                let window_bottom = location_values[1].saturating_add(decor_height);
                let space_after = (real_width - window_right).max(0);
                let space_below = (real_height - window_bottom).max(0);

                Ok(Some((
                    (left - window_left).max(0),
                    (top - window_top).max(0),
                    (right - space_after).max(0),
                    (bottom - space_below).max(0),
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

/// Android API level of the device, or `None` on desktop. Shown in the
/// connection footer so builds can be identified when testing on a phone.
#[cfg(target_os = "android")]
pub(crate) fn android_sdk_version() -> Option<i32> {
    android_support::sdk_version()
}

#[cfg(not(target_os = "android"))]
pub(crate) fn android_sdk_version() -> Option<i32> {
    None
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
