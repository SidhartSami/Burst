use burst::download::Error;
use chrono::{DateTime, Days, Local, NaiveDateTime, Utc};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

pub fn write(path: &Path, data: &Value) -> Result<(), Error> {
    let mut temp = NamedTempFile::new_in(path.parent().ok_or("Invalid file path")?)?;
    serde_json::to_writer_pretty(&mut temp, data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
pub fn read(path: &Path, default: Value) -> Result<Value, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(default),
        Err(err) => Err(err.into()),
    }
}
fn defaults() -> Value {
    let mut data: Value = serde_json::from_str(include_str!("defaults.json")).unwrap();
    if !cfg!(windows) {
        data["DOWNLOAD_PATH"] =
            json!(PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads"))
    }
    data
}
fn merge(mut settings: Value, patch: &Value) -> Value {
    for (k, v) in settings.as_object_mut().unwrap() {
        if let Some(x) = patch.get(k) {
            if (v.is_string() && x.is_string())
                || (v.is_number() && x.is_number())
                || (v.is_boolean() && x.is_boolean())
            {
                *v = x.clone()
            }
        }
    }
    settings
}
fn time(s: &str) -> Result<DateTime<Local>, Error> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(t.with_timezone(&Local));
    }
    let t = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M"))?;
    t.and_local_timezone(Local)
        .earliest()
        .ok_or("Invalid local schedule time".into())
}
pub struct Profile {
    pub root: PathBuf,
    pub settings: Value,
    pub schedules: Vec<Value>,
    pub missed: Vec<Value>,
}
impl Profile {
    pub fn open(root: PathBuf) -> Result<Self, Error> {
        fs::create_dir_all(&root)?;
        let mut saved = read(&root.join("burst_settings.json"), json!({}))?;
        if saved["SINGLE_INTERFACE_RECONNECT_TIMEOUT"].as_f64() == Some(180.) {
            saved["SINGLE_INTERFACE_RECONNECT_TIMEOUT"] = json!(0.)
        }
        let schedules = serde_json::from_value(read(&root.join("schedules.json"), json!([]))?)?;
        let mut profile = Self {
            root,
            settings: merge(defaults(), &saved),
            schedules,
            missed: vec![],
        };
        profile.missed = profile.due(Local::now())?;
        Ok(profile)
    }
    pub fn settings(&mut self, patch: Option<&Value>) -> Result<Value, Error> {
        let updated = patch.map_or_else(defaults, |p| merge(self.settings.clone(), p));
        #[cfg(windows)]
        let changed = updated["START_ON_BOOT"] != self.settings["START_ON_BOOT"];
        #[cfg(windows)]
        if changed {
            super::platform::startup(updated["START_ON_BOOT"] == true)?;
        }
        if let Err(error) = write(&self.root.join("burst_settings.json"), &updated) {
            #[cfg(windows)]
            if changed {
                let _ = super::platform::startup(self.settings["START_ON_BOOT"] == true);
            }
            return Err(error);
        }
        self.settings = updated.clone();
        Ok(updated)
    }
    fn store(&mut self, mut items: Vec<Value>) -> Result<(), Error> {
        items.sort_by_key(|x| time(x["scheduled_time"].as_str().unwrap_or_default()).ok());
        write(&self.root.join("schedules.json"), &json!(items))?;
        self.schedules = items;
        Ok(())
    }
    pub fn add(&mut self, mut entry: Value) -> Result<Value, Error> {
        time(entry["scheduled_time"].as_str().ok_or("Missing time")?)?;
        if entry["url"].as_str().unwrap_or("").is_empty()
            || entry["output_path"].as_str().unwrap_or("").is_empty()
        {
            return Err("Missing URL or path".into());
        }
        if entry["repeat"].is_null() {
            entry["repeat"] = json!("once")
        }
        if !matches!(entry["repeat"].as_str(), Some("once" | "daily" | "weekly")) {
            return Err("Invalid repeat".into());
        }
        entry["schedule_id"] = json!(Uuid::new_v4().to_string());
        entry["created_at"] = json!(Utc::now().to_rfc3339());
        let mut items = self.schedules.clone();
        items.push(entry.clone());
        self.store(items)?;
        Ok(entry)
    }
    pub fn remove(&mut self, id: &str) -> Result<(), Error> {
        let mut items = self.schedules.clone();
        items.retain(|v| v["schedule_id"] != id);
        if items.len() == self.schedules.len() {
            return Err("Unknown schedule".into());
        }
        self.store(items)
    }
    pub fn due(&mut self, now: DateTime<Local>) -> Result<Vec<Value>, Error> {
        let mut ready = vec![];
        let mut pending = vec![];
        for item in &self.schedules {
            let mut next = time(item["scheduled_time"].as_str().ok_or("Missing time")?)?;
            if next > now {
                pending.push(item.clone());
                continue;
            }
            ready.push(item.clone());
            let days = match item["repeat"].as_str() {
                Some("daily") => 1,
                Some("weekly") => 7,
                _ => continue,
            };
            while next <= now {
                next = next
                    .checked_add_days(Days::new(days))
                    .or_else(|| next.checked_add_signed(chrono::Duration::days(days as i64)))
                    .ok_or("Time overflow")?;
            }
            let mut updated = item.clone();
            updated["scheduled_time"] = json!(next.to_rfc3339());
            pending.push(updated);
        }
        if !ready.is_empty() {
            self.store(pending)?
        }
        Ok(ready)
    }
}

#[test]
fn settings_and_recurrence_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Profile::open(dir.path().into()).unwrap();
    p.settings(Some(&json!({"THEME_MODE":"dark","UNKNOWN":42})))
        .unwrap();
    for repeat in ["once", "daily", "weekly"] {
        p.add(json!({"url":"https://example.org","output_path":"file","repeat":repeat,"scheduled_time":"2025-01-01T10:30"})).unwrap();
    }
    let mut p = Profile::open(dir.path().into()).unwrap();
    assert_eq!(p.settings["THEME_MODE"], "dark");
    assert!(p.settings.get("UNKNOWN").is_none());
    assert_eq!(p.missed.len(), 3);
    assert_eq!(p.schedules.len(), 2);
    assert!(p.due(Local::now()).unwrap().is_empty());
    let id = p.schedules[0]["schedule_id"].as_str().unwrap().to_string();
    p.remove(&id).unwrap();
    assert_eq!(p.schedules.len(), 1);
}
