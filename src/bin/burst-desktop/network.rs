use burst::download::Error;
use reqwest::{Client, Url};
use scraper::{Html, Selector};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    net::IpAddr,
    time::{Duration, Instant},
};

pub fn interfaces() -> Result<Vec<Value>, Error> {
    let mut found = vec![];
    for iface in if_addrs::get_if_addrs()? {
        let name = iface.name.to_lowercase();
        let IpAddr::V4(ip) = iface.ip() else { continue };
        if ip.is_loopback()
            || ip.is_link_local()
            || ip.is_unspecified()
            || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
            || [
                "virtual",
                "vmware",
                "hyper-v",
                "loopback",
                "wsl",
                "docker",
                "veth",
                "vpn",
                "tun",
                "tap",
                "tailscale",
                "wireguard",
                "zerotier",
                "openvpn",
            ]
            .iter()
            .any(|s| name.contains(s))
        {
            continue;
        }
        let kind = if name.contains("usb") || name.contains("rndis") {
            "USB"
        } else if name.contains("wi-fi") || name.contains("wifi") || name.starts_with("wl") {
            "WiFi"
        } else if name.contains("ethernet") || name.starts_with("en") || name.starts_with("eth") {
            "Ethernet"
        } else {
            "Unknown"
        };
        found.push(json!({"name":iface.name,"ip_address":ip,"is_up":true,"interface_type":kind}));
    }
    found.sort_by_key(|v| v["ip_address"].to_string());
    Ok(found)
}
fn client(ip: Option<IpAddr>, seconds: u64) -> Result<Client, Error> {
    Ok(Client::builder()
        .no_proxy()
        .local_address(ip)
        .user_agent("Burst Download Manager")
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
        .timeout(Duration::from_secs(seconds.clamp(1, 120)))
        .build()?)
}
pub async fn speeds(settings: Value) -> Result<Vec<Value>, Error> {
    let mut tasks = tokio::task::JoinSet::new();
    for mut v in interfaces()? {
        let settings = settings.clone();
        tasks.spawn(async move {
            let result: Result<f64, Error> = async {
                let start = Instant::now();
                let ip = v["ip_address"].as_str().unwrap().parse()?;
                let mut r = client(
                    Some(ip),
                    settings["SPEEDTEST_TIMEOUT"].as_u64().unwrap_or(20),
                )?
                .get(
                    settings["SPEEDTEST_URL"]
                        .as_str()
                        .ok_or("Missing speed test URL")?,
                )
                .send()
                .await?
                .error_for_status()?;
                let mut size = 0;
                while let Some(chunk) = r.chunk().await? {
                    size += chunk.len();
                }
                Ok(size as f64 / 1048576. / start.elapsed().as_secs_f64().max(0.001))
            }
            .await;
            v["speed_mb_s"] = json!(result.as_ref().copied().unwrap_or_default());
            v["error"] = json!(result.err().map(|e| e.to_string()));
            v
        });
    }
    let mut out = vec![];
    while let Some(task) = tasks.join_next().await {
        out.push(task?)
    }
    Ok(out)
}
pub fn filename(url: &Url) -> String {
    let raw = url.path().rsplit('/').next().unwrap_or("");
    let decoded = percent_encoding::percent_decode_str(raw).decode_utf8_lossy();
    let clean = decoded.trim_end_matches([' ', '.']);
    if clean.is_empty() || clean.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0']) {
        "download.bin".into()
    } else {
        clean.into()
    }
}
fn page(url: &Url, text: &str, scan: bool) -> Value {
    let html = Html::parse_document(text);
    if !scan {
        let title = html
            .select(&Selector::parse("title").unwrap())
            .next()
            .map(|e| e.text().collect::<String>());
        return json!({"type":"html_page","title":title});
    }
    let mut seen = HashSet::new();
    let mut files = vec![];
    let extensions = "exe msi zip rar 7z tar gz bz2 pdf doc docx xls xlsx ppt pptx png jpg jpeg gif bmp svg webp mp3 mp4 avi mkv mov wmv flac wav apk ipa dmg pkg deb rpm iso img m3u8 ts torrent";
    for tag in
        html.select(&Selector::parse("a[href],video[src],audio[src],source[src],img[src]").unwrap())
    {
        let Some(link) = tag.attr("href").or_else(|| tag.attr("src")) else {
            continue;
        };
        let Ok(mut link) = url.join(link) else {
            continue;
        };
        if !matches!(link.scheme(), "http" | "https") {
            continue;
        }
        link.set_fragment(None);
        let name = filename(&link);
        if tag.attr("download").is_none()
            && !name.rsplit_once('.').is_some_and(|(_, ext)| {
                extensions
                    .split_whitespace()
                    .any(|s| s.eq_ignore_ascii_case(ext))
            })
        {
            continue;
        }
        if seen.insert(link.clone()) {
            files.push(json!({"url":link.as_str(),"filename":name,"size_estimate":null}));
        }
    }
    json!({"total":files.len(),"urls":files,"error":null})
}
pub async fn analyze(url: &str, ip: Option<&str>, mode: &str) -> Result<Value, Error> {
    let probe = mode == "analyze";
    let mut req = client(ip.map(str::parse).transpose()?, 30)?
        .get(url)
        .header("Accept-Encoding", "identity");
    if probe {
        req = req.header("Range", "bytes=0-0")
    }
    let mut result = req.send().await?.error_for_status()?;
    let headers = result.headers();
    let get = |k: &str| headers.get(k).and_then(|h| h.to_str().ok());
    let mime = get("content-type").unwrap_or("");
    if probe {
        let range = get("content-range")
            .and_then(|v| v.strip_prefix("bytes 0-0/"))
            .and_then(|s| s.parse::<u64>().ok());
        return Ok(
            json!({"url":url,"final_url":result.url().as_str(),"content_length":range.or(result.content_length()).unwrap_or(0),"supports_ranges":result.status()==206&&range.is_some(),"content_type":mime,"etag":get("etag"),"last_modified":get("last-modified"),"range_error_reason":null}),
        );
    }
    if !mime.to_ascii_lowercase().contains("html") {
        return Ok(if mode == "batch-scan" {
            json!({"urls":[],"total":0,"error":"Not an HTML page"})
        } else {
            json!({"type":"file"})
        });
    }
    let mut body = vec![];
    while let Some(chunk) = result.chunk().await? {
        if body.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("Page exceeds 8 MiB scan limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(page(
        result.url(),
        &String::from_utf8_lossy(&body),
        mode == "batch-scan",
    ))
}
#[test]
fn batch_links() {
    let url = Url::parse("https://example.org/doc/").unwrap();
    let result = page(
        &url,
        r#"<a href="a.pdf"></a><a href="./a.pdf#x"></a><a href="javascript:x" download></a><audio src="/x.mp3"></audio>"#,
        true,
    );
    assert_eq!(result["total"], 2);
    assert_eq!(result["urls"][0]["url"], "https://example.org/doc/a.pdf");
    assert_eq!(filename(&url.join("..%2Ffile").unwrap()), "download.bin");
}
