//! Single-message host for Chrome and Firefox.
use burst::download::Error;
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

fn read_frame(mut reader: impl Read) -> Result<Value, Error> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix)?;
    let len = u32::from_ne_bytes(prefix) as usize;
    if len > 1024 * 1024 {
        return Err("Message too large".into());
    }
    let mut data = vec![0; len];
    reader.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

fn destination(url: &Url) -> Result<(String, bool), Error> {
    let magnet = url.scheme() == "magnet";
    let torrent = url.path().to_ascii_lowercase().ends_with(".torrent");
    let name = if magnet {
        url.query_pairs()
            .find(|(k, _)| k == "dn")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    } else if matches!(url.scheme(), "http" | "https") {
        let mut name =
            percent_encoding::percent_decode_str(url.path().rsplit('/').next().unwrap_or(""))
                .decode_utf8_lossy()
                .into_owned();
        if torrent {
            name.truncate(name.len() - 8)
        }
        name
    } else {
        return Err("Expected an HTTP, HTTPS or magnet link".into());
    };
    let name = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.']);
    let safe = if name.is_empty() || name.contains([':', '\0', '*', '?', '"', '<', '>', '|']) {
        if magnet || torrent {
            "torrent"
        } else {
            "download.bin"
        }
    } else {
        name
    };
    Ok((safe.to_owned(), magnet || torrent))
}

fn ensure_running(dir: &Path, port: u16) -> Result<(), Error> {
    let available = || {
        std::net::TcpStream::connect_timeout(
            &([127, 0, 0, 1], port).into(),
            Duration::from_millis(250),
        )
        .is_ok()
    };
    if available() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let app = dir.join("Burst.exe");
        if app.is_file() {
            std::process::Command::new(app)
                .arg("--headless")
                .creation_flags(0x08000000)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()?;
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(200));
                if available() {
                    return Ok(());
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = dir;
    Err("Install and open Burst Desktop, then try again.".into())
}

fn handle(message: Value) -> Result<Value, Error> {
    let link = message["url"].as_str().unwrap_or("").trim();
    if link.is_empty() {
        return Err("No URL provided".into());
    }
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or("Missing install directory")?;
    let port = std::env::var("BURST_PORT")
        .unwrap_or_else(|_| "59284".into())
        .parse::<u16>()?;
    let api = format!("http://127.0.0.1:{port}");
    ensure_running(dir, port)?;
    if matches!(link, "BURST_INTERNAL_CHECK" | "__ping__") {
        return Ok(json!({"success":true,"ping":"pong"}));
    }
    let (name, select) = destination(&Url::parse(link)?)?;
    let token = std::fs::read_to_string(dir.join("session.token")).unwrap_or_default();
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .build()?;
    let get = |path: &str| -> Result<Value, Error> {
        Ok(client
            .get(format!("{api}/{path}"))
            .header("X-Burst-Token", token.trim())
            .send()?
            .error_for_status()?
            .json()?)
    };
    let interfaces = get("interfaces?benchmark=false")?;
    let mut ips: Vec<_> = interfaces["interfaces"]
        .as_array()
        .ok_or("Missing interfaces")?
        .iter()
        .filter_map(|i| i["ip_address"].as_str())
        .collect();
    if Url::parse(link)?.host_str() == Some("127.0.0.1") {
        ips = vec!["127.0.0.1"];
    }
    let settings = get("settings")?;
    let folder = settings["settings"]["DOWNLOAD_PATH"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Configure a download folder in Burst")?;
    let mut payload =
        json!({"url":link,"interface_ips":ips,"output_path":Path::new(folder).join(name)});
    if select {
        payload["wait_for_selection"] = json!(true)
    }
    let response = client
        .post(format!("{api}/download"))
        .header("X-Burst-Token", token.trim())
        .json(&payload)
        .send()?;
    if !response.status().is_success() {
        return Err(format!("Burst returned {}", response.status()).into());
    }
    Ok(json!({"success":true,"data":response.json::<Value>()?}))
}

fn main() -> Result<(), Error> {
    let result = read_frame(io::stdin().lock())
        .and_then(handle)
        .unwrap_or_else(|e| json!({"success":false,"error":e.to_string()}));
    let bytes = serde_json::to_vec(&result)?;
    let mut out = io::stdout().lock();
    out.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}

#[test]
fn names_and_selection() {
    for (link, name, select) in [
        ("https://example.org/a%20b.TORRENT?q=1", "a b", true),
        ("magnet:?dn=..%2Fexample+file", "example file", true),
        ("https://example.org/%2E%2E", "download.bin", false),
        ("https://example.org/a.zip#title", "a.zip", false),
    ] {
        assert_eq!(
            destination(&Url::parse(link).unwrap()).unwrap(),
            (name.to_string(), select)
        );
    }
}

#[test]
fn framed_input() {
    assert!(read_frame(&u32::MAX.to_ne_bytes()[..]).is_err());
    assert!(read_frame(&[1, 0][..]).is_err());
    let data = br#"{"url":"__ping__"}"#;
    let frame = [&(data.len() as u32).to_ne_bytes()[..], data].concat();
    assert_eq!(read_frame(frame.as_slice()).unwrap()["url"], "__ping__");
}
