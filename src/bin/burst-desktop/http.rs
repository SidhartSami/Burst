use super::{
    jobs::{App, Job, now, update_progress},
    profile,
};
use burst::{download::Error, merge::Merge};
use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::{ACCEPT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, RANGE},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

fn check(job: &Job) -> Result<(), Error> {
    loop {
        let state = job.lock().unwrap();
        if state["_closing"] == true {
            return Err("Shutdown".into());
        }
        match state["status"].as_str() {
            Some("paused") => {}
            Some("cancelled") => return Err("Cancelled".into()),
            _ => return Ok(()),
        }
        drop(state);
        thread::sleep(Duration::from_millis(100));
    }
}
fn ips(job: &Job) -> Vec<String> {
    let v = job.lock().unwrap();
    let mut ips: Vec<_> = v["interface_ips"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    if ips.is_empty() {
        ips.push("default".into())
    }
    ips
}
fn client(ip: &str, timeout: u64) -> Result<Client, Error> {
    let bind = if ip == "default" {
        None
    } else {
        Some(ip.parse()?)
    };
    Ok(Client::builder()
        .no_proxy()
        .local_address(bind)
        .user_agent("Burst Download Manager")
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 10
                || (a.url().scheme() == "http"
                    && a.previous().iter().any(|u| u.scheme() == "https"))
            {
                a.error("Unsafe redirect or redirect loop")
            } else {
                a.follow()
            }
        }))
        .timeout(Duration::from_secs(timeout.max(1)))
        .build()?)
}
const COPY_BUFFER_SIZE: usize = 64 * 1024;

