#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod actions;
mod api;
mod bt;
mod http;
mod jobs;
#[cfg(feature = "native-ui")]
mod native;
mod network;
mod pip;
mod platform;
mod profile;
#[cfg(windows)]
mod tray;
mod updates;
#[cfg(all(windows, feature = "webview", not(feature = "native-ui")))]
mod window;
#[cfg(all(windows, not(any(feature = "webview", feature = "native-ui"))))]
compile_error!("Enable webview or native-ui on Windows");

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{any, get},
};
use burst::download::Error;
use std::path::PathBuf;
use tower_http::services::ServeDir;

const DESKTOP_PROTOCOL: &str = "burst-desktop-v1";

fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = args.iter().position(|v| v != "pip").unwrap_or(args.len());
    if args.get(command).is_some_and(|v| v == "install") {
        return pip::install(&args[command + 1..]);
    }
    let runtime = tokio::runtime::Runtime::new()?;
    #[cfg(feature = "native-ui")]
    let result = if args.iter().any(|s| s == "--headless") {
        runtime.block_on(serve(None))
    } else {
        native::run(&runtime)
    };
    #[cfg(not(feature = "native-ui"))]
    let result = runtime.block_on(serve());
    // Blocking socket reads can outlive the event loop. Only committed ranges are resumable.
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    #[cfg(windows)]
    if let Err(error) = &result
        && !args
            .iter()
            .any(|arg| arg == "--headless" || arg == "--minimized")
    {
        #[cfg(not(feature = "native-ui"))]
        window::report_error(&error.to_string());
        #[cfg(feature = "native-ui")]
        native::report_error(&error.to_string());
    }
    result
}
async fn serve(
    #[cfg(feature = "native-ui")] ready: Option<tokio::sync::oneshot::Sender<jobs::App>>,
) -> Result<(), Error> {
    let port = std::env::var("BURST_PORT")
        .unwrap_or_else(|_| "59284".into())
        .parse::<u16>()?;
    let root = std::env::var_os("BURST_PROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = ["LOCALAPPDATA", "APPDATA", "HOME"]
                .into_iter()
                .find_map(std::env::var_os)
                .unwrap_or_default();
            PathBuf::from(home).join("Burst")
        });
    let magnet = std::env::args()
        .nth(1)
        .filter(|link| link.starts_with("magnet:?") && link.len() <= 8192);
    let background = std::env::args().any(|arg| arg == "--headless" || arg == "--minimized");
    if std::env::args().any(|arg| arg == "--after-update") {
        for _ in 0..150 {
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => listener,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            let host = format!("http://127.0.0.1:{port}");
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(3))
                .build()?;
            let instance = client
                .get(format!("{host}/desktop-instance"))
                .send()
                .await
                .ok()
                .and_then(|response| response.error_for_status().ok());
            let is_burst = match instance {
                Some(response) => response
                    .json::<serde_json::Value>()
                    .await
                    .is_ok_and(|identity| identity["protocol"] == DESKTOP_PROTOCOL),
                None => false,
            };
            if !is_burst {
                return Err(format!(
                    "Burst could not open because port {port} is in use. If an earlier version of Burst is running, quit it completely and open Burst again."
                ).into());
            }
            if !background {
                client
                    .post(format!("{host}/show"))
                    .json(&serde_json::json!({"magnet": magnet}))
                    .send()
                    .await?
                    .error_for_status()?;
            }
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let app = jobs::Manager::open(root, port)?;
    app.resume_saved()?;
    let mut router = Router::new().route("/ws/{id}", get(api::socket));
    for path in [
        "updates",
        "settings",
        "interfaces",
        "speedtest",
        "url-type",
        "batch-scan",
        "batch-download",
        "analyze",
        "download",
        "active-jobs",
        "history",
        "verify-checksum",
        "file",
        "schedule",
        "schedules",
        "select-path",
        "select-torrent-file",
        "disk-space",
        "desktop-instance",
        "show",
        "shutdown",
    ] {
        router = router.route(&format!("/{path}"), any(api::handle));
    }
    for path in ["download", "torrent", "schedules", "settings", "history"] {
        router = router.route(&format!("/{path}/{{*tail}}"), any(api::handle));
    }
    let bundled = std::env::current_exe()?
        .parent()
        .unwrap()
        .join("frontend/dist");
    let ui = std::env::var_os("BURST_UI")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if bundled.join("index.html").exists() {
                bundled
            } else {
                PathBuf::from("frontend/dist")
            }
        });
    let router = router
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .fallback_service(ServeDir::new(ui))
        .with_state(app.clone());
    tokio::spawn(app.clone().tick());
    #[cfg(windows)]
    if std::env::var_os("BURST_PROFILE").is_none() {
        tray::start(app.clone())
    }
    #[cfg(feature = "native-ui")]
    if let Some(sender) = ready {
        sender
            .send(app.clone())
            .map_err(|_| "Window startup stopped")?;
    }
    #[cfg(not(feature = "native-ui"))]
    if !background {
        platform::show_link(&app, magnet.as_deref())?;
    }
    if std::env::var_os("BURST_NO_CLIPBOARD").is_none() {
        platform::monitor(app.clone())
    }
    let shutdown = app.clone();
    println!("Burst listening on http://127.0.0.1:{port}");
    tokio::select! {
    result=axum::serve(listener,router).into_future()=>result?,
    _=shutdown.shutdown.notified()=>{},
    _=tokio::signal::ctrl_c()=>{}
    }
    app.save()?;
    for job in app.jobs.lock().unwrap().values() {
        job.lock().unwrap()["_closing"] = true.into();
    }
    Ok(())
}
