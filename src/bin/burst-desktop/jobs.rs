use super::{
    bt, http, network,
    profile::{self, Profile},
};
use burst::download::Error;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::sync::{OnceCell, broadcast};
use uuid::Uuid;

pub type Job = Arc<Mutex<Value>>;
pub type App = Arc<Manager>;
pub struct Manager {
    restoring: std::sync::atomic::AtomicBool,
    pub jobs: Mutex<HashMap<String, Job>>,
    pub profile: Mutex<Profile>,
    pub events: broadcast::Sender<Value>,
    pub torrents: OnceCell<Arc<librqbit::Session>>,
    pub root: PathBuf,
    pub shutdown: tokio::sync::Notify,
    pub port: u16,
}
pub fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.
}
pub fn terminal(job: &Value) -> bool {
    matches!(
        job["status"].as_str(),
        Some("cancelled" | "completed" | "failed")
    )
}
pub fn update_progress(job: &mut Value, bytes: u64, total: u64) {
    let t = now();
    let elapsed = t - job["_last_at"].as_f64().unwrap_or(0.);
    if elapsed >= 0.35 {
        let speed = bytes.saturating_sub(job["_last_bytes"].as_u64().unwrap_or(0)) as f64 / elapsed;
        job["speed_combined"] = json!(speed);
        job["speed_combined_mb_s"] = json!(speed / 1048576.);
        job["eta_s"] = if speed > 0. {
            json!(total.saturating_sub(bytes) as f64 / speed)
        } else {
            Value::Null
        };
        job["_last_at"] = json!(t);
        job["_last_bytes"] = json!(bytes);
    }
    job["total_downloaded"] = json!(bytes);
    job["expected_size"] = json!(total);
    job["remaining_bytes"] = json!(total.saturating_sub(bytes));
    job["progress"] = json!(bytes as f64 / total.max(1) as f64);
}
pub fn source(v: &Value) -> &str {
    v["url"]
        .as_str()
        .or_else(|| v["magnet_uri"].as_str())
        .unwrap_or("")
        .trim()
}
pub fn torrent(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("magnet:")
        || lower.starts_with("data:application/x-bittorrent")
        || lower
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .ends_with(".torrent")
}
pub fn active_request(v: &Value) -> Value {
    let keys = [
        "url",
        "output_path",
        "job_id",
        "type",
        "interface_ips",
        "bandwidth_limits",
        "file_priorities",
        "wait_for_selection",
        "boosted",
        "legacy_python_layout",
    ];
    let mut out = json!({"paused":v["status"]=="paused"});
    for k in keys {
        out[k] = v[k].clone()
    }
    out
}
impl Manager {
    pub fn open(root: PathBuf, port: u16) -> Result<App, Error> {
        let profile = Profile::open(root.clone())?;
        Ok(Arc::new(Self {
            profile: Mutex::new(profile),
            root,
            port,
            restoring: Default::default(),
            jobs: Mutex::default(),
            events: broadcast::channel(128).0,
            torrents: OnceCell::new(),
            shutdown: tokio::sync::Notify::new(),
        }))
    }
    pub fn event(&self, kind: &str, data: Value) {
        let _ = self.events.send(json!({"type":kind,"data":data}));
    }
    pub fn find(&self, id: &str) -> Result<Job, Error> {
        self.jobs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or("Unknown job".into())
    }
    pub fn active(&self) -> Vec<String> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(id, j)| (!terminal(&j.lock().unwrap())).then_some(id.clone()))
            .collect()
    }
    pub fn save(&self) -> Result<(), Error> {
        if self.restoring.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(());
        }
        let jobs = self.jobs.lock().unwrap();
        let list: Vec<_> = jobs
            .values()
            .filter_map(|j| {
                let v = j.lock().unwrap();
                (!terminal(&v)).then(|| active_request(&v))
            })
            .collect();
        profile::write(&self.root.join("native-active.json"), &json!(list))
    }
    pub fn start(self: &App, mut request: Value, restore: bool) -> Result<Value, Error> {
        let url = source(&request).to_owned();
        let is_bt =
            torrent(&url) || request["type"] == "torrent" || request["magnet_uri"].is_string();
        let kind = if is_bt { "torrent" } else { "download" };
        let id = if restore {
            Uuid::parse_str(request["job_id"].as_str().ok_or("Missing job id")?)?
        } else {
            Uuid::new_v4()
        }
        .to_string();
        let mut path = PathBuf::from(
            request["output_path"]
                .as_str()
                .ok_or("Missing output path")?,
        );
        if path.as_os_str().is_empty() || url.is_empty() {
            return Err("Missing URL or path".into());
        }
        if !is_bt {
            let parsed = reqwest::Url::parse(&url)?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err("Unsupported URL".into());
            }
            if path.is_dir() || path.to_string_lossy().ends_with(['/', '\\']) {
                path.push(network::filename(&parsed))
            }
            if !restore && path.try_exists()? {
                if !request["schedule_id"].is_string()
                    || !matches!(request["repeat"].as_str(), Some("daily" | "weekly"))
                {
                    return Err("Destination already exists. Choose a new file name.".into());
                }
                // Keep earlier runs and their history paths intact.
                let stem = path
                    .file_stem()
                    .ok_or("Missing file name")?
                    .to_string_lossy();
                let suffix = path
                    .extension()
                    .map_or_else(String::new, |ext| format!(".{}", ext.to_string_lossy()));
                for index in 1u32.. {
                    let candidate = path.with_file_name(format!("{stem} ({index}){suffix}"));
                    if !candidate.try_exists()? {
                        path = candidate;
                        break;
                    }
                }
            }
        }
        let filename = path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("download.bin")
            .to_string();
        if !request["interface_ips"].is_array()
            || request["interface_ips"].as_array().unwrap().is_empty()
        {
            request["interface_ips"] = Value::Array(
                network::interfaces()?
                    .into_iter()
                    .map(|v| v["ip_address"].clone())
                    .collect(),
            );
        }
        if is_bt {
            request["magnet_uri"] = json!(url)
        }
        let status = if request["paused"] == true {
            "paused"
        } else if is_bt {
            "fetching_metadata"
        } else {
            "downloading"
        };
        let initial = json!({"job_id":id,"type":kind,"url":url,"output_path":path,"filename":filename,"status":status,"started_at":now(),"_last_at":now(),"total_downloaded":0,"speed_combined":0,"speed_combined_mb_s":0,"expected_size":0,"interfaces":{},"total_retries":0,"error":null});
        for (k, v) in initial.as_object().unwrap() {
            request[k] = v.clone()
        }
        if !is_bt {
            let mut interfaces = json!({});
            for ip in request["interface_ips"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
            {
                interfaces[ip] = json!({"ip_address":ip,"status":status,"downloaded":0,"speed_mb_s":0.0,"_time":now()});
            }
            request["interfaces"] = interfaces;
        }
        let handle = Arc::new(Mutex::new(request));
        {
            let mut jobs = self.jobs.lock().unwrap();
            if jobs.values().any(|j| {
                let j = j.lock().unwrap();
                !terminal(&j) && j["output_path"] == json!(path)
            }) {
                return Err("Destination already active".into());
            }
            jobs.insert(id.clone(), handle.clone());
        }
        if let Err(e) = self.save() {
            self.jobs.lock().unwrap().remove(&id);
            return Err(e);
        }
        let app = self.clone();
        tokio::spawn(async move {
            let outcome = if is_bt {
                bt::run(&app, &handle).await
            } else {
                let job = handle.clone();
                let state = app.clone();
                tokio::task::spawn_blocking(move || http::run(state, job))
                    .await
                    .unwrap_or_else(|e| Err(e.into()))
            };
            let mut snapshot = handle.lock().unwrap();
            if snapshot["_closing"] == true {
                return;
            }
            if snapshot["status"] != "cancelled" {
                match outcome {
                    Ok(()) => snapshot["status"] = json!("completed"),
                    Err(e) => {
                        snapshot["status"] = json!("failed");
                        snapshot["error"] = json!(e.to_string())
                    }
                }
            }
            snapshot["finished_at"] = json!(now());
            snapshot["speed_combined"] = json!(0);
            snapshot["speed_combined_mb_s"] = json!(0);
            let record = snapshot.clone();
            drop(snapshot);
            if record["status"] == "completed" {
                super::platform::chime();
            }
            if let Err(e) = burst::execute(
                json!({"operation":"history-save","path":app.root.join("burst_history.json"),"job":record}),
            ) {
                eprintln!("History: {e}")
            }
            #[cfg(feature = "native-ui")]
            app.event("transfer_finished",json!({"job_id":record["job_id"],"status":record["status"],"filename":record["filename"],"error":record["error"]}));
            if let Err(e) = app.save() {
                eprintln!("State: {e}")
            }
        });
        self.event("new_job", json!({"job_id":id}));
        Ok(json!({"job_id":id,"status":status,"type":kind}))
    }
    pub fn resume_saved(self: &App) -> Result<(), Error> {
        let data = profile::read(&self.root.join("native-active.json"), json!([]))?;
        // Keep the last complete snapshot intact if restoring any entry fails.
        self.restoring
            .store(true, std::sync::atomic::Ordering::Release);
        for job in data.as_array().ok_or("Invalid job state")? {
            self.start(job.clone(), true)?;
        }
        let marker = self.root.join("python-torrents-imported.json");
        let imported = !marker.exists() && self.import_python_torrents();
        self.restoring
            .store(false, std::sync::atomic::Ordering::Release);
        self.save()?;
        if imported {
            profile::write(&marker, &json!(true))?;
        }
        Ok(())
    }
    fn import_python_torrents(self: &App) -> bool {
        let legacy = self.root.join("burst_active_jobs.json");
        let records = match profile::read(&legacy, Value::Null) {
            Ok(records) => records,
            Err(error) => {
                eprintln!("Python torrent import: {error}");
                return false;
            }
        };
        let Some(torrents) = records["torrents"].as_array() else {
            return false;
        };
        for entry in torrents {
            if terminal(entry) {
                continue;
            }
            let (Some(id), Some(uri), Some(path)) = (
                entry["job_id"].as_str(),
                entry["magnet_uri"].as_str(),
                entry["output_path"].as_str(),
            ) else {
                continue;
            };
            let Ok(id) = Uuid::parse_str(id) else {
                continue;
            };
            if self.find(&id.to_string()).is_ok()
                || !torrent(uri)
                || !Path::new(path).is_absolute()
                || (!uri.starts_with("magnet:")
                    && !uri.starts_with("http://")
                    && !uri.starts_with("https://")
                    && !Path::new(uri).is_file())
            {
                continue;
            }
            let mut request = entry.clone();
            request["url"] = json!(uri);
            request["paused"] = json!(true);
            request["wait_for_selection"] = json!(false);
            request["legacy_python_layout"] = json!(true);
            if let Err(error) = self.start(request, true) {
                eprintln!("Python torrent {id}: {error}");
            }
        }
        true
    }
    pub async fn tick(self: App) {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            interval.tick().await;
            let due = self.profile.lock().unwrap().due(chrono::Local::now());
            match due {
                Ok(entries) => {
                    for entry in entries {
                        match self.start(entry.clone(),false){
 Ok(job)=>self.event("scheduled_start",json!({"job_id":job["job_id"],"schedule_id":entry["schedule_id"],"url":entry["url"],"filename":Path::new(entry["output_path"].as_str().unwrap_or("")).file_name().and_then(|f|f.to_str())})),
 Err(e)=>{eprintln!("Scheduled start: {e}");self.profile.lock().unwrap().missed.push(entry)}
 }
                    }
                }
                Err(e) => eprintln!("Schedule: {e}"),
            }
        }
    }
}
