use reqwest::{
    StatusCode,
    blocking::{Client, Response},
    header::{ACCEPT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE, RANGE},
};
use serde::Deserialize;
use std::{
    io::{self, Read, Seek, SeekFrom, Write},
    net::IpAddr,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};
use tempfile::NamedTempFile;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
const BLOCK: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
pub struct Download {
    pub url: String,
    pub output_path: PathBuf,
    #[serde(default)]
    pub interface_ips: Vec<IpAddr>,
}

fn connection(ip: Option<IpAddr>) -> Result<Client, Error> {
    Ok(Client::builder()
        .local_address(ip)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                attempt.error("Too many redirects")
            } else if attempt.url().scheme() == "http"
                && attempt.previous().iter().any(|url| url.scheme() == "https")
            {
                attempt.error("Refusing HTTPS downgrade")
            } else {
                attempt.follow()
            }
        }))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .build()?)
}

fn complete(mut response: Response, out: &mut NamedTempFile) -> Result<u64, Error> {
    if response.status() != StatusCode::OK {
        return Err(format!("Expected a full response, got {}", response.status()).into());
    }
    let expected = response.content_length();
    let n = io::copy(&mut response, out)?;
    if expected.is_some_and(|len| len != n) {
        return Err("Incomplete download".into());
    }
    Ok(n)
}

impl Download {
    pub fn run(&self) -> Result<u64, Error> {
        let parent = self.output_path.parent().ok_or("Missing destination")?;
        std::fs::create_dir_all(parent)?;
        let mut out = NamedTempFile::new_in(parent)?;
        let mut clients = self
            .interface_ips
            .iter()
            .copied()
            .map(|ip| connection(Some(ip)))
            .collect::<Result<Vec<_>, _>>()?;
        if clients.is_empty() {
            clients.push(connection(None)?)
        }
        let first = clients[0]
            .get(&self.url)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, "bytes=0-0")
            .send()?;
        let size = match first.status() {
            StatusCode::OK => complete(first, &mut out)?,
            StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
                let final_url = first.url().clone();
                let total = first
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("bytes 0-0/"))
                    .and_then(|v| v.parse::<u64>().ok());
                let tag = first
                    .headers()
                    .get(ETAG)
                    .and_then(|v| v.to_str().ok())
                    .filter(|t| t.starts_with('"') && t.ends_with('"'))
                    .map(str::to_owned);
                drop(first);
                // Without a strong validator two ranges could belong to different versions.
                match (total, tag) {
                    (Some(n), Some(etag)) if n > BLOCK => {
                        self.ranges(&clients, &out, n, &etag, &final_url)?;
                        n
                    }
                    _ => complete(
                        clients[0]
                            .get(final_url.clone())
                            .header(ACCEPT_ENCODING, "identity")
                            .send()?,
                        &mut out,
                    )?,
                }
            }
            status => return Err(format!("HTTP {status}").into()),
        };
        out.as_file().sync_all()?;
        out.persist(&self.output_path)?;
        Ok(size)
    }

    fn ranges(
        &self,
        clients: &[Client],
        out: &NamedTempFile,
        size: u64,
        etag: &str,
        final_url: &reqwest::Url,
    ) -> Result<(), Error> {
        out.as_file().set_len(size)?;
        let next = AtomicU64::new(0);
        thread::scope(|scope| {
            let mut workers = Vec::new();
            for client in clients.iter().cycle().take(
                (clients.len() * 2)
                    .min(16)
                    .min(size.div_ceil(BLOCK) as usize),
            ) {
                let next = &next;
                // Independent cursors allow simultaneous writes to disjoint byte ranges.
                let mut file = out.reopen()?;
                workers.push(scope.spawn(move || -> Result<(), Error> {
                    let mut buf = vec![0u8; BLOCK as usize];
                    loop {
                        let start = next.fetch_add(BLOCK, Ordering::Relaxed);
                        if start >= size {
                            return Ok(());
                        }
                        let end = (start + BLOCK).min(size) - 1;
                        let mut response = client
                            .get(&self.url)
                            .header(ACCEPT_ENCODING, "identity")
                            .header(RANGE, format!("bytes={start}-{end}"))
                            .header(IF_RANGE, etag)
                            .send()?;
                        let expected = format!("bytes {start}-{end}/{size}");
                        if response.url() != final_url
                            || response.status() != StatusCode::PARTIAL_CONTENT
                            || response
                                .headers()
                                .get(CONTENT_RANGE)
                                .and_then(|v| v.to_str().ok())
                                != Some(expected.as_str())
                            || response.headers().get(ETAG).is_some_and(|v| v != etag)
                        {
                            return Err("Range or file version changed".into());
                        }
                        let block = &mut buf[..(end - start + 1) as usize];
                        response.read_exact(block)?;
                        if response.read(&mut [0u8])? != 0 {
                            return Err("Excess range bytes".into());
                        }
                        file.seek(SeekFrom::Start(start))?;
                        file.write_all(block)?;
                    }
                }));
            }
            for worker in workers {
                worker.join().map_err(|_| "Transfer worker panicked")??;
            }
            Ok(())
        })
    }
}