fn copy(
    job: &Job,
    ip: &str,
    mut r: Response,
    output: &mut NamedTempFile,
    length: Option<u64>,
    stream: bool,
    buf: &mut [u8],
) -> Result<u64, Error> {
    let mut n = 0u64;
    loop {
        check(job)?;
        let read = r.read(buf)?;
        if read == 0 {
            break;
        }
        n += read as u64;
        if length.is_some_and(|size| n > size) {
            return Err("Response exceeded requested length".into());
        }
        output.write_all(&buf[..read])?;
        let delay = {
            let mut v = job.lock().unwrap();
            let limit = v["bandwidth_limits"][ip].as_f64().unwrap_or_default();
            let progress = &mut v["interfaces"][ip];
            let timestamp = now();
            if progress.is_null() {
                *progress = json!({"ip_address":ip,"downloaded":0})
            }
            if progress["downloaded"] == 0 {
                progress["_time"] = json!(timestamp);
            }
            if progress["status"] != "downloading" {
                progress["status"] = json!("downloading");
            }
            let bytes = progress["downloaded"].as_u64().unwrap_or_default() + read as u64;
            progress["downloaded"] = json!(bytes);
            progress["speed_mb_s"] = json!(
                bytes as f64
                    / 1048576.
                    / (timestamp - progress["_time"].as_f64().unwrap_or(0.)).max(0.01)
            );
            let wait = if limit > 0. {
                let budget = progress["_budget"].as_f64().unwrap_or(0.);
                let next = budget.max(timestamp) + read as f64 / limit;
                progress["_budget"] = json!(next);
                (next - now()).max(0.)
            } else {
                0.
            };
            if stream {
                update_progress(&mut v, n, length.unwrap_or(0))
            }
            wait
        };
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < delay {
            check(job)?;
            thread::sleep(Duration::from_millis(10));
        }
    }
    if length.is_some_and(|size| n != size) {
        return Err("Incomplete response".into());
    }
    Ok(n)
}
fn free(parent: &Path, needed: u64) -> Result<(), Error> {
    if fs2::available_space(parent)? < needed {
        return Err("Insufficient disk space for download and assembly".into());
    }
    Ok(())
}
pub fn run(app: App, job: Job) -> Result<(), Error> {
    let settings = app.profile.lock().unwrap().settings.clone();
    let request = job.lock().unwrap().clone();
    let url = request["url"].as_str().unwrap();
    let path = PathBuf::from(request["output_path"].as_str().unwrap());
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let dir = parent.join(format!(".burst-{}", request["job_id"].as_str().unwrap()));
    let timeout = settings["REQUEST_TIMEOUT_SECONDS"].as_u64().unwrap_or(60);
    let retries = settings["RETRY_ATTEMPTS"]
        .as_u64()
        .unwrap_or(3)
        .clamp(1, 20);
    let block = settings["BASE_CHUNK_SIZE"]
        .as_u64()
        .unwrap_or(2097152)
        .clamp(262144, 8388608);
    check(&job)?;
    let mut initial = None;
    for ip in ips(&job) {
        let c = client(&ip, timeout)?;
        if let Ok(r) = c
            .get(url)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, "bytes=0-0")
            .send()
            .and_then(Response::error_for_status)
        {
            initial = Some((ip, c, r));
            break;
        }
    }
    let (ip, c, r) = initial.ok_or("All interfaces failed during HTTP probe")?;
    let total = r
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("bytes 0-0/"))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let etag = r
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .filter(|s| s.starts_with('"') && s.ends_with('"'))
        .unwrap_or("")
        .to_string();
    let target = r.url().clone();
    if r.status() != 206 || total == 0 || etag.is_empty() {
        let full = if r.status() == 200 {
            r
        } else {
            drop(r);
            c.get(url).header(ACCEPT_ENCODING, "identity").send()?
        };
        if full.status() != 200 {
            return Err("Invalid non-range response".into());
        }
        let len = full.content_length();
        free(parent, len.unwrap_or(0))?;
        let mut temp = NamedTempFile::new_in(parent)?;
        let mut buf = vec![0; COPY_BUFFER_SIZE];
        let n = copy(&job, &ip, full, &mut temp, len, true, &mut buf)?;
        temp.as_file().sync_all()?;
        check(&job)?;
        temp.persist_noclobber(&path)?;
        update_progress(&mut job.lock().unwrap(), n, n);
        return Ok(());
    }
    drop(r);
    let count = total.div_ceil(block);
    if count > 1_000_000 {
        return Err("Too many file ranges".into());
    }
    fs::create_dir_all(&dir)?;
    let metadata =
        json!({"url":url,"target":target.as_str(),"etag":etag,"size":total,"block":block});
    let manifest = dir.join("manifest.json");
    let resume = profile::read(&manifest, Value::Null)? == metadata;
    let paths: Vec<_> = (0..count).map(|i| dir.join(format!("{i}.part"))).collect();
    let sizes: Vec<_> = (0..count).map(|i| (total - i * block).min(block)).collect();
    let mut queue = vec![];
    let mut restored = 0;
    let mut map = json!({"committed_count":0,"total_chunks":count,"is_aggregated":count>200,"chunks":{},"buckets":[],"num_buckets":count.min(50)});
    if count > 200 {
        for i in 0..50 {
            let a = i * count / 50;
            let b = (i + 1) * count / 50;
            map["buckets"].as_array_mut().unwrap().push(json!({"bucket_index":i,"start_chunk":a,"end_chunk":b-1,"total_chunks":b-a,"committed_count":0,"percent":0}));
        }
    }
    for i in 0..count as usize {
        if resume && paths[i].metadata().is_ok_and(|m| m.len() == sizes[i]) {
            restored += sizes[i];
            committed(&mut map, i, "restored");
        } else {
            if paths[i].exists() {
                fs::remove_file(&paths[i])?
            }
            queue.push(i);
            if count <= 200 {
                map["chunks"][i.to_string()] = json!({"status":"PENDING"})
            }
        }
    }
    free(parent, total.saturating_add(total - restored))?;
    profile::write(&manifest, &metadata)?;
    {
        let mut j = job.lock().unwrap();
        j["chunk_map"] = map;
        j["supports_ranges"] = json!(true);
        j["_last_bytes"] = json!(restored);
        update_progress(&mut j, restored, total);
    }
    let pending = queue.len();
    queue.reverse();
    let queue = Mutex::new(queue);
    let failed = AtomicBool::new(false);
    let workers = (ips(&job).len() * 2).clamp(2, 16).min(pending);
    let outcome = thread::scope(|scope| -> Result<(), Error> {
        let mut handles = vec![];
        for worker in 0..workers {
            let task = |worker: usize| -> Result<(), Error> {
                let mut pool = std::collections::HashMap::new();
                let mut buf = vec![0; COPY_BUFFER_SIZE];
                loop {
                    check(&job)?;
                    if failed.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let Some(index) = queue.lock().unwrap().pop() else {
                        return Ok(());
                    };
                    let start = index as u64 * block;
                    let end = start + sizes[index] - 1;
                    let mut attempt = 0;
                    loop {
                        check(&job)?;
                        let choices = ips(&job);
                        let ip = &choices[(worker + attempt) % choices.len()];
                        if !pool.contains_key(ip) {
                            pool.insert(ip.clone(), client(ip, timeout)?);
                        }
                        let result = (|| -> Result<(), Error> {
                            let r = pool[ip]
                                .get(target.clone())
                                .header(ACCEPT_ENCODING, "identity")
                                .header(RANGE, format!("bytes={start}-{end}"))
                                .header(IF_RANGE, &etag)
                                .send()?;
                            if r.status() != StatusCode::PARTIAL_CONTENT
                                || r.url() != &target
                                || r.headers().get(CONTENT_RANGE).and_then(|h| h.to_str().ok())
                                    != Some(format!("bytes {start}-{end}/{total}").as_str())
                                || r.headers().get(ETAG).is_some_and(|v| v != etag.as_str())
                            {
                                return Err(
                                    "Server changed the file or returned a wrong byte range".into(),
                                );
                            }
                            let mut temp = NamedTempFile::new_in(&dir)?;
                            copy(&job, ip, r, &mut temp, Some(sizes[index]), false, &mut buf)?;
                            if settings["ENABLE_CHUNK_FSYNC"] == true {
                                temp.as_file().sync_all()?
                            }
                            temp.persist(&paths[index])?;
                            Ok(())
                        })();
                        match result {
                            Ok(()) => {
                                let mut j = job.lock().unwrap();
                                committed(&mut j["chunk_map"], index, ip);
                                let n = j["total_downloaded"].as_u64().unwrap() + sizes[index];
                                update_progress(&mut j, n, total);
                                break;
                            }
                            Err(e) => {
                                attempt += 1;
                                if attempt >= retries as usize || failed.load(Ordering::Relaxed) {
                                    failed.store(true, Ordering::Relaxed);
                                    return Err(e);
                                }
                                {
                                    let mut j = job.lock().unwrap();
                                    j["total_retries"] =
                                        json!(j["total_retries"].as_u64().unwrap_or(0) + 1);
                                }
                                thread::sleep(Duration::from_millis(250 << attempt.min(5)));
                            }
                        }
                    }
                }
            };
            handles.push(scope.spawn(move || task(worker)));
        }
        for task in handles {
            task.join().map_err(|_| "Worker crashed")??
        }
        Ok(())
    });
    if job.lock().unwrap()["status"] == "cancelled" {
        cleanup(&paths, &manifest, &dir);
        return Ok(());
    }
    outcome?;
    check(&job)?;
    job.lock().unwrap()["status"] = json!("merging");
    let merge = Merge {
        chunk_paths: paths,
        output_path: path,
        expected_size: total,
        expected_chunk_sizes: Some(sizes),
    };
    merge.publish(false)?;
    cleanup(&merge.chunk_paths, &manifest, &dir);
    Ok(())
}
fn cleanup(paths: &[PathBuf], manifest: &Path, dir: &Path) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_file(manifest);
    let _ = fs::remove_dir(dir);
}
fn committed(map: &mut Value, i: usize, ip: &str) {
    map["committed_count"] = json!(map["committed_count"].as_u64().unwrap() + 1);
    if map["is_aggregated"] == true {
        let index = ((i + 1) * 50 - 1) / map["total_chunks"].as_u64().unwrap() as usize;
        let b = &mut map["buckets"][index];
        let n = b["committed_count"].as_u64().unwrap() + 1;
        b["committed_count"] = json!(n);
        b["dominant_interface"] = json!(ip);
        b["percent"] = json!(100 * n / b["total_chunks"].as_u64().unwrap());
    } else {
        map["chunks"][i.to_string()] = json!({"status":"COMPLETE","committed_interface":ip})
    }
}
