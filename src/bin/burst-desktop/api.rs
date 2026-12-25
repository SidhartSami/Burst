use super::{
    actions, bt,
    jobs::{App, source, terminal, torrent},
    network, platform, profile,
};
use axum::{
    Json,
    body::Bytes,
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use burst::download::Error;
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, time::Duration};

pub fn trusted(headers: &HeaderMap, port: u16, show: bool) -> bool {
    let Some(host) = headers.get("host").and_then(|h| h.to_str().ok()) else {
        return false;
    };
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return false;
    }
    if let Some(origin) = headers.get("origin") {
        let Ok(origin) = origin.to_str() else {
            return false;
        };
        if origin == format!("http://{host}") {
            return true;
        }
        return show
            && (origin.starts_with("moz-extension://")
                || origin == "chrome-extension://dgikbcilhfjcdaemdnadnokpmfejhcjb");
    }
    headers
        .get("sec-fetch-site")
        .is_none_or(|h| h == "same-origin" || h == "none")
}

pub async fn socket(
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !trusted(&headers, app.port, false) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| feed(app, id, socket))
}
async fn feed(app: App, id: String, mut socket: WebSocket) {
    let mut rx = app.events.subscribe();
    let mut previous = Value::Null;
    loop {
        let mut finished = false;
        let data = match id.as_str() {
            "events" => tokio::select! {
            event=rx.recv()=>match event{Ok(event)=>event,Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>continue,Err(_)=>return},
            msg=socket.recv()=>match msg{Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,_=>return}
            },
            "interfaces" => {
                let list = json!(network::interfaces().unwrap_or_default());
                if list == previous {
                    tokio::select! {_=tokio::time::sleep(Duration::from_secs(2))=>continue,_=socket.recv()=>return}
                }
                previous = list.clone();
                json!({"interfaces":list})
            }
            _ => match app.find(&id) {
                Ok(job) => {
                    let v = job.lock().unwrap().clone();
                    finished = terminal(&v);
                    v
                }
                Err(_) => return,
            },
        };
        if socket
            .send(Message::Text(data.to_string().into()))
            .await
            .is_err()
            || finished
        {
            break;
        }
        if id != "events" {
            tokio::time::sleep(Duration::from_millis(500)).await
        }
    }
}
pub async fn handle(
    State(app): State<App>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    bytes: Bytes,
) -> Response {
    let path = uri.path();
    if !trusted(
        &headers,
        app.port,
        matches!(path, "/show" | "/settings") && (path == "/show" || method == Method::GET),
    ) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if path == "/updates"
        && method == Method::POST
        && (!headers.contains_key("origin")
            || headers.get("x-burst-action").is_none_or(|v| v != "update"))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let data = if bytes.is_empty() {
        json!({})
    } else {
        if !headers
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"))
        {
            return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
        }
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(v) if v.is_object() => v,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"detail":"Invalid JSON request"})),
                )
                    .into_response();
            }
        }
    };
    match dispatch(&app, method.as_str(), path, &query, data).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"detail":e.to_string()})),
        )
            .into_response(),
    }
}

