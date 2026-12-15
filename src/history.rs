use serde_json::Value;
use std::{
    fs::{self, File},
    io,
    path::Path,
    sync::Mutex,
};
use tempfile::NamedTempFile;

static HISTORY_LOCK: Mutex<()> = Mutex::new(());

fn load(path: &Path) -> io::Result<Vec<Value>> {
    match File::open(path) {
        Ok(file) => Ok(serde_json::from_reader(file)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

pub fn update(path: &Path, job: Option<&Value>) -> io::Result<()> {
    let _guard = HISTORY_LOCK
        .lock()
        .map_err(|_| io::Error::other("History lock unavailable"))?;
    let Some(job) = job else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    };
    let mut entries = load(path)?;
    if entries.iter().any(|value| value["job_id"] == job["job_id"]) {
        return Ok(());
    }
    entries.insert(0, job.clone());
    entries.truncate(100);
    let mut temp = NamedTempFile::new_in(
        path.parent()
            .ok_or_else(|| io::Error::other("Missing history directory"))?,
    )?;
    serde_json::to_writer_pretty(&mut temp, &entries)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[test]
fn history_matches_desktop_order_and_cap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    let seed: Vec<_> = (0..100).map(|i| serde_json::json!({"job_id":i})).collect();
    fs::write(&path, serde_json::to_vec(&seed).unwrap()).unwrap();
    let new_job = serde_json::json!({"job_id":100,"name":"file"});
    update(&path, Some(&new_job)).unwrap();
    update(&path, Some(&new_job)).unwrap();
    let entries = load(&path).unwrap();
    assert_eq!(entries.len(), 100);
    assert_eq!(entries[0], new_job);
    assert_eq!(entries[99], seed[98]);
    fs::write(&path, b"invalid").unwrap();
    assert!(update(&path, Some(&new_job)).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"invalid");
    update(&path, None).unwrap();
    assert!(load(&path).unwrap().is_empty());
}
