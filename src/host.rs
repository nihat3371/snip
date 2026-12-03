use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT,
};
use windows_sys::Win32::UI::Shell::{
    ExtractIconExW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, LoadIconW,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION,
    MB_OK, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLIPBOARDUPDATE, WM_CONTEXTMENU, WM_HOTKEY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};

use crate::gdip::to_wide_nul;
use crate::history;
use crate::overlay::Overlay;
use crate::ui;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const WM_TRAY: u32 = WM_APP + 1;
const TIMER_LATER: usize = 1;
const HOTKEY_ID: i32 = 1;

const ID_SNIP: u32 = 1;
const ID_AUTO: u32 = 2;
const ID_LANG_EN: u32 = 3;
const ID_LANG_TR: u32 = 4;
const ID_QUIT: u32 = 5;

struct HostState {
    hwnd: HWND,
    icon: HICON,
    owns_icon: bool,
    taskbar_msg: u32,
}

thread_local! {
    static HOST: RefCell<HostState> = const {
        RefCell::new(HostState {
            hwnd: null_mut(),
            icon: null_mut(),
            owns_icon: false,
            taskbar_msg: 0,
        })
    };
}

fn exe_path() -> String {
    let mut buf = vec![0u16; 260];
    loop {
        let len = unsafe { GetModuleFileNameW(null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 {
            return String::new();
        }
        if len < buf.len() {
            return String::from_utf16_lossy(&buf[..len]);
        }
        buf.resize(buf.len() * 2, 0);
    }
}

fn auto_start() -> bool {
    ui::read_reg_string(RUN_KEY, "Snip").is_some()
}

fn set_auto_start(enabled: bool) {
    if enabled {
        let quoted = format!("\"{}\"", exe_path());
        ui::write_reg_string(RUN_KEY, "Snip", &quoted);
    } else {
        unsafe {
            let sub_w = to_wide_nul(RUN_KEY);
            let mut hkey: HKEY = null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_WRITE, &mut hkey) == ERROR_SUCCESS {
                let val_w = to_wide_nul("Snip");
                RegDeleteValueW(hkey, val_w.as_ptr());
                RegCloseKey(hkey);
            }
        }
    }
}

fn make_nid(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon;
    let tip = to_wide_nul("Snip (Ctrl+Q)");
    let n = tip.len().min(nid.szTip.len());
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    nid
}

fn add_tray_icon(hwnd: HWND, icon: HICON) {
    let nid = make_nid(hwnd, icon);
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
}

fn show_tray_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        let lang_menu = CreatePopupMenu();

        let snip_lbl = to_wide_nul(&format!("{}\tCtrl+Q", ui::t("Snip", "Kes")));
        AppendMenuW(menu, MF_STRING, ID_SNIP as usize, snip_lbl.as_ptr());

        let auto_lbl = to_wide_nul(ui::t("Start with Windows", "Windows ile başlat"));
        let auto_flags = MF_STRING | if auto_start() { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(menu, auto_flags, ID_AUTO as usize, auto_lbl.as_ptr());

        let cur_lang = ui::lang();
        let en_lbl = to_wide_nul("English");
        AppendMenuW(
            lang_menu,
            MF_STRING | if cur_lang == "en" { MF_CHECKED } else { MF_UNCHECKED },
            ID_LANG_EN as usize,
            en_lbl.as_ptr(),
        );
        let tr_lbl = to_wide_nul("Türkçe");
        AppendMenuW(
            lang_menu,
            MF_STRING | if cur_lang == "tr" { MF_CHECKED } else { MF_UNCHECKED },
            ID_LANG_TR as usize,
            tr_lbl.as_ptr(),
        );
        let lang_lbl = to_wide_nul(ui::t("Language", "Dil"));
        AppendMenuW(menu, MF_POPUP, lang_menu as usize, lang_lbl.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, null());

        let quit_lbl = to_wide_nul(ui::t("Quit", "Çık"));
        AppendMenuW(menu, MF_STRING, ID_QUIT as usize, quit_lbl.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        ) as u32;
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);

        match cmd {
            ID_SNIP => {
                SetTimer(hwnd, TIMER_LATER, 200, None);
            }
            ID_AUTO => {
                set_auto_start(!auto_start());
            }
            ID_LANG_EN => {
                ui::set_lang("en");
            }
            ID_LANG_TR => {
                ui::set_lang("tr");
            }
            ID_QUIT => {
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_msg = HOST.with(|h| h.borrow().taskbar_msg);
    if taskbar_msg != 0 && msg == taskbar_msg {
        let icon = HOST.with(|h| h.borrow().icon);
        add_tray_icon(hwnd, icon);
        return 0;
    }

    match msg {
        WM_HOTKEY => {
            Overlay::open();
            0
        }
        WM_CLIPBOARDUPDATE => {
            history::changed();
            0
        }
        WM_TIMER => {
            if wparam == TIMER_LATER {
                KillTimer(hwnd, TIMER_LATER);
                Overlay::open();
            }
            0
        }
        WM_TRAY => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                SetTimer(hwnd, TIMER_LATER, 200, None);
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                show_tray_menu(hwnd);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() -> i32 {
    unsafe {
        let class_name = to_wide_nul("SnipHost");
        let hinst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return 1;
        }

        if RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_NOREPEAT, b'Q' as u32) == 0 {
            DestroyWindow(hwnd);
            let msg = to_wide_nul(ui::t(
                "Ctrl+Q is already taken. Snip may already be running.",
                "Ctrl+Q zaten kullanımda. Snip zaten çalışıyor olabilir.",
            ));
            let title = to_wide_nul("Snip");
            MessageBoxW(null_mut(), msg.as_ptr(), title.as_ptr(), MB_OK);
            return 1;
        }

        AddClipboardFormatListener(hwnd);
        history::capture();

        let path_w = to_wide_nul(&exe_path());
        let mut large: HICON = null_mut();
        let mut small: HICON = null_mut();
        ExtractIconExW(path_w.as_ptr(), 0, &mut large, &mut small, 1);
        if !large.is_null() {
            DestroyIcon(large);
        }
        let (icon, owns_icon) = if !small.is_null() {
            (small, true)
        } else {
            (LoadIconW(null_mut(), IDI_APPLICATION), false)
        };

        let tb_name = to_wide_nul("TaskbarCreated");
        let taskbar_msg = RegisterWindowMessageW(tb_name.as_ptr());

        HOST.with(|h| {
            let mut st = h.borrow_mut();
            st.hwnd = hwnd;
            st.icon = icon;
            st.owns_icon = owns_icon;
            st.taskbar_msg = taskbar_msg;
        });

        add_tray_icon(hwnd, icon);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        remove_tray_icon(hwnd);
        RemoveClipboardFormatListener(hwnd);
        UnregisterHotKey(hwnd, HOTKEY_ID);
        DestroyWindow(hwnd);
        if owns_icon && !icon.is_null() {
            DestroyIcon(icon);
        }
        0
    }
}
