use super::jobs::App;
use burst::download::Error;
use std::{
    path::PathBuf,
    sync::{Mutex, mpsc},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::{
        EventLoopBuilderExtWindows, IconExtWindows, WindowBuilderExtWindows, WindowExtWindows,
    },
    window::{Icon, Window, WindowBuilder},
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

enum Command {
    Show { url: String, magnet: bool },
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    PickTorrent(mpsc::Sender<Result<Option<String>, Error>>),
}

static WINDOW: Mutex<Option<EventLoopProxy<Command>>> = Mutex::new(None);

pub fn show(app: &App, origin: String, url: String, magnet: bool) -> Result<(), Error> {
    let mut window = WINDOW.lock().unwrap();
    if window.is_none() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let profile = app.root.join("desktop-webview");
        std::thread::Builder::new()
            .name("burst-window".into())
            .spawn(move || {
                let event_loop = EventLoopBuilder::<Command>::with_user_event()
                    .with_any_thread(true)
                    .build();
                let proxy = event_loop.create_proxy();
                if sender.send(proxy.clone()).is_err() {
                    return;
                }
                let mut desktop: Option<(WebView, Window)> = None;
                event_loop.run(move |event, target, control_flow| {
                    *control_flow = ControlFlow::Wait;
                    match event {
                        Event::UserEvent(Command::Show { url, magnet }) => {
                            if let Some((view, window)) = &desktop {
                                if magnet && let Err(error) = view.load_url(&url) {
                                    report_error(&format!("Burst could not open the magnet link. {error}"));
                                }
                                activate(window);
                            } else {
                                match create_window(target, &origin, &url, profile.clone(), proxy.clone()) {
                                    Ok((view, window)) => {
                                        activate(&window);
                                        desktop = Some((view, window));
                                    }
                                    Err(error) => report_error(&format!(
                                        "Burst could not create its window. Check that the Microsoft Edge WebView2 Runtime is installed.\n\n{error}"
                                    )),
                                }
                            }
                        }
                        Event::UserEvent(command) => {
                            if let Some((_, window)) = &desktop {
                                match command {
                                    Command::PickTorrent(reply) => { let _ = reply.send(pick_torrent(window)); }
                                    Command::Drag => { let _ = window.drag_window(); }
                                    Command::Minimize => window.set_minimized(true),
                                    Command::ToggleMaximize => window.set_maximized(!window.is_maximized()),
                                    Command::Close => window.set_visible(false),
                                    Command::Show { .. } => unreachable!(),
                                }
                            }
                        }
                        Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                            if let Some((_, window)) = &desktop {
                                window.set_visible(false);
                            }
                        }
                        _ => {}
                    }
                });
            })?;
        *window = Some(receiver.recv()?);
    }
    window
        .as_ref()
        .unwrap()
        .send_event(Command::Show { url, magnet })
        .map_err(|_| "The Burst window thread has stopped".into())
}

pub fn select_torrent() -> Result<Option<String>, Error> {
    let (reply, result) = mpsc::channel();
    let proxy = WINDOW
        .lock()
        .unwrap()
        .clone()
        .ok_or("Burst window unavailable")?;
    proxy
        .send_event(Command::PickTorrent(reply))
        .map_err(|_| "Window closed")?;
    result.recv()?
}

fn pick_torrent(window: &Window) -> Result<Option<String>, Error> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window.hwnd() as _,
        lpstrTitle: windows_sys::core::w!("Open torrent file"),
        lpstrFilter: windows_sys::core::w!("Torrent files (*.torrent)\0*.torrent\0"),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | OFN_HIDEREADONLY,
        ..Default::default()
    };
    // The owner and UTF-16 buffer remain alive through the modal call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        if code != 0 {
            return Err(format!("Could not open torrent picker ({code})").into());
        }
        return Ok(None);
    }
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Ok(Some(String::from_utf16(&path[..end])?))
}

fn activate(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

fn create_window(
    target: &EventLoopWindowTarget<Command>,
    origin: &str,
    url: &str,
    profile: PathBuf,
    proxy: EventLoopProxy<Command>,
) -> Result<(WebView, Window), Error> {
    let icon = Icon::from_resource(1, None).ok();
    let window = WindowBuilder::new()
        .with_title("Burst")
        .with_inner_size(LogicalSize::new(1150, 760))
        .with_min_inner_size(LogicalSize::new(640, 460))
        .with_decorations(false)
        .with_visible(false)
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .build(target)?;
    let local_origin = origin.to_owned();
    let navigation_origin = origin.to_owned();
    let mut context = WebContext::new(Some(profile));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_background_color((14, 14, 14, 255))
        .with_initialization_script(&format!(
            "if (window.top === window && window.location.origin === '{origin}') window.burstDesktop = true;"
        ))
        .with_ipc_handler(move |request| {
            if !local_url(&request.uri().to_string(), &local_origin) {
                return;
            }
            let command = match request.body().as_str() {
                "drag" => Command::Drag,
                "minimize" => Command::Minimize,
                "maximize" => Command::ToggleMaximize,
                "close" => Command::Close,
                _ => return,
            };
            let _ = proxy.send_event(command);
        })
        .with_navigation_handler(move |url| {
            if local_url(&url, &navigation_origin) {
                return true;
            }
            open_external(&url);
            false
        })
        .with_new_window_req_handler(|url, _| {
            open_external(&url);
            NewWindowResponse::Deny
        })
        .build(&window)?;
    Ok((view, window))
}

fn local_url(url: &str, origin: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| url.origin().ascii_serialization() == origin)
}

fn open_external(url: &str) {
    if reqwest::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
        let _ = open::that_detached(url);
    }
}

pub fn report_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let message: Vec<_> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            windows_sys::core::w!("Burst"),
            MB_ICONERROR,
        );
    }
}
