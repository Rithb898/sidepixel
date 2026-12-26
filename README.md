# Sidepixel

Use an Android phone as a wireless extra display for a Hyprland desktop.
Drag a window to the virtual screen with your desktop mouse. The native
Kotlin app shows that screen in landscape. This prototype is view-only.

## Connect

Use a trusted LAN where the phone can reach the computer. The desktop needs
Rust, CMake, a C compiler, Hyprland, `hyprctl`, and `wf-recorder` (tested with
0.6.0). Capture uses H.264 VA-API on `/dev/dri/renderD128` with a 1080p
virtual display and a 30 fps target. There is no software fallback yet.

1. Build and install the Android app (Android 8 or newer). Use Android Studio
   or run the following with a full JDK 17 or 21 and Android SDK 36 installed.
   With a USB debugging device connected, replace `assembleDebug` with
   `installDebug` to install directly.

   ```sh
   (cd apps/android && ./gradlew assembleDebug)
   # apps/android/build/outputs/apk/debug/Sidepixel-debug.apk
   ```

2. From the repository root, create the display and start a single session.
   Substitute your computer's LAN IPv4 address for the example.

   ```sh
   cargo run -- start
   cargo run -- stream 192.168.0.42
   ```

3. Open Sidepixel, tap **Scan QR code**, and grant camera access. Keep the
   terminal large enough to show the whole square. For manual pairing, append
   `--text` to the stream command and paste the entire line starting with
   `SP1` into **Enter pairing text**. Keep both forms private.
4. Use Android Back to disconnect. Run the stream command again to reconnect.
   Ctrl+C also ends the server. The virtual display stays active until removed.

   ```sh
   cargo run -- status
   cargo run -- stop
   ```

The server binds only the chosen address on a dynamic TCP port. Client
isolation and host firewalls can prevent connections. No cloud account
or router port forwarding is required. The pairing code grants access to
the first authenticated receiver and remains valid until used or the
process exits. Anyone with it can view the virtual screen, including
notifications. Sidepixel reserves the output name `SIDEPIXEL-1`.

## Modules

| Module | Responsibility |
| --- | --- |
| [apps/cli](apps/cli) | Commands and platform selection |
| [crates/display](crates/display) | Display lifecycle and video source interfaces |
| [platforms/hyprland](platforms/hyprland) | Named virtual output and VA-API capture process |
| [crates/stream](crates/stream) | Single-session pairing, TLS and AVC frame boundaries |
| [apps/android](apps/android) | Pairing UI, certificate verification and MediaCodec playback |

New desktop backends implement `Display` and `VideoSource`. The latter supplies
Annex B H.264 with access unit delimiters and initial SPS/PPS. The CLI selects
the backend. Platform types stay out of the network protocol.

The SP1 code contains an IPv4 address, port, SHA-256 fingerprint of a fresh
TLS certificate, and a random 128-bit token. The receiver verifies the
certificate before sending the 32 ASCII hex token bytes. Capture starts
after authentication. Each frame has a four-byte big-endian length followed
by one AVC access unit (up to 4 MiB). Audio and remote input are pending.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd apps/android && ./gradlew testDebugUnitTest assembleDebug)
```