pub(super) async fn dispatch(
    app: &App,
    method: &str,
    path: &str,
    q: &HashMap<String, String>,
    mut body: Value,
) -> Result<Value, Error> {
    let parts: Vec<_> = path.trim_matches('/').split('/').collect();
    let settings = || app.profile.lock().unwrap().settings.clone();
    let history = app.root.join("burst_history.json");
    let data = match (method, parts.as_slice()) {
        ("GET", ["updates"]) => super::updates::handle(app.clone(), None).await?,
        ("POST", ["updates"]) => {
            super::updates::handle(
                app.clone(),
                Some(
                    body["version"]
                        .as_str()
                        .ok_or("Missing version")?
                        .to_owned(),
                ),
            )
            .await?
        }
        ("GET", ["settings"]) => json!({"settings":settings()}),
        ("POST", ["settings"]) => {
            json!({"settings":app.profile.lock().unwrap().settings(Some(&body["settings"]))?})
        }
        ("POST", ["settings", "reset"]) => {
            json!({"settings":app.profile.lock().unwrap().settings(None)?})
        }
        ("POST", ["settings", "clipboard-monitor"]) => {
            let enabled = q.get("enabled").ok_or("Missing enabled")?.parse::<bool>()?;
            let changed = app
                .profile
                .lock()
                .unwrap()
                .settings(Some(&json!({"CLIPBOARD_MONITOR_ENABLED":enabled})))?;
            json!({"supported":true,"enabled":enabled,"settings":changed})
        }
        ("GET", ["interfaces"]) => {
            let list = if q.get("benchmark").is_some_and(|s| s == "true") {
                network::speeds(settings()).await?
            } else {
                network::interfaces()?
            };
            json!({"count":list.len(),"interfaces":list})
        }
        ("POST", ["speedtest"]) => json!({"results":network::speeds(settings()).await?}),
        ("GET", ["url-type"]) => {
            network::analyze(q.get("url").ok_or("Missing URL")?, None, "type").await?
        }
        ("POST", [mode @ ("analyze" | "batch-scan")]) => {
            network::analyze(source(&body), body["interface_ip"].as_str(), mode).await?
        }
        ("POST", ["batch-download"]) => {
            let mut ids = vec![];
            let mut errors = vec![];
            for url in body["urls"].as_array().ok_or("Missing URLs")? {
                let mut item = json!({"url":url,"output_path":body["output_path"],"interface_ips":body["interface_ips"]});
                if let Some(path) = body["output_path"].as_str() {
                    item["output_path"] = json!(format!("{path}/"))
                }
                match app.start(item, false) {
                    Ok(job) => ids.push(job["job_id"].clone()),
                    Err(e) => errors.push(e.to_string()),
                }
            }
            json!({"job_ids":ids,"errors":errors})
        }
        ("POST", ["torrent", "inspect"]) => {
            bt::inspect(
                app,
                body["torrent_path"]
                    .as_str()
                    .or_else(|| body["magnet_uri"].as_str())
                    .ok_or("Missing torrent source")?,
            )
            .await?
        }
        ("POST", ["download"]) | ("POST", ["torrent", "start"]) => {
            if path == "/torrent/start" {
                body["type"] = json!("torrent")
            }
            if path == "/download" && torrent(source(&body)) && body["wait_for_selection"].is_null()
            {
                body["wait_for_selection"] = json!(true)
            }
            app.start(body, false)?
        }
        ("GET", ["active-jobs"]) => json!({"job_ids":app.active()}),
        ("GET", ["history"]) => json!({"history":profile::read(&history,json!([]))?}),
        ("POST", ["history", "clear"]) => {
            burst::execute(json!({"operation":"history-clear","path":history}))
                .map(|_| json!({"status":"success"}))?
        }
        ("POST", ["verify-checksum"]) => {
            tokio::task::spawn_blocking(move || -> Result<Value, Error> {
                let check: burst::checksum::Checksum = serde_json::from_value(body)?;
                Ok(serde_json::to_value(check.verify())?)
            })
            .await??
        }
        ("DELETE", ["file"]) => {
            let path = body["file_path"].as_str().ok_or("Missing path")?;
            let saved = profile::read(&history, json!([]))?;
            if !saved.as_array().is_some_and(|entries| {
                entries
                    .iter()
                    .any(|v| v["output_path"] == path && v["status"] == "completed")
            }) {
                return Err("File is not a completed Burst download".into());
            }
            tokio::fs::remove_file(path).await?;
            json!({"success":true})
        }
        ("POST", ["schedule"]) => app.profile.lock().unwrap().add(body)?,
        ("GET", ["schedules"]) => json!({"schedules":app.profile.lock().unwrap().schedules}),
        ("GET", ["schedules", "missed"]) => json!({"missed":app.profile.lock().unwrap().missed}),
        ("DELETE", ["schedules", "missed"]) => {
            app.profile.lock().unwrap().missed.clear();
            json!({"status":"cleared"})
        }
        ("DELETE", ["schedules", id]) => {
            app.profile.lock().unwrap().remove(id)?;
            json!({"status":"cancelled","schedule_id":id})
        }
        ("GET", ["select-path" | "select-torrent-file"]) => {
            let file = path == "/select-torrent-file";
            let value = tokio::task::spawn_blocking(move || platform::pick(file)).await??;
            json!({"path":value})
        }
        ("GET", ["disk-space"]) => {
            let mut p = PathBuf::from(
                q.get("path")
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| settings()["DOWNLOAD_PATH"].as_str().unwrap_or(".").into()),
            );
            while !p.exists() && p.pop() {}
            let total = fs2::total_space(&p)?;
            let free = fs2::available_space(&p)?;
            json!({"path":p,"free_bytes":free,"total_bytes":total,"used_bytes":total-free})
        }
        ("GET", ["torrent" | "download", id]) => app.find(id)?.lock().unwrap().clone(),
        ("GET", ["torrent", id, "files"]) => {
            json!({"job_id":id,"files":app.find(id)?.lock().unwrap()["files"]})
        }
        ("POST", ["download", id, "interface", ip, "exclude"]) => {
            actions::update(app, id, "exclude", &json!({"interface_ip":ip}))?
        }
        ("POST", ["torrent", id, "files", op]) | ("POST", ["torrent" | "download", id, op]) => {
            actions::update(app, id, op, &body)?
        }
        ("GET", ["desktop-instance"]) => {
            json!({"protocol":super::DESKTOP_PROTOCOL,"version":env!("CARGO_PKG_VERSION")})
        }
        ("POST", ["show"]) => {
            let magnet = body["magnet"]
                .as_str()
                .filter(|link| link.starts_with("magnet:?") && link.len() <= 8192);
            platform::show_link(app, magnet)?;
            json!({"status":"success"})
        }
        ("POST", ["shutdown"]) => {
            app.save()?;
            app.shutdown.notify_one();
            json!({"status":"shutting_down"})
        }
        _ => return Err("Unknown endpoint".into()),
    };
    Ok(data)
}
