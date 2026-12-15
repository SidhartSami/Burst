# Burst native engine

This branch is an incremental port. The desktop app still needs Python. The standalone HTTP engine and native messaging host are separate executables. The existing installer still packages the original app.

## Build and test

With stable Rust and the platform's normal C linker installed, run the following commands from the repository root. The Python bridge smoke test requires Python 3.11 or later.

```powershell
cargo fmt --check
cargo test --locked
cargo build --release --locked
python tests/native_bridge.py target/release/burst.dll target/release/burst-engine.exe
node --test tests/extension_setup.test.cjs
```

On Linux use `libburst.so`. On macOS use `libburst.dylib`. Both use `burst-engine` without a file extension. Linux builds need OpenSSL development libraries and pkg-config.

## Desktop integration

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

- Connect the transfer engine to the desktop job lifecycle. Cover persisted resume, adaptive scheduling, failover, bandwidth limits, cancellation, boost, progress events and disk preflight.
- Port the HTTP API and WebSockets, interface discovery and speed tests, settings, scheduled jobs, batch scanning and the rest of the CLI.
- Port torrent sessions, file selection controls, metadata, DHT and resume persistence. Only selected-byte progress uses the new engine.
- Replace platform launchers, clipboard and tray integration, window controls, installer hooks and packaging. Verify upgrades from existing profiles on all three operating systems.
- Compare matched real-network downloads and concurrent desktop responsiveness before switching defaults or making performance claims.

## Product opportunities

- Show whether the desktop app and browser extension are connected, with a test-link action and a direct repair path.
- Offer a per-network data budget and an automatic stop for metered hotspots. Show how many bytes each connection contributed.
- Explain speed limits in the progress view. Distinguish a server that refuses ranges from a slow adapter or shared upstream connection.
- Offer a private diagnostic export with URLs, tokens and local paths removed so users can report failed transfers safely.

