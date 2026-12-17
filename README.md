<div align="center">
  <img src="assets/logo.png" width="72" alt="">
  <h1>Burst Download Manager</h1>
  <p><strong>Every connection. One download.</strong></p>
  <p>Use Wi-Fi, Ethernet and a tethered phone together to download large files.<br>Free and open source for Windows, macOS and Linux. Built in Rust.</p>
  <p><a href="https://sidhartsami.github.io/getburst/download"><strong>Download Burst</strong></a> · <a href="https://sidhartsami.github.io/getburst/#demo">Try the interactive demo</a> · <a href="#browser-extensions">Browser extensions</a> · <a href="https://github.com/SidhartSami/Burst/releases/latest">Release notes</a></p>
</div>

![Burst showing a sample download across three connections, the live speed graph and per-connection limits](assets/demo.gif)

<p align="center"><a href="https://sidhartsami.github.io/getburst/demo.mp4">Watch the recording</a> · <a href="https://sidhartsami.github.io/getburst/#compare">Compare Python and Rust</a></p>

## Put your connections to work

| What you want to do | How Burst helps |
| --- | --- |
| Download a large file | Split supported transfers across connections and see how much each one contributes. |
| Keep a video call running | Set a speed limit on your work connection or leave it out of new downloads. |
| Save mobile data | Switch off your tethered phone for new transfers and schedule large files for later. |
| Download part of a torrent | Open a magnet link or torrent file, skip unwanted files and prioritize the ones you need first. |
| Pick up where you left off | Resume supported transfers after a restart and find completed files in History. |

## Your first download

1. [Install Burst](https://sidhartsami.github.io/getburst/download) and choose a folder in **Settings**. On Linux, make the AppImage executable before opening it.
2. Open **Connections** at the bottom of the sidebar. Choose the networks to use for new downloads. One connection is enough to get started.
3. Paste a direct file link or magnet link and select **Download**, or drag a torrent file into the window.

Burst requests different parts of a file over the connections you select, then assembles them locally. The biggest gains come from independent internet connections and servers that support range requests. Two adapters sharing one router may share the same speed limit.

## Browser extensions

**Install and open Burst Desktop first.** The optional extension sends links to the app. Right-click a file link and choose **Download with Burst**. An orange toolbar icon means the app is connected. If the icon is gray, open Burst and click the icon for setup help.

[Chrome and Edge](https://chromewebstore.google.com/detail/burst-download-manager/dgikbcilhfjcdaemdnadnokpmfejhcjb) · [Firefox and Zen](https://addons.mozilla.org/en-US/firefox/addon/burst-download-manager/) · [See the browser workflow](https://sidhartsami.github.io/getburst/#extension)

## Support and releases

- [Common questions](https://sidhartsami.github.io/getburst/#faq) · [Privacy](PRIVACY.md) · [Release history and checksums](https://github.com/SidhartSami/Burst/releases)
- [Report a problem](https://github.com/SidhartSami/Burst/issues/new) with your Burst version, operating system and steps to reproduce. Remove private links, tokens and personal paths.
- Torrent tests cover file priorities, peer connections and partial downloads from Python. A combined physical Wi-Fi and Ethernet torrent test is still pending.

<details>
<summary>Previous Python edition and migration</summary>

Burst 1.x is the original Python edition. Its historical tag and packages still display v2.0.0 so existing links keep working. Burst 2.0 uses the Rust engine.

[Windows](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst_Setup_v2.0.0.exe) · [macOS](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst-Mac.dmg) · [Linux](https://github.com/SidhartSami/Burst/releases/download/v2.0.0/Burst-Linux.AppImage) · [Python source](https://github.com/SidhartSami/Burst/tree/163d712) · [Version policy](VERSIONING.md)

</details>

## Build from source

Use stable Rust, Node.js 24 and the [platform build dependencies](RUST.md). On Windows with MSVC, install the Windows SDK for the icon resource compiler.

~~~sh
git clone https://github.com/SidhartSami/Burst.git
cd Burst
npm ci --prefix frontend
npm run build --prefix frontend
cargo test --locked
cargo run --release --locked --bin burst-desktop
~~~

[Build checks](https://github.com/SidhartSami/Burst/actions/workflows/native.yml) · [Torrent benchmark](tests/benchmark_native_progress.py) · [File assembly benchmark](tests/benchmark_native_files.py)
