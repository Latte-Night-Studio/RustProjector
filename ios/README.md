# RustProjector Remote for iOS

The phone application is the same Rust/egui code that powers the Android APK.
On iOS it is compiled as a static library and hosted by a minimal Xcode app.
Building and signing an iPhone application requires macOS with Xcode and an
Apple Developer account; it cannot be built on Windows.

## 1. Build the Rust static library

```bash
rustup target add aarch64-apple-ios
cargo build -p rp-remote --release --target aarch64-apple-ios
```

The library is written to:

```text
target/aarch64-apple-ios/release/librp_remote.a
```

Ask Cargo which system frameworks must be linked:

```bash
cargo rustc -p rp-remote --release --target aarch64-apple-ios -- --print native-static-libs
```

Add the printed `-framework ...` options to the Xcode target's **Other Linker
Flags**.

## 2. Create the Xcode host app

1. In Xcode create a new **iOS App** project using **Objective-C** and the
   **Storyboard** interface. Give it your own bundle identifier.
2. Replace the generated `main.m` with [`main.m`](main.m) from this directory.
   It calls the Rust entry point `rp_remote_ios_main`, which starts the
   `UIApplicationMain` event loop through winit.
3. Add `librp_remote.a` to **Frameworks, Libraries, and Embedded Content**.
4. Use [`Info.plist`](Info.plist) as a reference and make sure it contains
   `NSLocalNetworkUsageDescription`. iOS shows the local-network permission
   prompt the first time the app sends the discovery broadcast; without this
   key the app cannot find or connect to the computer.
5. Select your development team, connect an iPhone and run the app.

The connection settings are stored in the app sandbox under
`Library/Application Support/RustProjectorRemote/connection.json`.

## Notes

- The iPhone and the Windows computer must be on the same Wi-Fi network.
- The desktop remote server uses plain HTTP inside the LAN, like the Android
  app. Use it only on a trusted network.
- The Xcode project itself is not committed because it contains signing and
  team identifiers. The two files in this directory are the only platform
  glue required by the shared Rust UI.
