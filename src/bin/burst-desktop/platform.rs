use super::jobs::App;
use burst::download::Error;
use serde_json::json;
use std::{process::Command, time::Duration};

pub fn show(port: u16) -> Result<(), Error> {
    let url = format!("http://127.0.0.1:{port}/");
    #[cfg(windows)]
    for base in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(base) {
            let exe = std::path::PathBuf::from(dir).join("Microsoft/Edge/Application/msedge.exe");
            if exe.is_file() {
                Command::new(exe).arg(format!("--app={url}")).spawn()?;
                return Ok(());
            }
        }
    }
    open::that(url)?;
    Ok(())
}

pub fn pick(file: bool) -> Result<Option<String>, Error> {
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        let script = if file {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='BitTorrent|*.torrent'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
        } else {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.FolderBrowserDialog; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.SelectedPath)}"
        };
        Command::new("powershell.exe")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(0x08000000)
            .output()?
    };
    #[cfg(target_os = "macos")]
    let output = Command::new("osascript")
        .args([
            "-e",
            if file {
                "POSIX path of (choose file of type {\"torrent\"})"
            } else {
                "POSIX path of (choose folder)"
            },
        ])
        .output()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let output = Command::new("zenity")
        .args([
            "--file-selection",
            if file {
                "--file-filter=*.torrent"
            } else {
                "--directory"
            },
        ])
        .output()?;
    let text = String::from_utf8(output.stdout)?
        .trim()
        .trim_start_matches('\u{feff}')
        .to_owned();
    Ok((output.status.success() && !text.is_empty()).then_some(text))
}
pub fn monitor(app: App) {
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            std::thread::sleep(Duration::from_millis(900));
            if app.events.receiver_count() == 0
                || app.profile.lock().unwrap().settings["CLIPBOARD_MONITOR_ENABLED"] != true
            {
                continue;
            }
            if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                if text == last {
                    continue;
                }
                let link = text.trim();
                if link.len() <= 16384
                    && !link.contains(char::is_whitespace)
                    && reqwest::Url::parse(link)
                        .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "magnet"))
                {
                    app.event("clipboard_url", json!({"url":link}));
                }
                last = text;
            }
        }
    });
}
