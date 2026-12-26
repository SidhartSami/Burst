use super::*;
use chrono::{Days, Local};

pub(super) const ADVANCED: [(&str, &str, &str, f64, &str); 7] = [
    ("Chunking", "BASE_CHUNK_SIZE", "Chunk size", 1048576., "MB"),
    ("Chunking", "MIN_CHUNK_SIZE", "Minimum chunk", 1024., "KB"),
    (
        "Chunking",
        "MAX_CHUNK_SIZE",
        "Maximum chunk",
        1048576.,
        "MB",
    ),
    (
        "Rebalancing",
        "WEIGHT_REBALANCE_INTERVAL_SECONDS",
        "Rebalance interval",
        1.,
        "sec",
    ),
    (
        "Rebalancing",
        "MIN_INTERFACE_SPEED_THRESHOLD",
        "Minimum speed",
        1. / 1024.,
        "KB/s",
    ),
    (
        "Rebalancing",
        "SLOW_INTERFACE_GRACE_PERIOD",
        "Grace period",
        1.,
        "sec",
    ),
    (
        "Network recovery",
        "SINGLE_INTERFACE_RECONNECT_TIMEOUT",
        "Reconnect timeout",
        1.,
        "sec",
    ),
];

fn folder(path: &str) -> String {
    if path.is_empty() || path.ends_with(['/', '\\']) {
        path.into()
    } else {
        format!("{path}/")
    }
}
impl State {
    pub(super) fn set(&mut self, key: &str, value: &str) {
        if key == "date" {
            self.fields.remove("calendar_cursor");
        }
        self.fields
            .entry(key.into())
            .or_default()
            .replace_text(value);
    }
    pub(super) fn field(&self, key: &str) -> String {
        self.fields
            .get(key)
            .map(|v| v.text.trim().to_owned())
            .unwrap_or_default()
    }
    pub(super) fn apply_settings(&mut self, v: Value) {
        let path = val(&v, "DOWNLOAD_PATH");
        let previous = val(&self.settings, "DOWNLOAD_PATH");
        for key in ["path", "schedule_path"] {
            if self.field(key).is_empty() || self.field(key) == folder(&previous) {
                self.set(key, &folder(&path));
            }
        }
        self.set("default_path", &path);
        for (_, key, _, scale, _) in ADVANCED {
            self.set(key, &(number(&v, key) / scale).to_string());
        }
        self.startup = None;
        self.settings = v;
    }
    pub(super) fn save(&mut self) {
        let mut patch = self.settings.clone();
        if let Some(start) = self.startup {
            patch["START_ON_BOOT"] = json!(start);
        }
        if self.field("default_path").is_empty() {
            self.notice = "Choose a download folder.".into();
            return;
        }
        patch["DOWNLOAD_PATH"] = json!(self.field("default_path"));
        for (_, key, label, scale, _) in ADVANCED {
            let Ok(n) = self.field(key).parse::<f64>() else {
                self.notice = format!("Invalid {label}");
                return;
            };
            let n = n * scale;
            if !n.is_finite() || n < 0. || (key.ends_with("CHUNK_SIZE") && n < 1.) {
                self.notice = format!("Invalid {label}");
                return;
            }
            patch[key] = if n.fract() == 0. {
                json!(n as u64)
            } else {
                json!(n)
            };
        }
        if number(&patch, "MIN_CHUNK_SIZE") > number(&patch, "BASE_CHUNK_SIZE")
            || number(&patch, "MAX_CHUNK_SIZE") < number(&patch, "BASE_CHUNK_SIZE")
        {
            self.notice = "Chunk size must be between minimum and maximum.".into();
            return;
        }
        self.post("/settings", json!({"settings":patch}));
    }
    pub(super) fn reset_date(&mut self) {
        use chrono::Timelike;
        let now = Local::now();
        let time = now + chrono::Duration::minutes((30 - now.minute() % 30) as i64);
        self.set("date", &time.format("%Y-%m-%d").to_string());
        self.set("time", &time.format("%H:%M").to_string());
        self.set("repeat", "once");
    }
    pub(super) fn day(&mut self, n: u64) {
        self.set(
            "date",
            &(Local::now().date_naive() + Days::new(n)).to_string(),
        );
    }
    pub(super) fn schedule(&mut self) {
        let date = format!("{}T{}", self.field("date"), self.field("time"));
        if chrono::NaiveDateTime::parse_from_str(&date, "%Y-%m-%dT%H:%M")
            .map_or(true, |d| d <= Local::now().naive_local())
        {
            self.notice = "Choose a future date and time.".into();
            return;
        }
        self.post("/schedule",json!({"url":self.field("schedule_url"),"scheduled_time":date,"output_path":self.field("schedule_path"),"interface_ips":self.ips(),"bandwidth_limits":self.limits,"repeat":self.field("repeat")}));
    }
    pub(super) fn ips(&self) -> Vec<String> {
        self.interfaces
            .iter()
            .map(|i| val(i, "ip_address"))
            .filter(|ip| !self.excluded.contains(ip))
            .collect()
    }
    pub(super) fn navigate(&mut self, page: Page) {
        self.menu = None;
        self.pinned = false;
        self.verify = None;
        self.verification = None;
        self.page = page;
        self.dialog = Dialog::None;
        self.notice.clear();
        if page == Page::History {
            self.get("/history");
        }
        if page == Page::Settings {
            self.get("/settings");
        }
    }
    pub(super) fn refresh(&mut self, snapshots: Vec<Value>) {
        let live: HashSet<_> = snapshots
            .iter()
            .filter_map(|j| j["job_id"].as_str())
            .collect();
        for old in &self.jobs {
            if !live.contains(old["job_id"].as_str().unwrap_or_default()) {
                let id = val(old, "job_id");
                self.expanded.remove(&id);
                self.traces.remove(&id);
                if self.dialog == Dialog::Torrent(id.clone()) {
                    self.dialog = Dialog::None;
                }
            }
        }
        for job in &snapshots {
            let id = val(job, "job_id");
            if job["wait_for_selection"] == true
                && self.dialog == Dialog::None
                && !self.jobs.iter().any(|j| j["job_id"] == id)
            {
                self.set("torrent_path", &val(job, "output_path"));
                self.dialog = Dialog::Torrent(id.clone());
            }
            let samples = self.traces.entry(id).or_default();
            if samples.len() >= 60 {
                samples.pop_front();
            }
            samples.push_back(
                list(job, "interface_ips")
                    .iter()
                    .filter_map(|ip| {
                        let ip = ip.as_str()?;
                        Some((
                            ip.to_owned(),
                            if job["status"] == "paused" {
                                0.
                            } else if job["type"] == "torrent" {
                                number(&job["speeds"], ip) / 1048576.
                            } else {
                                number(&job["interfaces"][ip], "speed_mb_s")
                            },
                        ))
                    })
                    .collect(),
            );
        }
        self.jobs = snapshots;
    }
    pub(super) fn get(&mut self, path: &str) {
        self.request("GET", path, json!({}));
    }
    pub(super) fn post(&mut self, path: &str, v: Value) {
        self.request("POST", path, v);
    }
    pub(super) fn request(&mut self, method: &'static str, path: &str, body: Value) {
        let Some(b) = self.backend.clone() else {
            return;
        };
        let path = path.to_owned();
        if !self.pending.insert(path.clone()) {
            return;
        }
        let mut query = HashMap::new();
        if path == "/url-type" {
            query.insert("url".into(), val(&body, "url"));
        }
        // Immediate appearance/startup changes must not discard unsaved fields.
        let quick_setting = path == "/settings"
            && method == "POST"
            && body["settings"].get("DOWNLOAD_PATH").is_none();
        let check = if path == "/verify-checksum" {
            self.verify.clone().map(|id| (id, val(&body, "expected")))
        } else {
            None
        };
        let url = val(&body, "url");
        b.runtime.spawn(async move {
            let result = api::dispatch(&b.engine, method, &path, &query, body)
                .await
                .map_err(|e| e.to_string());
            b.window.update(move |s, _| {
                s.pending.remove(&path);
                if matches!(path.as_str(), "/url-type" | "/batch-scan") && s.field("url") != url {
                    return;
                }
                match result {
                    Ok(v) if check.is_some() => {
                        s.verification = check.map(|(job, hash)| (job, hash, v));
                    }
                    Err(_) if path == "/speedtest" => {}
                    Ok(mut v) if quick_setting => s.settings = v["settings"].take(),
                    Ok(v) => s.response(&path, v),
                    Err(_) if path == "/url-type" => s.start(),
                    Err(_) if path == "/updates" && method == "GET" => {}
                    Err(e) => s.notice = e,
                }
            });
        });
    }
    fn response(&mut self, path: &str, v: Value) {
        match path {
            "/url-type" => {
                if v["type"] == "html_page" {
                    self.dialog = Dialog::Html
                } else {
                    self.start()
                }
            }
            "/batch-scan" => {
                self.batch = list(&v, "urls");
                self.skipped.clear();
                self.set("search", "");
                if self.batch.is_empty() {
                    self.notice = "No downloadable files found on this page.".into();
                    self.dialog = Dialog::None;
                } else {
                    self.dialog = Dialog::Batch;
                }
            }
            "/batch-download" | "/download" | "/torrent/start" => {
                if path == "/batch-download" {
                    self.dialog = Dialog::None;
                    self.notice = list(&v, "errors")
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                self.page = Page::Active;
                self.set("url", "");
                self.set("path", &folder(&val(&self.settings, "DOWNLOAD_PATH")));
            }
            "/speedtest" => {
                for result in list(&v, "results") {
                    if let Some(i) = self
                        .interfaces
                        .iter_mut()
                        .find(|i| i["ip_address"] == result["ip_address"])
                    {
                        i["speed_mb_s"] = result["speed_mb_s"].clone();
                    }
                }
            }
            "/history" => self.history = list(&v, "history"),
            "/file" | "/history/clear" => {
                self.notice = "Done".into();
                self.get("/history");
            }
            "/settings" | "/settings/reset" => self.apply_settings(v["settings"].clone()),
            "/schedule" => {
                self.notice = "Download scheduled".into();
                self.set("schedule_url", "");
                self.reset_date();
            }
            "/updates" => self.update = v,
            _ => {}
        }
    }
    pub(super) fn submit(&mut self) {
        let url = self.field("url").trim_matches('"').to_owned();
        if url.is_empty() {
            self.notice = "Enter a download link.".into();
            return;
        }
        if self.pending.contains("/download") || self.pending.contains("/url-type") {
            return;
        }
        self.set("url", &url);
        self.notice.clear();
        if jobs::torrent(&url) {
            self.start()
        } else {
            self.request("GET", "/url-type", json!({"url":url}));
        }
    }
    pub(super) fn start(&mut self) {
        let url = self.field("url");
        let torrent = jobs::torrent(&url);
        let mut path = self.field("path");
        if path.is_empty() {
            self.notice = "Choose a download folder.".into();
            return;
        }
        if torrent && (path.ends_with(['/', '\\']) || std::path::Path::new(&path).is_dir()) {
            let name = reqwest::Url::parse(&url)
                .ok()
                .and_then(|u| {
                    u.query_pairs()
                        .find(|(k, _)| k == "dn")
                        .map(|(_, v)| v.into_owned())
                })
                .or_else(|| {
                    std::path::Path::new(&url)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                })
                .unwrap_or_default();
            let name = name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
            let name = name.trim_matches(['.', ' ']);
            path = folder(&path)
                + if name.is_empty() || name.starts_with("magnet-") {
                    "torrent-download"
                } else {
                    name
                };
        }
        self.dialog = Dialog::None;
        self.post("/download",json!({"url":url,"output_path":path,"interface_ips":self.ips(),"bandwidth_limits":self.limits,"wait_for_selection":torrent}));
    }
    pub(super) fn queue(&mut self) {
        let urls: Vec<_> = self
            .batch
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.skipped.contains(i))
            .map(|(_, f)| val(f, "url"))
            .collect();
        if urls.is_empty() {
            return;
        }
        self.post(
            "/batch-download",
            json!({"urls":urls,"output_path":self.field("path"),"interface_ips":self.ips()}),
        );
    }
    pub(super) fn resume_torrent(&mut self, id: String) {
        let path = self.field("torrent_path");
        if path.is_empty() {
            self.notice = "Choose a folder.".into();
            return;
        }
        let Some(b) = self.backend.clone() else {
            return;
        };
        if self
            .pending
            .iter()
            .any(|k| k == "resume" || k.starts_with(&format!("/torrent/{id}/")))
        {
            self.notice = "Wait for the selection to finish saving.".into();
            return;
        }
        self.pending.insert("resume".into());
        b.runtime.spawn(async move {
            let result = (|| {
                super::super::actions::update(&b.engine, &id, "path", &json!({"path":path}))?;
                super::super::actions::update(&b.engine, &id, "resume", &json!({}))
            })()
            .map_err(|e| e.to_string());
            b.window.update(move |s, _| {
                s.pending.remove("resume");
                match result {
                    Ok(_) => s.dialog = Dialog::None,
                    Err(e) => s.notice = e,
                }
            });
        });
    }
}
