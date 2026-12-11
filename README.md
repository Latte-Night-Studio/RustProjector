# RustProjector

RustProjector — церковна програма проєкції для Windows з українським інтерфейсом. Вона натхненна [SoftProjector 2](https://github.com/softprojector/softprojector), але написана незалежно на Rust і використовує власний формат даних.

Проєкт — це Cargo workspace:

| Crate | Description |
| --- | --- |
| `crates/rp-core` | GUI-independent core: data models, SQLite schema, themes, settings, schedules and the native JSON file formats. |
| `crates/rustprojector` | Desktop application built with [`eframe`/`egui`](https://github.com/emilk/egui), styled for Windows 11. |

## Встановлення (Windows)

1. Відкрийте [останній реліз](https://github.com/Latte-Night-Studio/RustProjector/releases/latest) і завантажте інсталятор `...-windows-x64-setup.exe`.
2. Запустіть інсталятор. Він встановлює програму лише для поточного користувача в `%LOCALAPPDATA%\Programs\RustProjector`, тому права адміністратора не потрібні.
3. Ярлики створюються в меню «Пуск» (за бажанням — на робочому столі). База даних `rustprojector.rpdb` зберігається в теці встановлення; під час видалення програми її можна залишити.

Портативний варіант: розпакуйте архів `...-windows-x64.zip` у будь-яку теку та запустіть `rustprojector.exe`.

### Автоматичне оновлення

- Під час кожного запуску програма перевіряє останній реліз на GitHub.
- Коли доступна нова версія, унизу вікна з'являється смуга з кнопкою «Оновити». Оновлення також можна перевірити вручну на вкладці «Налаштування».
- Архів оновлення завантажується, перевіряється за SHA-256 із релізу, після чого програма перезапускається вже з новою версією.
- Для встановлених версій оновлення не потребує прав адміністратора. Якщо програму запущено з теки, доступної лише для читання, буде запропоновано підвищення прав.
- Під час оновлення з версії 0.2.x програма автоматично перейменовує виконуваний файл, ярлики та записи в реєстрі на RustProjector.

> Інсталятор і програма наразі не підписані цифровим сертифікатом, тому Windows SmartScreen може показати попередження. Перевірити завантажений файл можна за допомогою файлу `.sha256` із релізу.

## Features

- **Ukrainian interface** — all user-visible labels, dialogs and messages.
- **Windows 11 friendly design** — Fluent-inspired light and dark themes, rounded surfaces and automatic system theme detection.
- **Songs** — songbooks, categories, search, a block editor for verse / chorus / slide parts (serialized to the legacy stanza format), private display settings, `.rpsong` import and export.
- **Bible** — multiple versions, book/chapter navigation, full-text search, multi-verse selection, up to three versions on screen, `.rpbible` import and export.
- **Announcements** — split into slides using title markers, optional timing, private display settings.
- **Slideshows** — image collections plus PowerPoint (`.pptx`, `.pptm`, `.ppsx`, `.ppsm`) and HTML/reveal.js decks rendered into slides, stored in the database with thumbnails and reordering.
- **Media** — image and video library. Images are rendered by the projector; videos are opened in the system default player.
- **Schedule** — a mixed service order of songs, Bible passages, announcements, slideshows and media, saved as `.rpschedule`.
- **Themes** — separate settings for two display outputs, Bible/song/announcement/passive sections, `.rptheme` import and export.
- **Projection** — a separate fullscreen-capable window on the selected monitor with keyboard control (`←`, `→`/`Space`, `B`, `Esc`).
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
.\installer\build-installer.ps1 -Version 0.4.0 -NsisDir C:\Tools\nsis-3.11
```

The installer and its SHA-256 file are written to `dist\`. The script accepts `-SourceExe` and `-OutputDir` for custom builds.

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
