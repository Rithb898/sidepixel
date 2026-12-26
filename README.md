# Sidepixel

Use an Android phone as a wireless extra display for a Hyprland desktop.
Drag a window to the virtual screen with your desktop mouse. The native
Kotlin app shows that screen in landscape. You can use touch or trackpad mode to control the desktop.

## Connect

Use a trusted LAN where the phone can reach the computer. The desktop needs
Rust, CMake, a C compiler, Hyprland, `hyprctl`, `wtype` for typing, and `wf-recorder` (tested with
0.6.0). Capture uses H.264 VA-API on `/dev/dri/renderD128` with a 1080p
virtual display and a 60 Hz source. There is no software fallback yet.

1. Build and install the Android app (Android 8 or newer). Use Android Studio
   or run the following with a full JDK 17 or 21 and Android SDK 36 installed.
   With a USB debugging device connected, replace `assembleDebug` with
   `installDebug` to install directly.

   ```sh
   (cd apps/android && ./gradlew assembleDebug)
   # apps/android/build/outputs/apk/debug/Sidepixel-debug.apk
   ```

2. Install the CLI once with `cargo install --locked --path apps/cli`. Start a session from any terminal.

   ```sh
   sidepixel start
   ```

3. Open Sidepixel on Android and tap **Scan QR code**. Grant camera access.
   For manual pairing, run `sidepixel start --text` and paste the entire
   pairing line into **Enter pairing text**. Keep both forms private.
4. Android Back or Ctrl+C ends the session and removes a display created
   by that session. Run `sidepixel stop` to explicitly remove the virtual
   display, including one created earlier with `sidepixel display`.

**Input is enabled by default.** Anyone who pairs can move your desktop
pointer across monitors and type into the focused window. For video only,
use `sidepixel start --view-only`. Update both the CLI and the Android app
to use the new pairing codes. The updated app still accepts older desktop codes.

### Performance and reconnection

The default targets 30 fps at 1080p. It selects frames as they arrive and
uses stronger compression and fewer keyframes to reduce Wi-Fi traffic.
Android 10+ requests low-latency Wi-Fi while streaming, which can use more
battery. For native
capture timestamps use `sidepixel start --fps 60`. Actual frame rate depends
on compositor load, the encoder and the network.

Keep the app open during a brief network interruption. The desktop waits
up to 20 seconds for the paired phone and releases any held mouse button.
The app reconnects automatically and discards queued input from the previous
connection. Android Back ends the session. After a timeout or desktop restart,
run `sidepixel start` again and scan a fresh code.

### Phone controls

- **Touch** positions the pointer on the virtual monitor. Tap to click.
- Tap **Touch** to switch to **Pad** for relative mouse movement.
- Hold until the phone vibrates, then drag. Lift to release.
- Scroll vertically with two fingers. **Right** clicks at the current pointer.
- **Keys** opens a text box. **Send** types the text into the focused
  application. The special keys send any pending text before the key.

### Advanced usage

If a VPN or multiple routes select the wrong address, specify the computer's
LAN address, for example `sidepixel start 192.168.0.42`. Use `sidepixel status`
to check the virtual display. To keep the output between sessions, create it
with `sidepixel display` before starting. The legacy `sidepixel stream LAN_IP`
command streams an existing display in view-only mode.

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
H.264 with initial SPS/PPS. At 30 fps the recorder uses a local AVI pipe
so each frame has a known size and can be sent without waiting for the next
frame. The 60 fps mode uses raw Annex B with access unit delimiters. The CLI selects
the backend. Platform types stay out of the network protocol.

The pairing code (SP4 for control, SP3 for video only) contains an IPv4 address, port, SHA-256 fingerprint of a fresh
TLS certificate, and a random 128-bit token. The receiver verifies the
certificate before sending the 32 ASCII hex token bytes followed by a
random 32-byte resume credential. The desktop retires the QR token on
pairing. A reconnect uses only the resume credential over the same pinned
TLS identity. Both sides keep the credential in memory for this session. Each frame has a four-byte big-endian length followed
by one AVC access unit (up to 4 MiB). SP4 input
packets travel back over the same TLS connection with a two-byte big-endian
length, an opcode and up to 4096 payload bytes. A zero-length message
ends either session type without a reconnect window. Audio is pending.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd apps/android && ./gradlew testDebugUnitTest assembleDebug)
```
