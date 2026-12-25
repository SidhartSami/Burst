use super::jobs::App;
use burst::download::Error;
use serde_json::json;
use std::{process::Command, time::Duration};

#[cfg(feature = "native-ui")]
pub fn show_link(app: &App, magnet: Option<&str>) -> Result<(), Error> {
    app.event("show_window", json!({"magnet":magnet}));
    Ok(())
}

#[cfg(not(feature = "native-ui"))]
pub fn show_link(app: &App, magnet: Option<&str>) -> Result<(), Error> {
    let origin = format!("http://127.0.0.1:{}", app.port);
    let mut url = format!("{origin}/");
    if let Some(link) = magnet {
        url.push_str("#magnet=");
        url.push_str(
            &percent_encoding::utf8_percent_encode(link, percent_encoding::NON_ALPHANUMERIC)
                .to_string(),
        );
    }
    #[cfg(windows)]
    return super::window::show(app, origin, url, magnet.is_some());
    #[cfg(not(windows))]
    Ok(open::that(url)?)
}

pub fn pick(file: bool) -> Result<Option<String>, Error> {
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        #[cfg(not(feature = "native-ui"))]
        if file {
            return super::window::select_torrent();
        }
        let script = if file {
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='Torrent files|*.torrent'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Console]::Write($d.FileName)}"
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

pub fn chime() {
    if std::env::var_os("BURST_PROFILE").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let sound = exe.with_file_name("complete.wav");
    if !sound.is_file() {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
        };
        let path: Vec<_> = sound.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            PlaySoundW(
                path.as_ptr(),
                std::ptr::null_mut(),
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
    #[cfg(not(windows))]
    std::thread::spawn(move || {
        let player = if cfg!(target_os = "macos") {
            "afplay"
        } else {
            "paplay"
        };
        let _ = Command::new(player).arg(sound).status();
    });
}

#[cfg(windows)]
pub fn startup(enabled: bool) -> Result<(), Error> {
    use std::os::windows::process::CommandExt;
    if cfg!(test) || std::env::var_os("BURST_PROFILE").is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let reg = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?,
    )
    .join("System32/reg.exe");
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let command = || {
        let mut c = Command::new(&reg);
        c.creation_flags(0x08000000);
        c
    };
    let result = if enabled {
        command()
            .args([
                "add",
                key,
                "/v",
                "Burst",
                "/t",
                "REG_SZ",
                "/d",
                &format!(r#""{}" --minimized"#, exe.display()),
                "/f",
            ])
            .output()?
    } else {
        if !command()
            .args(["query", key, "/v", "Burst"])
            .output()?
            .status
            .success()
        {
            return Ok(());
        }
        command()
            .args(["delete", key, "/v", "Burst", "/f"])
            .output()?
    };
    if !result.status.success() {
        return Err("Windows could not update the Burst startup preference".into());
    }
    Ok(())
}
