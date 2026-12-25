> **Requires [Burst Desktop](https://sidhartsami.github.io/getburst/download).** Install it and keep it running. An orange toolbar icon means you are connected. If the icon is gray, open Burst and try again. Click a gray icon for setup help.

# Burst Browser Extension

Chrome/Edge & Firefox companion extension for the [Burst Download Manager](https://github.com/SidhartSami/Burst).

## What it does

- **Icon status**: Orange = Burst running, Gray = Burst offline
- **Torrent & Magnet Interception**: Automatically catches `.torrent` file downloads and `magnet:` links and sends them to Burst.
- **Normal Browser Downloads Untouched**: PDFs, documents, images, web pages, and other regular files are **never** interrupted — they download smoothly in your browser as usual.
- **Right-click menu**: "Download with Burst" available when right-clicking links.
- **No UI**: No popup, no dropdown, no settings — just the clean status icon.

## How it works

```
Magnet link / .torrent download
        ↓
Browser Extension (background.js)
        ↓  chrome.runtime.sendNativeMessage()
Rust native messaging host (native_host)
        ↓  HTTP POST
Burst desktop API (127.0.0.1:59284)
        ↓
Download engine (bandwidth bonded)
```

The extension uses native messaging for download requests. It contacts the local desktop API directly to check connectivity and show the window.

## Requirements

- Burst desktop app installed (handles registry configuration)
- Chrome, Edge, or Firefox
