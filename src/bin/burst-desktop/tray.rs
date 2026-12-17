//! Windows notification area control. The hidden window and message queue belong to one thread.
use super::{jobs::App, platform};
use std::{
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
static STATE: OnceLock<App> = OnceLock::new();
const CALLBACK: u32 = WM_APP + 1;
unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            CALLBACK if l as u32 == WM_LBUTTONUP => {
                if let Some(app) = STATE.get() {
                    let _ = platform::show_link(app, None);
                }
                0
            }
            CALLBACK if l as u32 == WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                AppendMenuW(menu, MF_STRING, 1, w!("Open Burst"));
                AppendMenuW(menu, MF_STRING, 2, w!("Quit Burst"));
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let action = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    null(),
                );
                DestroyMenu(menu);
                if let Some(app) = STATE.get() {
                    match action {
                        1 => {
                            let _ = platform::show_link(app, None);
                        }
                        2 => {
                            app.shutdown.notify_one();
                            DestroyWindow(hwnd);
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
pub fn start(app: App) {
    if STATE.set(app).is_err() {
        return;
    }
    std::thread::spawn(|| unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: instance,
            lpszClassName: w!("BurstTray"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Burst"),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let icon = std::env::current_exe().unwrap().with_file_name("logo.ico");
        let path: Vec<_> = icon.as_os_str().encode_wide().chain(Some(0)).collect();
        let loaded = LoadImageW(
            null_mut(),
            path.as_ptr(),
            IMAGE_ICON,
            0,
            0,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        );
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: if loaded.is_null() {
                LoadIconW(null_mut(), IDI_APPLICATION)
            } else {
                loaded
            },
            ..Default::default()
        };
        for (out, c) in data
            .szTip
            .iter_mut()
            .zip("Burst Download Manager".encode_utf16())
        {
            *out = c;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &data);
        if !loaded.is_null() {
            DestroyIcon(loaded);
        }
    });
}
