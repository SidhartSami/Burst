# Burst native desktop preview

The `native-rust-ui` branch adds [Rune](https://github.com/anomalyco/rune) as an optional desktop shell. The regular build and installer still use the existing frontend. The Rune build uses neither WebView2 nor Iced. It runs transfers on the existing Tokio runtime, calls the same Rust commands as the HTTP API, and keeps the local API available to browser extensions and other clients.

## Try it on Windows

Use a recent stable Rust toolchain with the platform build tools. Run these commands in a fresh PowerShell session at the repository root. This isolates settings, history and the listening port, disables clipboard monitoring, and leaves the installed app alone. Select a separate download folder before testing transfers.

```powershell
$env:BURST_PROFILE = "$PWD\target\rune-preview"
$env:BURST_PORT = "59379"
$env:BURST_NO_CLIPBOARD = "1"
cargo run --locked --no-default-features --features native-ui --bin burst-desktop
```

An isolated profile disables tray and startup registration. The normal browser bridge targets the regular port. Avoid running two shells against a shared profile. The frontend build is only needed for serving the web UI.

## Checks

```sh
cargo fmt --check
cargo test --locked
cargo test --locked --no-default-features --features native-ui
cargo build --locked --no-default-features --features native-ui
node tests/native_desktop.mjs target/debug/burst-desktop.exe
```

Omit the executable suffix on Linux and macOS. Rune tests drive the UI without a display, including typing a URL, downloading from a local fixture, reading history, clearing history and changing settings. The process tests use the headless API and browser bridge. They do not verify native window controls.

## Inspect the layout

The debug-only review feature supplies deterministic scenes without opening a profile or initiating downloads.

```sh
cargo run --locked --no-default-features --features native-review --bin burst-desktop -- --snap target/active.png --scene active --scale 1
```

Other scenes include welcome, extensions, connections, batch, torrent, history, settings and schedule. Omit the scene for an empty queue. Set `BURST_LIGHT=1` to inspect light mode.

Before switching the default, compare both themes and display scales with the existing app, exercise native file dialogs and drag-and-drop, and verify tray restore, magnet handoff, browser installation, and packaged updates on a test installation. Compare release builds under the same workload for startup, idle memory, CPU and transfer speed.
