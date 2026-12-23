# RustProjector

RustProjector — церковна програма проєкції для Windows з українським інтерфейсом. Вона натхненна [SoftProjector 2](https://github.com/softprojector/softprojector), але написана незалежно на Rust і використовує власний формат даних.

Проєкт — це Cargo workspace:

| Crate | Description |
| --- | --- |
| `crates/rp-core` | GUI-independent core: data models, SQLite schema, themes, settings, schedules and the native JSON file formats. |
| `crates/rp-remote-proto` | Wire protocol and command types shared by the desktop app and the phone remote. |
| `crates/rp-remote` | Rust phone application (Android, with iOS build support) built with [`eframe`/`egui`](https://github.com/emilk/egui). |
| `crates/rustprojector` | Desktop application built with [`eframe`/`egui`](https://github.com/emilk/egui), styled for Windows 11. |

## Встановлення (Windows)

1. Відкрийте [останній реліз](https://github.com/Latte-Night-Studio/RustProjector/releases/latest) і завантажте інсталятор `...-windows-x64-setup.exe`.
2. Запустіть інсталятор. Він встановлює програму лише для поточного користувача в `%LOCALAPPDATA%\Programs\RustProjector`, тому права адміністратора не потрібні.
3. Ярлики створюються в меню «Пуск» (за бажанням — на робочому столі). База даних `rustprojector.rpdb` зберігається в теці встановлення; під час видалення програми її можна залишити.

Портативний варіант: розпакуйте архів `...-windows-x64.zip` у будь-яку теку та запустіть `rustprojector.exe`.

### Автоматичне оновлення

- Під час кожного запуску програма перевіряє останній реліз на GitHub.
- Коли доступна нова версія, унизу вікна з'являється смуга з кнопкою «Оновити». Оновлення також можна перевірити вручну: **Налаштування → Оновлення** (кнопка зі стрілкою у заголовку вікна).
- Архів оновлення завантажується, перевіряється за SHA-256 із релізу, після чого програма перезапускається вже з новою версією.
- Для встановлених версій оновлення не потребує прав адміністратора. Якщо програму запущено з теки, доступної лише для читання, буде запропоновано підвищення прав.
- Під час оновлення з версії 0.2.x програма автоматично перейменовує виконуваний файл, ярлики та записи в реєстрі на RustProjector.

> Інсталятор і програма наразі не підписані цифровим сертифікатом, тому Windows SmartScreen може показати попередження. Перевірити завантажений файл можна за допомогою файлу `.sha256` із релізу.

## Біблія

Переклади Біблії можна завантажити просто в програмі: відкрийте **Біблія → 🌐 Каталог перекладів...** (кнопка також є в **Керування версіями...** і в меню **Файл**). Виберіть переклад, ознайомтеся з приміткою про права правовласника та натисніть **📥 Завантажити** — повний текст завантажиться з [bolls.life](https://bolls.life) у фоновому режимі, очиститься від HTML і одразу з'явиться у списку версій.

Раніше збережені файли `.rpbible` можна й далі імпортувати через **Біблія → 📥 Імпортувати Біблію...**, а експортувати версію — через **Керування версіями...**. Каталог є лише джерелом завантаження, а не ліцензією: тексти належать їхнім правовласникам, тому використовуйте завантажені переклади локально, а для публічного розповсюдження перевіряйте умови видавця (переклади в суспільному надбанні, як-от UKRK 1903 року, можна розповсюджувати вільно).

## Пульт телефону

RustProjector має вбудований пульт для телефона. Комп'ютер і телефон мають бути в одній локальній Wi-Fi мережі. На комп'ютері відкрийте **Налаштування → Пульт телефону**, увімкніть пульт і натисніть **Зберегти**. У діалозі показано IP-адресу, порт (типово `47654`) і шестизначний код доступу; код також можна змінити кнопкою **Новий код**.

### Android

1. Завантажте APK `RustProjectorRemote-v0.10.2-android.apk` з [останнього релізу](https://github.com/Latte-Night-Studio/RustProjector/releases/latest).
2. Відкрийте файл на телефоні та дозвольте встановлення з цього джерела (Android попередить, що застосунок встановлюється не з Play Market).
3. Відкрийте **RustProjector Remote**. Застосунок знайде комп'ютер автоматично; якщо його не видно, введіть адресу та порт вручну.
4. Введіть шестизначний код доступу. Успішне підключення запам'ятовується, тому наступного разу достатньо відкрити застосунок.

Вкладки застосунку: **Пульт** (назад/далі, перший/останній слайд, чорний екран, вікно проєктора, вибір слайда), **Пісні** (збірники та окремі куплети), **Слайди** (слайд-шоу) і **Біблія** (книги, розділи, вибір віршів або цілого розділу).

### iPhone

Код застосунку спільний із Android (`crates/rp-remote`), але готового підписаного IPA в релізі немає: для збірки потрібен macOS з Xcode та підпис Apple Developer. Інструкція та мінімальні файли проєкту лежать у [`ios/`](ios/README.md). Після збірки застосунок працює так само, як Android-версія.

> Пульт призначений лише для довіреної локальної мережі. З'єднання використовує HTTP без шифрування, а код доступу захищає від випадкових підключень, але не від прослуховування мережі. Не відкривайте порт пульта в інтернет і вимикайте пульт, коли він не потрібен.

## Features

- **Ukrainian interface** — all user-visible labels, dialogs and messages.
- **Windows 11 friendly design** — Fluent-inspired light and dark themes, rounded surfaces and automatic system theme detection.
- **Songs** — songbooks, categories, search, a block editor for verse / chorus / slide parts (serialized to the legacy stanza format), private display settings, `.rpsong` import and export.
- **Bible** — multiple versions, book/chapter navigation, full-text search, multi-verse selection, up to three versions on screen, `.rpbible` import and export.
- **Announcements** — split into slides using title markers, optional timing, private display settings.
- **Slideshows** — image collections plus PowerPoint (`.pptx`, `.pptm`, `.ppsx`, `.ppsm`) and HTML/reveal.js decks rendered into slides, stored in the database with thumbnails and reordering.
- **Media** — image and video library. Images are rendered by the projector; videos are opened in the system default player.
- **Schedule** — a mixed service order of songs, Bible passages, announcements, slideshows and media, saved as `.rpschedule`.
- **Themes** — in **Settings → Themes**: separate settings for two display outputs, Bible/song/announcement/passive sections, `.rptheme` import and export. The built-in monochrome standard theme uses large white text without shadows and fills the whole slide.
- **Projection** — a separate fullscreen-capable window on the selected monitor with keyboard control (`←`, `→`/`Space`, `B`, `Esc`).
- **Phone remote** — a built-in LAN server and a Rust Android app for controlling slides, songs, slideshows and Bible passages from a phone. The same codebase builds for iOS with Xcode.
- **Polished dialogs** — song, songbook, Bible and slideshow management uses in-app modal dialogs with explicit selection, confirmation and keyboard-free operation.
- **Automatic updates** — GitHub Releases based, with SHA-256 verification and an in-app update banner.

## File formats

All exchange files are human-readable JSON with a `format` and `version` header:

| Extension | Contents |
| --- | --- |
| `.rpsong` | One songbook with its songs. |
| `.rpbible` | One Bible version with books and verses. |
| `.rptheme` | One or more display themes. |
| `.rpschedule` | A service schedule with mixed items. |

Binary fields such as backgrounds and slide images are stored as Base64 inside the JSON document. The formats are versioned, so future changes can be detected instead of silently misread.

## Database

RustProjector stores its data in `rustprojector.rpdb`, a SQLite database with schema version 3. The database is stored next to the executable, or in `%PROGRAMDATA%\RustProjector` when running from `Program Files`. Set the `RUSTPROJECTOR_DATA` environment variable to use a custom directory:

```powershell
$env:RUSTPROJECTOR_DATA = "D:\RustProjectorData"
```

When the application starts and no `rustprojector.rpdb` exists, it looks for a database created by an earlier build (`spData.sqlite`), copies it to the new name and keeps the old file as `rustprojector-legacy-backup.sqlite`. Existing songs, themes, Bible versions and schedules are preserved. Old `.sps`, `.spb`, `.spt` and `.spsc` exchange files are not imported; the database migration above is the supported upgrade path from earlier builds.

## Building

Install the Rust toolchain (MSVC on Windows) and run:

```powershell
cargo build --release
cargo test --workspace
```

The application binary is written to `target/release/rustprojector.exe`.

To build the installer, download [NSIS 3.11](https://nsis.sourceforge.io/Download) (portable zip is enough) and run:

```powershell
.\installer\build-installer.ps1 -Version 0.10.2 -NsisDir C:\Tools\nsis-3.11
```

The installer and its SHA-256 file are written to `dist\`. The script accepts `-SourceExe` and `-OutputDir` for custom builds.

### Bible translations

Bible translations can be downloaded directly in the application:

1. Open **Bible → 🌐 Каталог перекладів...** (also available from **Керування версіями...**).
2. Pick a translation, review the note about the rights holder and click **📥 Завантажити**.

The app downloads the complete translation JSON once from [bolls.life](https://bolls.life), converts the HTML verse text to plain text and imports it as a native `.rpbible` version while the window stays responsive. Existing `.rpbible` files can still be imported from **Bible → 📥 Імпортувати Біблію...** or the version manager, and exported from the version manager. Translations stay in the local database; the catalog is a download source, not a license for redistribution. Use downloaded texts locally and check the publisher's terms before sharing; public-domain translations (for example UKRK, 1903) may be distributed freely.

To generate a `.rpbible` file from the command line (for offline use), use the same data source:

```powershell
python scripts\bolls-bible-to-rpbible.py --list
python scripts\bolls-bible-to-rpbible.py UKRK
```

The script writes `dist\bibles\<slug>.rpbible`. Check the translation's copyright and the publisher's terms before distributing a generated file.

### Android phone app

You need JDK 17, the Android SDK with platform 35, build-tools 35 and NDK 27.2, plus `cargo-apk`:

```powershell
cargo install cargo-apk
rustup target add aarch64-linux-android

$env:JAVA_HOME = "C:\Program Files\Eclipse Adoptium\jdk-17.0.21.10002-hotspot"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\27.2.12479018"
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"

cargo apk build -p rp-remote --lib
```

The debug APK is written to `target\debug\apk\RustProjectorRemote.apk` and can be installed with `adb install -r <path>`. A release APK must be signed; create a keystore once and keep it in a safe place, because Android only accepts updates signed with the same key:

```powershell
keytool -genkeypair -v -keystore .signing\rustprojector-remote.jks -alias rustprojector `
  -keyalg RSA -keysize 2048 -validity 10000 -storepass <password> -keypass <password> `
  -dname "CN=RustProjector Remote, O=Latte-Night-Studio, C=UA"

$env:CARGO_APK_RELEASE_KEYSTORE = (Resolve-Path .signing\rustprojector-remote.jks)
$env:CARGO_APK_RELEASE_KEYSTORE_PASSWORD = "<password>"
cargo apk build -p rp-remote --release --lib
```

The signed release APK is written to `target\release\apk\RustProjectorRemote.apk`.
`--lib` selects the mobile library target; without it `cargo-apk` also tries
to package the desktop `src/main.rs` binary. The `.signing\` directory is intentionally ignored by Git; back it up separately.

The iOS static library target and Xcode setup are described in [`ios/README.md`](ios/README.md).

## Keyboard shortcuts (application)

| Key | Action |
| --- | --- |
| `Ctrl+1` … `Ctrl+6` | Songs, Bible, Announcements, Slideshows, Media, Schedule |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous content tab |
| `Ctrl+,` | Open Settings |
| `F1` | About RustProjector |
| `Ctrl+O` | Import a songbook |
| `Ctrl+Shift+O` | Export the selected songbook |
| `Ctrl+Q` | Quit |

## Keyboard shortcuts (projector window)

| Key | Action |
| --- | --- |
| `→` / `Space` | Next slide |
| `←` | Previous slide |
| `B` | Toggle black screen |
| `Esc` | Close the projector |

## Notes

- Video playback is delegated to the operating system's default media player, because `egui` has no built-in video renderer.
- PowerPoint import uses the installed Microsoft PowerPoint to export slides; HTML import uses Microsoft Edge or Google Chrome in headless mode. Animations and videos are not preserved — each slide is stored as a rendered image.
- The user interface is in Ukrainian; legacy English song category names in migrated databases are still recognised.
- Display control overlays from the original application are not reproduced.
- The updater replaces `rustprojector.exe` only. Releases that add new files require running the installer once.
