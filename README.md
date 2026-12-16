<div align="center">
  <img src="assets/logo.png" width="80" alt="Burst">
  <h1>Burst Download Manager</h1>
  <p>Use Wi-Fi, Ethernet and a phone hotspot together for one download.</p>
  <p><a href="https://sidhartsami.github.io/getburst/"><strong>Try the interactive demo</strong></a> · <a href="https://sidhartsami.github.io/getburst/download/">Download</a> · <a href="#browser-extensions">Extensions</a> · <a href="https://github.com/SidhartSami/Burst/issues">Report a problem</a></p>
</div>

## Choose your edition

| Edition | Status | Get started |
| --- | --- | --- |
| **Burst 1.x · Python** | Previous desktop generation | [Windows installer](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst_Setup_v2.0.0.exe) · [macOS DMG](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst-Mac.dmg) · [Linux AppImage](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst-Linux.AppImage) |
| **Burst 2.0 · Rust** | Stable desktop app | [Downloads](https://sidhartsami.github.io/getburst/download) · [Source](https://github.com/SidhartSami/Burst/tree/main) · [Build and test](https://github.com/SidhartSami/Burst/blob/main/RUST.md) · [CI results](https://github.com/SidhartSami/Burst/actions/workflows/native.yml) |

The original Python installer and Git tag still display `v2.0.0`. We kept the files and URLs unchanged so existing links work. [How version numbers work](VERSIONING.md)

[![Burst desktop showing download progress and network activity](assets/desktop-app.png)](https://sidhartsami.github.io/getburst/#demo)

## Start a download

1. Install Burst, open **Settings** and choose a download folder. On Linux, make the AppImage executable first.
2. Connect the networks you want to use. A phone on USB tethering can provide a second connection alongside Wi-Fi. Check your mobile data allowance first.
3. Paste a direct file link, drop a torrent, or open a magnet link. Select the connections or torrent files you want.
4. Watch each connection's contribution, pause a transfer, or schedule it for later. If the publisher provides a checksum, verify your file before opening it.

Burst splits supported HTTP downloads into ranges and assembles them on your device. A server that only supports a single stream, or two adapters sharing one upstream link, can limit the speed gain.

[Watch the desktop recording](assets/demo.mp4) · [See how connections work](https://sidhartsami.github.io/getburst/#guide)

## Browser extensions

Install **Burst Desktop first**. With the app running, add the extension and right-click a file link to choose **Download with Burst**. The desktop app works independently. The extension needs the app to transfer files.

[Chrome and Edge](https://chromewebstore.google.com/detail/burst-download-manager/dgikbcilhfjcdaemdnadnokpmfejhcjb) · [Firefox and Zen](https://addons.mozilla.org/en-US/firefox/addon/burst-download-manager/) · [Browser demo](https://sidhartsami.github.io/getburst/#extension)

## What changes in Burst 2.0?

Burst 2.0 pairs a Rust desktop service and browser messaging host with a React interface. The Windows app runs without a bundled Python interpreter. Its optional pip command uses your Python environment.

On one Windows PC, the Rust engine calculated selected-file progress for a 500-file test torrent in **0.56 ms** versus **237 ms** for Python. The median 64 MiB file merge took **184 ms** versus **187 ms**. Both comparisons used five timed samples. Network transfer rates depend on your connections and the server.

[Progress benchmark](https://github.com/SidhartSami/Burst/blob/main/tests/benchmark_native_progress.py) · [Merge benchmark](https://github.com/SidhartSami/Burst/blob/main/tests/benchmark_native_files.py)

Burst 2.0 supports torrent file priorities and multiple source addresses for TCP peers. A physical Wi-Fi transfer passed. Combined Wi-Fi and Ethernet testing is still pending. [Validation notes](https://github.com/SidhartSami/Burst/blob/main/RUST.md#remaining-parity-work)

## Development

To build the Rust app, use stable Rust, a platform linker and Node.js 24.

```sh
git clone https://github.com/SidhartSami/Burst.git
cd Burst
npm ci --prefix frontend
npm run build --prefix frontend
cargo test --locked
cargo run --release --locked --bin burst-desktop
```

For the Python edition, use the [Python source snapshot](https://github.com/SidhartSami/Burst/tree/163d712). Build the frontend as above, install [backend dependencies](https://github.com/SidhartSami/Burst/blob/163d712/backend/requirements.txt) in a virtual environment and launch `python backend/main.py` on Windows. Linux and macOS use `launch_linux.py` and `launch_mac.py`.

When [filing a bug](https://github.com/SidhartSami/Burst/issues/new), include your edition, OS, connection types and steps to reproduce. Remove private URLs, tokens and personal file paths from logs.

[Privacy](PRIVACY.md) · [Release history](https://github.com/SidhartSami/Burst/releases) · [Version policy](VERSIONING.md)
