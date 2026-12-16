use super::jobs::{App, Job, update_progress};
use base64::{Engine, engine::general_purpose::STANDARD};
use burst::download::Error;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ListOnlyResponse, Session, SessionOptions,
};
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path, sync::Arc, time::Duration};
use tokio::time::{sleep, timeout};

async fn session(app: &App) -> Result<&Arc<Session>, Error> {
    let opts = SessionOptions {
        disable_dht_persistence: true,
        disable_dht: std::env::var_os("BURST_DISABLE_DHT").is_some(),
        ..Default::default()
    };
    Ok(app
        .torrents
        .get_or_try_init(|| Session::new_with_opts(app.root.clone(), opts))
        .await?)
}
async fn metadata(
    app: &App,
    url: &str,
    peer_bind_ips: Vec<std::net::IpAddr>,
) -> Result<ListOnlyResponse, Error> {
    let input = if url.starts_with("data:") {
        AddTorrent::from_bytes(
            STANDARD.decode(url.split_once(',').ok_or("Invalid torrent data")?.1)?,
        )
    } else if url.starts_with("magnet:")
        || url.starts_with("http://")
        || url.starts_with("https://")
    {
        AddTorrent::from_url(url.to_owned())
    } else {
        let file = Path::new(url);
        if !file
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("torrent"))
            || tokio::fs::metadata(file).await?.len() > 32 * 1024 * 1024
        {
            return Err("Expected a torrent file under 32 MiB".into());
        }
        AddTorrent::from_bytes(tokio::fs::read(file).await?)
    };
    let opts = AddTorrentOptions {
        list_only: true,
        peer_bind_ips,
        ..Default::default()
    };
    match timeout(
        Duration::from_secs(120),
        session(app).await?.add_torrent(input, Some(opts)),
    )
    .await??
    {
        AddTorrentResponse::ListOnly(info) => Ok(info),
        _ => Err("Torrent already active".into()),
    }
}
fn details(meta: &ListOnlyResponse) -> Result<Value, Error> {
    let mut files = vec![];
    let mut size = 0u64;
    for (i, f) in meta.info.iter_file_details()?.enumerate() {
        let path = f.filename.to_pathbuf()?;
        if path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid torrent path".into());
        }
        size = size.checked_add(f.len).ok_or("File sizes overflow")?;
        files.push(json!({"index":i,"path":path,"size":f.len,"priority":4,"wanted":true,"downloaded":0,"progress":0}));
    }
    let name = meta
        .info
        .name
        .as_ref()
        .map(|v| String::from_utf8_lossy(v.as_ref()).into_owned())
        .unwrap_or_else(|| "torrent".into());
    if name.contains(['/', '\\', ':']) || matches!(name.as_str(), "." | "..") {
        return Err("Invalid torrent name".into());
    }
    Ok(json!({"name":name,"total_size":size,"files":files,"info_hash":meta.info_hash.as_string()}))
}
pub async fn inspect(app: &App, url: &str) -> Result<Value, Error> {
    let mut info = details(&metadata(app, url, Vec::new()).await?)?;
    info["normalized_path"] = json!(url);
    Ok(info)
}
pub fn choose(v: &mut Value, op: &str, body: &Value) -> Result<Value, Error> {
    let files = v["files"].as_array().ok_or("Metadata not ready")?;
    let mut p = v["file_priorities"].clone();
    if !p.is_object() {
        p = json!({})
    }
    if op == "priorities" {
        for (index, priority) in body["priorities"].as_object().ok_or("Missing priorities")? {
            let i = index.parse::<usize>()?;
            if i >= files.len() || priority.as_u64().is_none_or(|n| n > 7) {
                return Err("File index or priority out of range".into());
            }
            p[i.to_string()] = priority.clone();
        }
    } else {
        let value = if op.starts_with("deselect") {
            0
        } else {
            let n = body["priority"].as_u64().unwrap_or(4);
            if !(1..=7).contains(&n) {
                return Err("Invalid priority".into());
            }
            n
        };
        let dir = if op.ends_with("-dir") {
            body["dir_path"].as_str().ok_or("Missing directory")?
        } else {
            ""
        };
        let dir = dir.replace('\\', "/").trim_matches('/').to_lowercase();
        let mut matched = false;
        for (i, f) in files.iter().enumerate() {
            let path = format!(
                "/{}",
                f["path"]
                    .as_str()
                    .unwrap_or("")
                    .replace('\\', "/")
                    .to_lowercase()
            );
            if dir.is_empty() || path.contains(&format!("/{dir}/")) {
                p[i.to_string()] = json!(value);
                matched = true
            }
        }
        if !matched {
            return Ok(json!({"status":"no_files_matched","file_priorities":p,"dir_path":dir}));
        }
    }
    let mut size = 0;
    for (i, f) in v["files"].as_array_mut().unwrap().iter_mut().enumerate() {
        let priority = p[i.to_string()].as_u64().unwrap_or(4);
        f["priority"] = json!(priority);
        f["wanted"] = json!(priority > 0);
        if priority > 0 {
            size += f["size"].as_u64().unwrap_or(0)
        }
    }
    v["file_priorities"] = p;
    v["selected_size"] = json!(size);
    v["expected_size"] = json!(size);
    Ok(
        json!({"status":"success","selected_size":size,"total_size":v["total_size"],"torrent_total_size":v["total_size"],"file_priorities":v["file_priorities"]}),
    )
}
fn selection(v: &Value) -> HashSet<usize> {
    v["files"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter_map(|(i, f)| (f["wanted"] == true).then_some(i))
        .collect()
}
fn source_addresses(job: &Value) -> Result<Vec<std::net::IpAddr>, Error> {
    let mut unique = HashSet::new();
    let mut ips = Vec::new();
    for item in job["interface_ips"].as_array().into_iter().flatten() {
        let ip = item.as_str().ok_or("Expected source IP address")?.parse()?;
        if unique.insert(ip) {
            ips.push(ip);
        }
    }
    Ok(ips)
}

fn file_weights(job: &Value) -> Vec<u8> {
    job["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| f["priority"].as_u64().unwrap_or(4) as u8)
        .collect()
}

pub async fn run(app: &App, job: &Job) -> Result<(), Error> {
    let input = job.lock().unwrap().clone();
    let url = input["url"].as_str().unwrap();
    let meta = tokio::select! {
    m=metadata(app,url, source_addresses(&input)?)=>m?,
    _=async{while job.lock().unwrap()["status"]!="cancelled"{sleep(Duration::from_millis(200)).await}}=>return Ok(())
    };
    let mut info = details(&meta)?;
    {
        let mut v = job.lock().unwrap();
        if v["status"] == "cancelled" {
            return Ok(());
        }
        v["filename"] = info["name"].take();
        v["total_size"] = info["total_size"].clone();
        v["torrent_total_size"] = info["total_size"].take();
        v["files"] = info["files"].take();
        let p = v["file_priorities"].take();
        choose(
            &mut v,
            "priorities",
            &json!({"priorities":if p.is_null(){json!({})}else{p}}),
        )?;
        if v["wait_for_selection"] == true {
            v["status"] = json!("waiting_for_selection")
        }
    }
    let (output, mut selected, mut weights, mut bound_ips) = loop {
        {
            let v = job.lock().unwrap();
            if v["status"] == "cancelled" {
                return Ok(());
            }
            if v["wait_for_selection"] != true
                && v["status"] != "paused"
                && !selection(&v).is_empty()
            {
                break (
                    v["output_path"].as_str().unwrap().to_string(),
                    selection(&v),
                    file_weights(&v),
                    source_addresses(&v)?,
                );
            }
        }
        sleep(Duration::from_millis(200)).await;
    };
    let output = if input["legacy_python_layout"] == true
        && meta
            .info
            .files
            .as_ref()
            .is_some_and(|files| files.len() > 1)
    {
        // libtorrent places a multi-file torrent under its metainfo root.
        let mut path = std::path::PathBuf::from(output);
        let name = meta
            .info
            .name
            .as_ref()
            .map(|name| String::from_utf8_lossy(name.as_ref()));
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            if !path
                .file_name()
                .is_some_and(|tail| tail.eq_ignore_ascii_case(name.as_ref()))
            {
                path.push(name.as_ref());
            }
        }
        path.to_str()
            .ok_or("Invalid Python torrent output path")?
            .to_owned()
    } else {
        output
    };
    let session = session(app).await?;
    let opts = AddTorrentOptions {
        output_folder: Some(output),
        only_files: Some(selected.iter().copied().collect()),
        peer_bind_ips: bound_ips.clone(),
        file_weights: Some(weights.clone()),
        initial_peers: Some(meta.seen_peers),
        overwrite: true,
        ..Default::default()
    };
    let handle = match session
        .add_torrent(AddTorrent::from_bytes(meta.torrent_bytes), Some(opts))
        .await?
    {
        AddTorrentResponse::Added(_, h) => h,
        _ => return Err("Torrent already active".into()),
    };
    let mut paused = false;
    let mut received = handle.peer_received_bytes();
    let mut last_sample = std::time::Instant::now();
    let result: Result<(), Error> = async {
        handle.wait_until_initialized().await?;
        loop {
            let (status, files, next_weights, next_ips) = {
                let v = job.lock().unwrap();
                (
                    v["status"].clone(),
                    selection(&v),
                    file_weights(&v),
                    source_addresses(&v)?,
                )
            };
            if status == "cancelled" {
                break;
            }
            let pause = status == "paused" || files.is_empty();
            let rebind = bound_ips != next_ips;
            if (pause || rebind) && !paused {
                session.pause(&handle).await?;
                paused = true
            }
            if rebind {
                bound_ips = next_ips;
                handle.set_peer_bind_ips(bound_ips.clone());
            }
            if weights != next_weights {
                weights = next_weights;
                handle.set_file_weights(weights.clone());
            }
            if !files.is_empty() && files != selected {
                session.update_only_files(&handle, &files).await?;
                selected = files
            }
            if !pause && paused {
                session.unpause(&handle).await?;
                paused = false
            }
            let stats = handle.stats();
            let now_received = handle.peer_received_bytes();
            let elapsed = last_sample.elapsed().as_secs_f64().max(0.001);
            let speeds = now_received
                .iter()
                .map(|(ip, bytes)| {
                    let previous = received.get(ip).copied().unwrap_or(0);
                    let rate = if pause {
                        0.0
                    } else {
                        bytes.saturating_sub(previous) as f64 / elapsed
                    };
                    (ip.to_string(), json!(rate))
                })
                .collect::<serde_json::Map<_, _>>();
            received = now_received;
            last_sample = std::time::Instant::now();
            if let Some(err) = stats.error {
                return Err(err.into());
            }
            {
                let mut v = job.lock().unwrap();
                if v["status"] == "cancelled" {
                    break;
                }
                if v["status"] != "paused" {
                    v["status"] = json!(if pause { "paused" } else { "downloading" })
                }
                let mut done = 0;
                for (f, n) in v["files"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .zip(stats.file_progress.iter())
                {
                    f["downloaded"] = json!(n);
                    f["progress"] =
                        json!(*n as f64 / f["size"].as_u64().unwrap_or(1).max(1) as f64);
                    if f["wanted"] == true {
                        done += *n
                    }
                }
                let total = v["selected_size"].as_u64().unwrap_or(0);
                update_progress(&mut v, done.min(total), total);
                v["speeds"] = json!(speeds);
                v["peers"] = json!(stats.live.map(|s| s.snapshot.peer_stats.live).unwrap_or(0));
                if stats.finished && !pause && total > 0 && done >= total {
                    break;
                }
            }
            sleep(Duration::from_millis(500)).await;
        }
        Ok(())
    }
    .await;
    session
        .delete(librqbit::api::TorrentIdOrHash::Id(handle.id()), false)
        .await?;
    result
}
#[test]
fn directory_selection() {
    let mut v = json!({"files":[{"path":"a/b/c","size":3},{"path":"a/bb/c","size":4}]});
    choose(&mut v, "deselect-dir", &json!({"dir_path":"B"})).unwrap();
    assert_eq!(v["selected_size"], 4);
    assert!(choose(&mut v, "priorities", &json!({"priorities":{"0":9}})).is_err());
    assert_eq!(selection(&v), HashSet::from([1]));
}
