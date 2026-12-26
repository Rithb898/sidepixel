# Sidepixel

Turn an Android phone into a wireless extra display for your desktop.

**Early prototype.** The Rust CLI creates and removes a virtual monitor on
Hyprland. The Kotlin receiver, video streaming, pairing and remote input
are planned. No network service runs yet.

## Try it

Use a recent stable Rust toolchain and run these commands from the repository
root inside Hyprland with `hyprctl` on your PATH.

```sh
cargo run -- status
cargo run -- start
hyprctl monitors
cargo run -- stop
```

Sidepixel reserves the output name `SIDEPIXEL-1`. The virtual screen extends
your desktop and stays active after the CLI exits. Your pointer and windows
can move onto that invisible screen. Run `stop` to remove it. Repeating
either command is safe.

## Code layout

| Module | Owns |
| --- | --- |
| [apps/cli](apps/cli) | Commands, messages and platform selection |
| [crates/display](crates/display) | Display lifecycle, repeated requests and state verification |
| [platforms/hyprland](platforms/hyprland) | Output naming, compositor commands and JSON parsing |

To add another desktop platform, implement the three operations in
`Display` in a new platform crate and select it in the CLI. Keep OS handles
and dependencies inside that crate. The lifecycle tests use an in-memory
display and run without a compositor.

The next milestone is to capture only the virtual output and show it on
a native Kotlin Android receiver in this monorepo. Pairing must authorize
a device before it can receive desktop content or send input.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
