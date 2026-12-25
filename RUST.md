# Burst native engine

Burst 2.0 runs the desktop API, WebSockets, HTTP workers, torrent sessions, scheduler and browser messaging host in Rust. React provides the interface. Running Burst requires no Python interpreter except when explicitly installing Python packages with the optional pip command.

## Build and test

With stable Rust and the platform's normal C linker installed, run the following commands from the repository root. The Python bridge smoke test requires Python 3.11 or later.

```powershell
npm ci --prefix frontend
npm run build --prefix frontend
cargo fmt --check
cargo test --locked
cargo build --release --locked
node tests/native_desktop.mjs
python tests/native_bridge.py target/release/burst.dll target/release/burst-engine.exe
node --test tests/extension_setup.test.cjs tests/downloads.test.mjs tests/version.test.cjs
```

On Linux use `libburst.so`. On macOS use `libburst.dylib`. Both use `burst-engine` without a file extension. Linux builds need OpenSSL development libraries and pkg-config.

## Run Burst from source

Run target/release/burst-desktop.exe from the repository root on Windows. Omit the .exe suffix on Linux and macOS. Use --headless to serve the UI without opening a window. The default address is http://127.0.0.1:59284. Close any stable instance first or use a separate profile and port. This example disables clipboard monitoring and DHT during local testing.

~~~powershell
$env:BURST_PROFILE = Join-Path $PWD "target/preview-profile"
$env:BURST_PORT = "59321"
$env:BURST_NO_CLIPBOARD = "1"
$env:BURST_DISABLE_DHT = "1"
./target/release/burst-desktop.exe
~~~

For Windows packaging, compile installer.iss with Inno Setup 6 after building the frontend and release binaries. The Windows installer uses the Burst installation path, registers browser messaging hosts and handles magnet links. Test upgrades in a disposable environment. The standalone engine and Python bridge are excluded from the installer.

## Repository languages

The Rust desktop app ships a React interface. The Python app remains available for compatibility and regression testing. [GitHub language rules](.gitattributes) exclude its implementation and legacy tests from the language chart. Native bridge modules, torrent migration code, native benchmarks and packaging tools still count. These rules do not change builds or runtime behavior.

## Legacy Python integration

Set the environment variable in the shell that starts the source app. Use an absolute path to a trusted build. The shared library loads in the desktop process.

```powershell
$env:BURST_NATIVE_ENGINE = (Resolve-Path target/release/burst.dll).Path
python -m unittest discover -s tests -p "test_*.py"
```

This enables native chunk assembly, checksum verification, history writes and selected torrent progress. The variable also accepts the standalone engine executable for process isolation. Unset the variable and restart to return to the original implementation. Native errors are surfaced to the caller to avoid repeating writes after an ambiguous failure.

The regression suite also needs the Python backend dependencies and a compatible FastAPI test client. It exercises a hybrid app. Run the benchmarks separately from the suite on an idle machine.

```powershell
python tests/benchmark_native_files.py target/release/burst.dll
python tests/benchmark_native_progress.py target/release/burst.dll
```

The first benchmark alternates Python and Rust merges and verifies every output. The second times a synthetic 500-file torrent with 4,000 pieces and alternating file selection. Neither measures Internet throughput.

## Standalone transfers

The JSON interface accepts one request on standard input. An empty interface list uses normal OS routing. For explicit binding supply local IP addresses. A successful transfer replaces the output file.

```powershell
'{"url":"https://example.org/file.zip","output_path":"sample.zip","interface_ips":[]}' | target/release/burst-engine.exe download
```

The engine requires a strong ETag and range support to split downloads larger than 2 MiB. Workers use separate file handles for non-overlapping writes to a temporary file on the destination volume. A full response or weak validator uses a single stream. A changed validator or invalid range prevents publication.

The native host reads length-prefixed browser messages. On Windows it looks for the desktop executable beside the host. Keep the existing registration until a packaged build has passed end-to-end tests in Chrome and Firefox.

## Remaining parity work

- Compare adaptive HTTP scheduling, tail racing, network failover and legacy partial download recovery against the original engine.
- Verify torrent resume and DHT across sessions. Priorities 1–7 order eligible piece requests and priority 0 skips the file. Selected source IPs rotate across outgoing TCP peer connections. DHT and tracker traffic uses the default route. Physical multi-adapter throughput still needs release validation. A Windows loopback test imported a Python queue, reused a verified piece written by libtorrent and completed the rest of the torrent.
- Verify platform startup, tray behavior, magnet protocol registration, installer upgrades, and installed Chrome and Firefox integrations. Browser messaging tests use a local fixture.
- Compare matched real-network downloads and concurrent desktop responsiveness. Keep the original Python code and regression tests available until parity has been established.

## Product opportunities

- Show whether the desktop app and browser extension are connected, with a test-link action and a direct repair path.
- Offer a per-network data budget and an automatic stop for metered hotspots. Show how many bytes each connection contributed.
- Explain speed limits in the progress view. Distinguish a server that refuses ranges from a slow adapter or shared upstream connection.
- Offer a private diagnostic export with URLs, tokens and local paths removed so users can report failed transfers safely.

## Resuming Python torrents

On first launch with a Python queue present, Rust adds eligible active torrents to the queue in a paused state. Close the Python app before resuming them. Rust checks the files on disk and downloads missing or invalid pieces. Keep the original torrent file and destination. The Python queue file remains available for recovery. HTTP partial files and libtorrent-only spill files are outside this import.

Run `node tests/native_desktop.mjs` with `BURST_LEGACY_PYTHON` set to a Python interpreter that has libtorrent installed to verify the upgrade.

## Desktop updates

Burst checks the official GitHub latest-release endpoint shortly after the UI opens and every 24 hours while it remains open. The update banner appears when a compatible release is available. GitHub receives the network request, including your IP address. The check sends no download URLs, filenames or profile data. The extension does not run the check.

Choose **Later** to dismiss a prompt. **Update and restart** requires an idle queue and a writable, packaged Windows x64 installation. The app checks the release again, compares local SHA-256 digests and stages only changed or missing files. If verification fails, nothing is replaced. A failed file swap triggers rollback. Settings, downloads and history live outside the replacement list. A power loss during replacement may still require repair. Keep the full installer available.

The client trusts GitHub over HTTPS and the official repository's release permissions. It checks GitHub's SHA-256 digests, which are not independent publisher signatures. Protect release access. For macOS, Linux and unpackaged development builds, a prompt links to the official release. Old Python installations do not contain this updater.

### Publishing compatible Windows assets

1. Build the Windows x64 release binaries and frontend from the same commit. Mark PREVIEW false in the updater for stable builds.
2. Run `node package-updates.mjs target/update-2.0.0` with an empty output directory. Include **all** of the resulting files in a draft GitHub release alongside the full installers. Asset names must remain unchanged.
3. Confirm the API reports a SHA-256 digest for each asset and compare it with the packaging log. Follow [VERSIONING.md](VERSIONING.md) for the desktop tag. Publish as stable only after verification. The historical Python tag, draft releases and prereleases are ignored.
4. If the frontend introduces new resource types or filenames, ship support for those paths in the previous release first. The allowlist rejects unexpected files.
