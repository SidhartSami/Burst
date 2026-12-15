#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod actions;
mod api;
mod bt;
mod http;
mod jobs;
mod network;
mod pip;
mod platform;
mod profile;
#[cfg(windows)]
mod tray;
mod updates;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{any, get},
};
use burst::download::Error;
use std::path::PathBuf;
use tower_http::services::ServeDir;

fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = args.iter().position(|v| v != "pip").unwrap_or(args.len());
    if args.get(command).is_some_and(|v| v == "install") {
        return pip::install(&args[command + 1..]);
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(serve());
    // Blocking socket reads can outlive the event loop. Only committed ranges are resumable.
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    result
}
async fn serve() -> Result<(), Error> {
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
            let settings = client
                .get(format!("{host}/settings"))
                .send()
                .await?
                .json::<serde_json::Value>()
                .await?;
            if !settings["settings"]["DOWNLOAD_PATH"].is_string() {
                return Err(e.into());
            }
            if !background {
                platform::show_link(port, magnet.as_deref())?;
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
    if !background {
        platform::show_link(port, magnet.as_deref())?;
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
