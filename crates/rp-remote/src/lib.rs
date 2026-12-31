//! RustProjector Remote - a Rust phone application for controlling
//! RustProjector over the local network.
//!
//! The same UI compiles for Android (as a `NativeActivity` shared library)
//! and as a desktop binary that is convenient for development and for trying
//! the phone layout on a PC.

mod app;
mod client;
mod theme;
mod updater;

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

    /// Application id from `[package.metadata.android]` in `Cargo.toml`.
    const PACKAGE_NAME: &str = "org.rustprojector.remote";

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

    /// Install a downloaded update APK through Android's package installer.
    pub fn install_update(path: &std::path::Path) -> Result<(), String> {
        let bytes = std::fs::read(path)
            .map_err(|error| format!("Не вдалося прочитати оновлення: {error}"))?;
        let Some(app) = APP.get() else {
            return Err("Android ще не готовий до встановлення оновлення.".to_string());
        };
        // SAFETY: `vm_as_ptr` exposes the JavaVM that owns this process, and
        // the AndroidApp handle is kept alive in `APP`.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let result = vm
            .attach_current_thread(|env| -> jni::errors::Result<Result<(), String>> {
                let result = install_session(env, app, &bytes);
                if result.is_err() {
                    if env.exception_check() {
                        env.exception_describe();
                    }
                    env.exception_clear();
                }
                Ok(result)
            })
            .map_err(|error| format!("Помилка Android при встановленні: {error}"))?;
        result
    }

    fn install_session(env: &mut jni::Env, app: &AndroidApp, bytes: &[u8]) -> Result<(), String> {
        match install_session_jni(env, app, bytes) {
            Ok(result) => result,
            Err(error) => Err(format!(
                "Не вдалося підготувати встановлення оновлення: {error}"
            )),
        }
    }

    fn install_session_jni(
        env: &mut jni::Env,
        app: &AndroidApp,
        bytes: &[u8],
    ) -> jni::errors::Result<Result<(), String>> {
        let raw_activity = app.activity_as_ptr() as jni::sys::jobject;
        // SAFETY: activity_as_ptr returns a JNI global reference owned by
        // AndroidApp, which outlives this call.
        let activity = unsafe { env.as_cast_raw::<JObject>(&raw_activity)? };

        let sdk = env
            .get_static_field(
                jni_str!("android/os/Build$VERSION"),
                jni_str!("SDK_INT"),
                jni_sig!("I"),
            )?
            .i()?;
        let package_manager = env
            .call_method(
                activity.as_ref(),
                jni_str!("getPackageManager"),
                jni_sig!("()Landroid/content/pm/PackageManager;"),
                &[],
            )?
            .l()?;

        if sdk >= 26 {
            let allowed = env
                .call_method(
                    &package_manager,
                    jni_str!("canRequestPackageInstalls"),
                    jni_sig!("()Z"),
                    &[],
                )?
                .z()?;
            if !allowed {
                open_unknown_sources_settings(env, activity.as_ref())?;
                return Ok(Err(
                    "Дозвольте встановлення оновлень для RustProjector Remote у налаштуваннях і натисніть «Встановити» ще раз."
                        .to_string(),
                ));
            }
        }

        let installer = env
            .call_method(
                &package_manager,
                jni_str!("getPackageInstaller"),
                jni_sig!("()Landroid/content/pm/PackageInstaller;"),
                &[],
            )?
            .l()?;
        let mode = env
            .get_static_field(
                jni_str!("android/content/pm/PackageInstaller$SessionParams"),
                jni_str!("MODE_FULL_INSTALL"),
                jni_sig!("I"),
            )?
            .i()?;
        let params = env.new_object(
            jni_str!("android/content/pm/PackageInstaller$SessionParams"),
            jni_sig!("(I)V"),
            &[JValue::Int(mode)],
        )?;
        env.call_method(
            &params,
            jni_str!("setSize"),
            jni_sig!("(J)V"),
            &[JValue::Long(bytes.len() as i64)],
        )?;
        let session_id = env
            .call_method(
                &installer,
                jni_str!("createSession"),
                jni_sig!("(Landroid/content/pm/PackageInstaller$SessionParams;)I"),
                &[JValue::Object(&params)],
            )?
            .i()?;
        let session = env
            .call_method(
                &installer,
                jni_str!("openSession"),
                jni_sig!("(I)Landroid/content/pm/PackageInstaller$Session;"),
                &[JValue::Int(session_id)],
            )?
            .l()?;

        if let Err(error) = write_session(env, &session, bytes) {
            if env.exception_check() {
                env.exception_describe();
            }
            env.exception_clear();
            let _ = env.call_method(&session, jni_str!("abandon"), jni_sig!("()V"), &[]);
            return Err(error);
        }

        let commit_result: jni::errors::Result<()> = (|| {
            let action = env.new_string("org.rustprojector.remote.action.INSTALL_RESULT")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&action)],
            )?;
            let package = env.new_string(PACKAGE_NAME)?;
            env.call_method(
                &intent,
                jni_str!("setPackage"),
                jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                &[JValue::Object(&package)],
            )?;
            // FLAG_UPDATE_CURRENT | FLAG_MUTABLE |
            // FLAG_ALLOW_UNSAFE_IMPLICIT_INTENT.  PackageInstaller requires a
            // mutable PendingIntent for the commit result, and the explicit
            // opt-in keeps Android 14+ from rejecting the package-scoped
            // broadcast intent.
            let flags = 0x0800_0000i32 | 0x0200_0000i32 | 0x0100_0000i32;
            let pending = env
                .call_static_method(
                    jni_str!("android/app/PendingIntent"),
                    jni_str!("getBroadcast"),
                    jni_sig!(
                        "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"
                    ),
                    &[
                        JValue::Object(activity.as_ref()),
                        JValue::Int(0),
                        JValue::Object(&intent),
                        JValue::Int(flags),
                    ],
                )?
                .l()?;
            let sender = env
                .call_method(
                    &pending,
                    jni_str!("getIntentSender"),
                    jni_sig!("()Landroid/content/IntentSender;"),
                    &[],
                )?
                .l()?;
            env.call_method(
                &session,
                jni_str!("commit"),
                jni_sig!("(Landroid/content/IntentSender;)V"),
                &[JValue::Object(&sender)],
            )?;
            Ok(())
        })();
        if let Err(error) = commit_result {
            if env.exception_check() {
                env.exception_describe();
            }
            env.exception_clear();
            let _ = env.call_method(&session, jni_str!("abandon"), jni_sig!("()V"), &[]);
            return Err(error);
        }
        env.call_method(&session, jni_str!("close"), jni_sig!("()V"), &[])?;
        launch_install_confirm(env, activity.as_ref(), &package_manager, session_id)?;
        Ok(Ok(()))
    }

    /// Open the system confirmation screen for a committed update session.
    ///
    /// PackageInstaller delivers the confirmation intent to the status
    /// receiver.  The app has no manifest broadcast receiver, so it resolves
    /// and starts that same system intent directly for the committed session.
    fn launch_install_confirm(
        env: &mut jni::Env,
        activity: &JObject,
        package_manager: &JObject,
        session_id: i32,
    ) -> jni::errors::Result<()> {
        let action = env.new_string("android.content.pm.action.CONFIRM_INSTALL")?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&action)],
        )?;
        // FLAG_ACTIVITY_NEW_TASK
        env.call_method(
            &intent,
            jni_str!("addFlags"),
            jni_sig!("(I)Landroid/content/Intent;"),
            &[JValue::Int(0x1000_0000)],
        )?;
        let extra = env.new_string("android.content.pm.extra.SESSION_ID")?;
        env.call_method(
            &intent,
            jni_str!("putExtra"),
            jni_sig!("(Ljava/lang/String;I)Landroid/content/Intent;"),
            &[JValue::Object(&extra), JValue::Int(session_id)],
        )?;

        let resolved = env
            .call_method(
                package_manager,
                jni_str!("resolveActivity"),
                jni_sig!("(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;"),
                &[JValue::Object(&intent), JValue::Int(0)],
            )?
            .l()?;
        if !resolved.is_null() {
            let activity_info = env
                .get_field(
                    &resolved,
                    jni_str!("activityInfo"),
                    jni_sig!("Landroid/content/pm/ActivityInfo;"),
                )?
                .l()?;
            if !activity_info.is_null() {
                let package_name = env
                    .get_field(
                        &activity_info,
                        jni_str!("packageName"),
                        jni_sig!("Ljava/lang/String;"),
                    )?
                    .l()?;
                let class_name = env
                    .get_field(
                        &activity_info,
                        jni_str!("name"),
                        jni_sig!("Ljava/lang/String;"),
                    )?
                    .l()?;
                env.call_method(
                    &intent,
                    jni_str!("setClassName"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&package_name), JValue::Object(&class_name)],
                )?;
            }
        }

        env.call_method(
            activity,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    }

    fn write_session(
        env: &mut jni::Env,
        session: &JObject,
        bytes: &[u8],
    ) -> jni::errors::Result<()> {
        let name = env.new_string("base.apk")?;
        let stream = env
            .call_method(
                session,
                jni_str!("openWrite"),
                jni_sig!("(Ljava/lang/String;JJ)Ljava/io/OutputStream;"),
                &[
                    JValue::Object(&name),
                    JValue::Long(0),
                    JValue::Long(bytes.len() as i64),
                ],
            )?
            .l()?;
        let result: jni::errors::Result<()> = (|| {
            for chunk in bytes.chunks(64 * 1024) {
                let array = env.byte_array_from_slice(chunk)?;
                let written = env.call_method(
                    &stream,
                    jni_str!("write"),
                    jni_sig!("([B)V"),
                    &[JValue::Object(&array)],
                );
                let _ = env.delete_local_ref(array);
                written?;
            }
            env.call_method(&stream, jni_str!("flush"), jni_sig!("()V"), &[])?;
            env.call_method(
                session,
                jni_str!("fsync"),
                jni_sig!("(Ljava/io/OutputStream;)V"),
                &[JValue::Object(&stream)],
            )?;
            env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
            Ok(())
        })();
        if result.is_err() {
            let _ = env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[]);
        }
        result
    }

    fn open_unknown_sources_settings(
        env: &mut jni::Env,
        activity: &JObject,
    ) -> jni::errors::Result<()> {
        let action = env.new_string("android.settings.MANAGE_UNKNOWN_APP_SOURCES")?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&action)],
        )?;
        // FLAG_ACTIVITY_NEW_TASK
        env.call_method(
            &intent,
            jni_str!("addFlags"),
            jni_sig!("(I)Landroid/content/Intent;"),
            &[JValue::Int(0x1000_0000)],
        )?;
        let uri_text = env.new_string(format!("package:{PACKAGE_NAME}"))?;
        let uri = env
            .call_static_method(
                jni_str!("android/net/Uri"),
                jni_str!("parse"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                &[JValue::Object(&uri_text)],
            )?
            .l()?;
        env.call_method(
            &intent,
            jni_str!("setData"),
            jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;"),
            &[JValue::Object(&uri)],
        )?;
        env.call_method(
            activity,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?;
        Ok(())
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
pub(crate) fn android_install_update(path: &std::path::Path) -> Result<(), String> {
    android_support::install_update(path)
}

#[cfg(target_os = "android")]
#[no_mangle]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = android_support::run(app) {
        eprintln!("RustProjector Remote failed to start: {error}");
    }
}
