//! Only the official repository can supply a plan. The UI supplies a version, never a URL or path.
use super::jobs::App;
use burst::download::Error;
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

const REPO: &str = "SidhartSami/Burst";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
// Keep the two release sets disjoint. A Rune client must never replace
// its executable with a WebView binary missing its matching web assets.
#[cfg(feature = "native-ui")]
const PREFIX: &str = "burst-rune-win-x64-";
#[cfg(not(feature = "native-ui"))]
const PREFIX: &str = "burst-win-x64-";
const CORE_FILES: &[&str] = &[
    "Burst.exe",
    "native_host.exe",
    "logo.ico",
    "logo.png",
    "complete.wav",
];
const PREVIEW: bool = false;

fn numbers(s: &str) -> Option<[u32; 3]> {
    let fields: Vec<u32> = s
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [a, b, c] = fields.try_into().ok()?;
    (format!("{a}.{b}.{c}") == s).then_some([a, b, c])
}
fn next(v: &Value) -> Option<&str> {
    if v["draft"] != false || v["prerelease"] != false {
        return None;
    }
    let name = v["tag_name"].as_str()?.strip_prefix("desktop-v")?;
    let target = numbers(name)?;
    (target > numbers(CURRENT)? || PREVIEW && name == CURRENT).then_some(name)
}
fn destination(name: &str) -> Option<PathBuf> {
    let file = name.strip_prefix(PREFIX)?;
    if CORE_FILES.contains(&file) {
        return Some(file.into());
    }
    #[cfg(feature = "native-ui")]
    return None;
    #[cfg(not(feature = "native-ui"))]
    Some(match file {
        "ui-index.html" | "ui-logo.png" => Path::new("frontend/dist").join(&file[3..]),
        _ => {
            let asset = file.strip_prefix("asset-")?;
            if !asset.starts_with("index-")
                || asset.len() > 120
                || !(asset.ends_with(".js") || asset.ends_with(".css"))
                || !asset
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            {
                return None;
            }
            Path::new("frontend/dist/assets").join(asset)
        }
    })
}
struct FileSpec {
    path: PathBuf,
    name: String,
    hash: String,
    size: u64,
}
fn digest(mut reader: impl Read) -> io::Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut reader, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
fn plan(root: &Path, release: &Value) -> Result<Vec<FileSpec>, Error> {
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    for asset in release["assets"].as_array().ok_or("Missing assets")? {
        let name = asset["name"].as_str().unwrap_or_default();
        if !name.starts_with(PREFIX) {
            continue;
        }
        let path = destination(name).ok_or("Unexpected update filename")?;
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err("Duplicate release file".into());
        }
        let hash = asset["digest"]
            .as_str()
            .and_then(|v| v.strip_prefix("sha256:"))
            .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Release is missing a SHA-256 digest")?;
        let size = asset["size"]
            .as_u64()
            .filter(|&n| n > 0 && n <= 64 * 1024 * 1024)
            .ok_or("Invalid asset size")?;
        total += size;
        if total > 128 * 1024 * 1024 {
            return Err("Release too large".into());
        }
        let local = root.join(&path);
        if local.is_file()
            && local.metadata()?.len() == size
            && digest(fs::File::open(&local)?)? == hash
        {
            continue;
        }
        files.push(FileSpec {
            path,
            name: name.to_owned(),
            hash: hash.to_owned(),
            size,
        });
    }
    for name in CORE_FILES {
        if !seen.contains(&format!("{PREFIX}{}", name.to_ascii_lowercase())) {
            return Err("The Windows update is incomplete".into());
        }
    }
    #[cfg(not(feature = "native-ui"))]
    {
        for required in ["ui-index.html", "ui-logo.png"] {
            if !seen.contains(&format!("{PREFIX}{required}")) {
                return Err("The Windows update is incomplete".into());
            }
        }
        for ext in [".js", ".css"] {
            if !seen.iter().any(|f| f.ends_with(ext)) {
                return Err("Missing UI assets".into());
            }
        }
        files.sort_by_key(|f| f.path.ends_with("index.html"));
    }
    #[cfg(feature = "native-ui")]
    files.sort_by_key(|f| f.path.ends_with("Burst.exe"));
    Ok(files)
}
fn stage(spec: &FileSpec, input: impl Read, path: &Path) -> Result<(), Error> {
    let mut temp = fs::File::create_new(path)?;
    let n = io::copy(&mut input.take(spec.size + 1), &mut temp)?;
    temp.sync_all()?;
    drop(temp);
    if n != spec.size || digest(fs::File::open(path)?)? != spec.hash {
        return Err("Download integrity check failed".into());
    }
    Ok(())
}
fn publish(
    root: &Path,
    dir: &Path,
    files: &[FileSpec],
    restart: impl FnOnce() -> io::Result<()>,
) -> Result<(), Error> {
    let mut changes = vec![];
    let mut restart = Some(restart);
    for (i, spec) in files.iter().enumerate() {
        let target = root.join(&spec.path);
        let backup = dir.join(format!("old-{i}"));
        let result = (|| -> io::Result<()> {
            let existed = target.try_exists()?;
            if existed {
                fs::rename(&target, &backup)?;
            }
            changes.push((target.clone(), existed.then_some(backup)));
            fs::rename(dir.join(i.to_string()), &target)?;
            if i + 1 == files.len() {
                restart.take().unwrap()()?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            let mut restored = true;
            for (file, old) in changes.into_iter().rev() {
                if file.exists() {
                    restored &= fs::remove_file(&file).is_ok()
                }
                if let Some(old) = old {
                    restored &= fs::rename(old, file).is_ok()
                }
            }
            if !restored {
                return Err(format!(
                    "Rollback incomplete. Recovery copies are in {}",
                    dir.display()
                )
                .into());
            }
            return Err(e.into());
        }
    }
    Ok(())
}

fn client() -> Result<Client, Error> {
    Ok(Client::builder()
        .https_only(true)
        .user_agent("Burst-Desktop")
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(8))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5
                && attempt.url().scheme() == "https"
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.error("Unexpected download host")
            }
        }))
        .build()?)
}
fn run(app: App, requested: Option<String>) -> Result<Value, Error> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.try_lock().map_err(|_| "Update already in progress")?;
    let client = client()?;
    let release: Value = client
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .timeout(Duration::from_secs(12))
        .send()?
        .error_for_status()?
        .json()?;
    let Some(version) = next(&release) else {
        if requested.is_some() {
            return Err("Release changed. Check again.".into());
        }
        return Ok(json!({"available":false,"current":CURRENT}));
    };
    let exe = std::env::current_exe()?;
    let root = exe.parent().ok_or("Missing installation directory")?;
    let packaged = cfg!(all(windows, target_arch = "x86_64"))
        && exe.file_name() == Some(std::ffi::OsStr::new("Burst.exe"))
        && if cfg!(feature = "native-ui") {
            root.join("native_host.exe").is_file()
        } else {
            root.join("frontend/dist/index.html").is_file()
        };
    if !packaged {
        if requested.is_some() {
            return Err("This package requires a manual update".into());
        }
        return Ok(json!({"available":true,"version":version,"manual":true}));
    }
    #[cfg(feature = "native-ui")]
    if !release["assets"].as_array().is_some_and(|assets| {
        assets.iter().any(|a| {
            a["name"]
                .as_str()
                .is_some_and(|name| name.starts_with(PREFIX))
        })
    }) {
        if requested.is_some() {
            return Err("This release requires a manual update".into());
        }
        return Ok(json!({"available":true,"version":version,"manual":true}));
    }
    let files = plan(root, &release)?;
    if requested.is_none() {
        return Ok(
            json!({"available":!files.is_empty(),"version":version,"files":files.len(),"bytes":files.iter().map(|f|f.size).sum::<u64>()}),
        );
    }
    if requested.as_deref() != Some(version) || files.is_empty() {
        return Err("Release changed. Check again.".into());
    }
    if !app.active().is_empty() {
        return Err("Finish or cancel your active downloads before updating.".into());
    }
    let tmp = tempfile::Builder::new()
        .prefix(".burst-update-")
        .tempdir_in(root)
        .map_err(|_| "Burst needs a writable install folder. Use the per-user build.")?;
    for (i, file) in files.iter().enumerate() {
        let response = client
            .get(format!(
                "https://github.com/{REPO}/releases/download/desktop-v{version}/{}",
                file.name
            ))
            .send()?
            .error_for_status()?;
        stage(file, response, &tmp.path().join(i.to_string()))?;
    }
    let jobs = app.jobs.lock().unwrap();
    if jobs
        .values()
        .any(|j| !super::jobs::terminal(&j.lock().unwrap()))
    {
        return Err("A download started. Try again later.".into());
    }
    if let Err(e) = publish(root, tmp.path(), &files, || {
        std::process::Command::new(&exe)
            .args(["--after-update", "--minimized"])
            .spawn()
            .map(|_| ())
    }) {
        if e.to_string().starts_with("Rollback incomplete") {
            let _ = tmp.keep();
        }
        return Err(e);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(550));
        app.shutdown.notify_one()
    });
    Ok(json!({"restarting":true}))
}
pub async fn handle(app: App, requested: Option<String>) -> Result<Value, Error> {
    tokio::task::spawn_blocking(move || run(app, requested)).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_tags_only() {
        for (tag, allowed) in [
            ("desktop-v2.0.2", true),
            ("desktop-v2.0.1", false),
            ("desktop-v2.10.0", true),
            ("desktop-v1.9.0", false),
            ("desktop-v2.0.2-rc", false),
            ("v2.0.0", false),
            ("desktop-v2.00.1", false),
        ] {
            let mut r = json!({"tag_name":tag,"draft":false,"prerelease":false});
            assert_eq!(next(&r).is_some(), allowed);
            r["prerelease"] = true.into();
            assert!(next(&r).is_none());
        }
    }
    #[test]
    fn only_changed_files_are_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let hash = digest(&b"original"[..]).unwrap();
        let mut list = Vec::new();
        let names = CORE_FILES.iter().copied();
        #[cfg(not(feature = "native-ui"))]
        let names = names.chain([
            "ui-index.html",
            "ui-logo.png",
            "asset-index-hash.js",
            "asset-index-hash.css",
        ]);
        for name in names {
            let name = format!("{PREFIX}{name}");
            let path = root.join(destination(&name).unwrap());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"original").unwrap();
            list.push(json!({"name":name,"size":8,"digest":format!("sha256:{hash}")}));
        }
        assert!(plan(root, &json!({"assets": &list[1..]})).is_err());
        #[cfg(feature = "native-ui")]
        {
            assert!(destination("burst-win-x64-Burst.exe").is_none());
            assert!(destination(&format!("{PREFIX}ui-index.html")).is_none());
        }
        let release = json!({"assets":list});
        assert!(plan(root, &release).unwrap().is_empty());
        fs::write(root.join("logo.png"), b"modified").unwrap();
        let files = plan(root, &release).unwrap();
        assert_eq!(files.len(), 1);
        assert!(stage(&files[0], &b"tampered"[..], &root.join("bad")).is_err());
        let tmp = tempfile::tempdir_in(root).unwrap();
        stage(&files[0], &b"original"[..], &tmp.path().join("0")).unwrap();
        publish(root, tmp.path(), &files, || Ok(())).unwrap();
        assert!(plan(root, &release).unwrap().is_empty());
        for name in [
            "../Burst.exe",
            "asset-index-../evil.js",
            "asset-index-:foo.js",
            "burst_settings.json",
        ] {
            assert!(destination(&format!("{PREFIX}{name}")).is_none());
        }
    }
    #[test]
    fn failed_swap_restores_prior_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir_in(root.path()).unwrap();
        let mut group = vec![];
        for name in ["Burst.exe", "native_host.exe"] {
            fs::write(root.path().join(name), b"old").unwrap();
            group.push(FileSpec {
                path: name.into(),
                name: name.into(),
                size: 3,
                hash: String::new(),
            });
        }
        fs::write(dir.path().join("0"), b"new").unwrap();
        assert!(publish(root.path(), dir.path(), &group, || Ok(())).is_err());
        for item in group {
            assert_eq!(fs::read(root.path().join(item.path)).unwrap(), b"old")
        }
    }
}
