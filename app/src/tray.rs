//! The system-tray side of the app.
//!
//! Closing the window hides VistaShift to the tray instead of quitting, so the
//! daily wallpaper update keeps running. The tray icon has a small right-click
//! menu (Open / Exit), and a click on the icon brings the window back.
//!
//! Written straight against the WinAPI on its own thread, with its own
//! message loop, so the tray keeps working while the (hidden) window is not
//! drawing anything. Only one copy of the app runs at a time: starting it again
//! just asks the running copy to show its window.

use std::sync::atomic::{AtomicBool, Ordering};

/// True once the tray icon has been added to the taskbar.
static READY: AtomicBool = AtomicBool::new(false);
/// The "still running in the tray" balloon is shown once per run.
static HINTED: AtomicBool = AtomicBool::new(false);

/// The 1-bit AND mask of an icon: a set bit hides the pixel (it is
/// transparent), a clear bit shows it. Rows are padded to 16 bits, as
/// Windows expects for a monochrome bitmap.
pub(crate) fn and_mask(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let stride = (width as usize).div_ceil(16) * 2;
    let mut bits = vec![0u8; stride * height as usize];
    for y in 0..height as usize {
        for x in 0..width as usize {
            if rgba[(y * width as usize + x) * 4 + 3] < 128 {
                bits[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    bits
}

/// Whether the tray icon is up (closing the window may then hide it).
pub(crate) fn is_ready() -> bool {
    READY.load(Ordering::SeqCst)
}

/// Add the tray icon (on its own thread).
pub(crate) fn start() {
    #[cfg(windows)]
    imp::start();
}

/// Hide the main window (it keeps running in the tray).
pub(crate) fn hide_main_window() {
    #[cfg(windows)]
    imp::hide_main_window();
}

/// Tell the person, once, that closing the window leaves the app in the tray.
pub(crate) fn hint_once() {
    if HINTED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    imp::balloon(
        "VistaShift is still running",
        "It keeps your wallpaper fresh every day. Right-click this icon to exit.",
    );
}

/// Claim the "only one copy" lock. `false` means another copy already runs.
pub(crate) fn claim_single_instance() -> bool {
    #[cfg(windows)]
    {
        imp::claim_single_instance()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Ask the copy that is already running to show its window.
pub(crate) fn ask_running_instance_to_show() {
    #[cfg(windows)]
    imp::ask_running_instance_to_show();
}

#[cfg(windows)]
mod imp {
    use super::{READY, Ordering, and_mask};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicIsize, AtomicU32};
    use winapi::shared::minwindef::{HINSTANCE, LPARAM, LRESULT, UINT, WPARAM};
    use winapi::shared::windef::{HICON, HWND, POINT};
    use winapi::um::shellapi::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use winapi::um::wingdi::{CreateBitmap, DeleteObject};
    use winapi::um::winuser::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
        fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16)
        -> *mut c_void;
        fn GetLastError() -> u32;
    }

    const WM_TRAY: UINT = WM_APP + 1;
    const ID_OPEN: usize = 1;
    const ID_EXIT: usize = 2;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const CLASS_NAME: &str = "VistaShiftTray";
    const TOOLTIP: &str = "VistaShift — a fresh wallpaper every day";

    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static ICON: AtomicIsize = AtomicIsize::new(0);
    static BALLOON_ICON: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static SHOW_MESSAGE: AtomicU32 = AtomicU32::new(0);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn fill<const N: usize>(text: &str) -> [u16; N] {
        let mut out = [0u16; N];
        for (slot, unit) in out.iter_mut().zip(text.encode_utf16().take(N - 1)) {
            *slot = unit;
        }
        out
    }

    fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data
    }

    fn show_message_id() -> u32 {
        unsafe { RegisterWindowMessageW(wide("VistaShift.ShowWindow").as_ptr()) }
    }

    /// The app's logo as an icon of `side` x `side` pixels.
    ///
    /// The logo has a transparent background, so the icon needs a real AND
    /// mask as well as its alpha channel: the tray draws with the alpha, but
    /// notification balloons go through the mask, and an empty mask shows
    /// every transparent pixel as a black box.
    fn make_icon(side: u32) -> HICON {
        unsafe {
            let Some((w, h, rgba)) = crate::logo_pixels(side) else {
                return null_mut();
            };
            // RGBA -> BGRA (what Windows icons use), with fully transparent
            // pixels zeroed so the mask can hide them without a colour left over.
            let mut bgra = rgba.clone();
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
                if px[3] < 128 {
                    px.copy_from_slice(&[0, 0, 0, 0]);
                }
            }
            let color = CreateBitmap(
                w as i32,
                h as i32,
                1,
                32,
                bgra.as_ptr() as *const winapi::ctypes::c_void,
            );
            let mask_bits = and_mask(&rgba, w, h);
            let mask = CreateBitmap(
                w as i32,
                h as i32,
                1,
                1,
                mask_bits.as_ptr() as *const winapi::ctypes::c_void,
            );
            let mut info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&mut info);
            DeleteObject(color as *mut winapi::ctypes::c_void);
            DeleteObject(mask as *mut winapi::ctypes::c_void);
            icon
        }
    }

    fn add_icon(hwnd: HWND) -> bool {
        let mut data = notify_data(hwnd);
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = ICON.load(Ordering::SeqCst) as HICON;
        data.szTip = fill::<128>(TOOLTIP);
        unsafe { Shell_NotifyIconW(NIM_ADD, &mut data) != 0 }
    }

    /// The identity Windows files this app's notifications under.
    const APP_ID: &str = "Voxemo.VistaShift";

    fn set_registry_string(sub_key: &str, name: &str, value: &str) {
        use winapi::um::winnt::{KEY_WRITE, REG_SZ};
        use winapi::um::winreg::{HKEY_CURRENT_USER, RegCloseKey, RegCreateKeyExW, RegSetValueExW};
        unsafe {
            let key = wide(sub_key);
            let mut hkey = null_mut();
            let opened = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                0,
                null_mut(),
                0,
                KEY_WRITE,
                null_mut(),
                &mut hkey,
                null_mut(),
            );
            if opened == 0 && !hkey.is_null() {
                let (name, data) = (wide(name), wide(value));
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr() as *const winapi::shared::minwindef::BYTE,
                    (data.len() * 2) as u32,
                );
                RegCloseKey(hkey);
            }
        }
    }

    /// Give the app its own notification identity: a name and the logo.
    ///
    /// Without it Windows labels the "still running" balloon with the bare exe
    /// name and keeps whatever icon it first saw for that file, even after the
    /// icon changes. Registering an identity (and using it for this process)
    /// makes the balloon say "VistaShift" with the current logo.
    fn register_identity() {
        let Some((w, h, rgba)) = crate::logo_pixels(128) else {
            return;
        };
        let dir = crate::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let png = dir.join("icon.png");
        if image::save_buffer(&png, &rgba, w, h, image::ExtendedColorType::Rgba8).is_err() {
            return;
        }
        let key = format!("Software\\Classes\\AppUserModelId\\{APP_ID}");
        set_registry_string(&key, "DisplayName", crate::APP_TITLE);
        set_registry_string(&key, "IconUri", &png.to_string_lossy());
        // Fully transparent plate behind the logo.
        set_registry_string(&key, "IconBackgroundColor", "00000000");

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        }
        unsafe { SetCurrentProcessExplicitAppUserModelID(wide(APP_ID).as_ptr()) };
    }

    pub(super) fn start() {
        register_identity();
        std::thread::spawn(|| unsafe {
            let class = wide(CLASS_NAME);
            let hinst = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(tray_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
            // A real (never shown) top-level window, not a message-only one:
            // only those get the "taskbar was recreated" broadcast, which is
            // when the icon has to be added again.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                wide("").as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null_mut(),
            );
            if hwnd.is_null() {
                return;
            }
            TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                Ordering::SeqCst,
            );
            SHOW_MESSAGE.store(show_message_id(), Ordering::SeqCst);
            ICON.store(
                make_icon(GetSystemMetrics(SM_CXSMICON).max(16) as u32) as isize,
                Ordering::SeqCst,
            );
            BALLOON_ICON.store(
                make_icon(GetSystemMetrics(SM_CXICON).max(32) as u32) as isize,
                Ordering::SeqCst,
            );
            if add_icon(hwnd) {
                READY.store(true, Ordering::SeqCst);
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    unsafe extern "system" fn tray_proc(
        hwnd: HWND,
        msg: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY => {
                match (lparam as u32) & 0xFFFF {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main_window(),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                    _ => {}
                }
                0
            }
            m if m != 0 && m == SHOW_MESSAGE.load(Ordering::SeqCst) => {
                show_main_window();
                0
            }
            m if m != 0 && m == TASKBAR_CREATED.load(Ordering::SeqCst) => {
                // Explorer restarted: the icon is gone, add it again.
                add_icon(hwnd);
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn show_menu(hwnd: HWND) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(menu, MF_STRING, ID_OPEN, wide("Open VistaShift").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, ID_EXIT, wide("Exit VistaShift").as_ptr());
            SetMenuDefaultItem(menu, ID_OPEN as u32, 0);

            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            // Required, or the menu does not close when clicking elsewhere.
            SetForegroundWindow(hwnd);
            let choice = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                at.x,
                at.y,
                0,
                hwnd,
                null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);

            match choice as usize {
                ID_OPEN => show_main_window(),
                ID_EXIT => exit_app(hwnd),
                _ => {}
            }
        }
    }

    fn exit_app(hwnd: HWND) {
        let mut data = notify_data(hwnd);
        unsafe { Shell_NotifyIconW(NIM_DELETE, &mut data) };
        std::process::exit(0);
    }

    pub(super) fn hide_main_window() {
        if let Some(window) = crate::find_own_window() {
            unsafe { ShowWindow(window as HWND, SW_HIDE) };
        }
    }

    pub(super) fn show_main_window() {
        if let Some(window) = crate::find_own_window() {
            let window = window as HWND;
            unsafe {
                // A quiet start opens the window far off-screen: bring it to
                // the middle of the screen the first time it is shown.
                let mut at = std::mem::zeroed::<winapi::shared::windef::RECT>();
                GetWindowRect(window, &mut at);
                if at.left < -10000 {
                    let (width, height) = (at.right - at.left, at.bottom - at.top);
                    let x = ((GetSystemMetrics(SM_CXSCREEN) - width) / 2).max(0);
                    let y = ((GetSystemMetrics(SM_CYSCREEN) - height) / 2).max(0);
                    SetWindowPos(window, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
                }
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                } else {
                    ShowWindow(window, SW_SHOW);
                }
                SetForegroundWindow(window);
            }
        }
    }

    pub(super) fn balloon(title: &str, text: &str) {
        let hwnd = TRAY_HWND.load(Ordering::SeqCst) as HWND;
        if hwnd.is_null() {
            return;
        }
        let mut data = notify_data(hwnd);
        data.uFlags = NIF_INFO;
        data.szInfoTitle = fill::<64>(title);
        data.szInfo = fill::<256>(text);
        // Show the VistaShift logo in the balloon, not the generic "i" icon.
        let icon = BALLOON_ICON.load(Ordering::SeqCst) as HICON;
        if icon.is_null() {
            data.dwInfoFlags = NIIF_INFO;
        } else {
            data.hBalloonIcon = icon;
            data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &mut data) };
    }

    pub(super) fn claim_single_instance() -> bool {
        unsafe {
            let name = wide("Local\\VistaShift.SingleInstance");
            let handle = CreateMutexW(null_mut(), 0, name.as_ptr());
            // The handle is deliberately never closed: the lock lasts as long
            // as the process does.
            handle.is_null() || GetLastError() != ERROR_ALREADY_EXISTS
        }
    }

    pub(super) fn ask_running_instance_to_show() {
        unsafe { PostMessageW(HWND_BROADCAST, show_message_id(), 0, 0) };
    }
}
