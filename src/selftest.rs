use std::cell::RefCell;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardState, SetKeyboardState, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, PostMessageW,
    RegisterClassW, TranslateMessage, MSG, PM_REMOVE, WM_CLIPBOARDUPDATE, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSW, WS_OVERLAPPED,
};

use crate::clipboard;
use crate::editor;
use crate::gdip::{rgb, to_wide_nul, Bitmap, Graphics, PointI, RectI};
use crate::history::{self, Clip};
use crate::overlay::{self, Overlay};
use crate::shot;
use crate::toast;
use crate::ui;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

thread_local! {
    static LISTENER_CLASS_REG: RefCell<bool> = const { RefCell::new(false) };
}

fn do_events() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pump(ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        do_events();
        thread::sleep(Duration::from_millis(5));
    }
}

unsafe extern "system" fn listener_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        history::changed();
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_listener() -> HWND {
    let name = to_wide_nul("SnipTestListener");
    let hinst = unsafe { GetModuleHandleW(null()) };
    LISTENER_CLASS_REG.with(|c| {
        if !*c.borrow() {
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(listener_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: name.as_ptr(),
            };
            unsafe { RegisterClassW(&wc) };
            *c.borrow_mut() = true;
        }
    });
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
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
        if !hwnd.is_null() {
            AddClipboardFormatListener(hwnd);
        }
        hwnd
    }
}

fn destroy_listener(hwnd: HWND) {
    if !hwnd.is_null() {
        unsafe {
            RemoveClipboardFormatListener(hwnd);
            DestroyWindow(hwnd);
        }
    }
}

fn listener_test() -> bool {
    history::clear();
    let listener = create_listener();
    if let Some(b) = Bitmap::new_argb(120, 80) {
        if let Some(g) = Graphics::from_bitmap(&b) {
            g.clear(rgb(0, 128, 128)); // Color.Teal
        }
        clipboard::set_image(&b);
    }
    pump(400);
    let after_image = history::count();

    clipboard::set_text("listener text");
    pump(400);
    let after_text = history::count();

    if let Some(b) = Bitmap::new_argb(60, 20) {
        clipboard::set_text_and_image("cell A1", &b);
    }
    pump(400);
    let after_office = history::count();

    let mut ok = after_image == 1
        && after_text == 2
        && after_office == 3
        && history::first_text().as_deref() == Some("cell A1");

    history::use_item(1);
    pump(400);
    ok &= history::count() == 3 && history::first_text().as_deref() == Some("listener text");

    if let Ok(mut child) = Command::new("clip.exe")
        .stdin(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"from another app");
        }
        let _ = child.wait();
    }
    pump(400);
    ok &= history::count() == 4 && history::first_text().as_deref() == Some("from another app");

    ui::writeln_stdout(&format!(
        "listener {} counts {}/{}/{}/{}",
        if ok { "OK" } else { "FAIL" },
        after_image,
        after_text,
        after_office,
        history::count()
    ));

    destroy_listener(listener);
    history::clear();
    ok
}

fn xy(x: i32, y: i32) -> LPARAM {
    (((y as i16 as u16 as usize) << 16) | (x as i16 as u16 as usize)) as LPARAM
}

fn click(h: HWND, p: PointI) {
    unsafe {
        PostMessageW(h, WM_LBUTTONDOWN, 1, xy(p.x, p.y));
        PostMessageW(h, WM_LBUTTONUP, 0, xy(p.x, p.y));
    }
    pump(80);
}

fn drag_on(h: HWND, a: PointI, b: PointI) {
    unsafe {
        PostMessageW(h, WM_LBUTTONDOWN, 1, xy(a.x, a.y));
        for i in 1..=8 {
            let x = a.x + (b.x - a.x) * i / 8;
            let y = a.y + (b.y - a.y) * i / 8;
            PostMessageW(h, WM_MOUSEMOVE, 1, xy(x, y));
        }
        PostMessageW(h, WM_LBUTTONUP, 0, xy(b.x, b.y));
    }
    pump(80);
}

fn key(h: HWND, vk: u32) {
    unsafe {
        PostMessageW(h, WM_KEYDOWN, vk as WPARAM, 0);
        PostMessageW(h, WM_KEYUP, vk as WPARAM, 0);
    }
    pump(80);
}

fn markup_test() -> bool {
    editor::set_silent(true);
    let Some(white) = Bitmap::new_argb(300, 200) else {
        ui::writeln_stdout("markup FAIL alloc");
        return false;
    };
    if let Some(g) = Graphics::from_bitmap(&white) {
        g.clear(rgb(255, 255, 255));
    }
    toast::show(Some(white), "300 × 200", true);
    pump(50);
    let Some(th) = toast::current_hwnd() else {
        ui::writeln_stdout("markup FAIL no toast");
        return false;
    };
    click(th, PointI { x: 20, y: 20 });
    let ed = editor::current();
    let opened = ed.is_some() && !toast::is_open();
    if !opened {
        ui::writeln_stdout("markup FAIL toast click did not open the editor");
        return false;
    }
    let ed = ed.unwrap();
    let (h, o, undo) = {
        let st = ed.borrow();
        (st.hwnd, st.view, st.buttons[3])
    };
    drag_on(h, PointI { x: o.x + 10, y: o.y + 10 }, PointI { x: o.x + 60, y: o.y + 60 });
    click(h, PointI { x: undo.x + 5, y: undo.y + 5 });
    drag_on(h, PointI { x: o.x + 50, y: o.y + 50 }, PointI { x: o.x + 150, y: o.y + 120 });
    key(h, b'2' as u32);
    drag_on(h, PointI { x: o.x + 200, y: o.y + 150 }, PointI { x: o.x + 260, y: o.y + 180 });

    unsafe {
        let mut ks = [0u8; 256];
        GetKeyboardState(ks.as_mut_ptr());
        ks[VK_CONTROL as usize] = 0x80;
        SetKeyboardState(ks.as_ptr());
        key(h, b'C' as u32);
        ks[VK_CONTROL as usize] = 0;
        SetKeyboardState(ks.as_ptr());
    }
    pump(300);

    let got = clipboard::get_image();
    let mut ok = match &got {
        Some(bmp) => bmp.width() == 300 && bmp.height() == 200 && ed.borrow().closed,
        None => false,
    };
    if ok {
        let bmp = got.as_ref().unwrap();
        let is_red = |x: i32, y: i32| {
            let c = bmp.get_pixel(x, y);
            let r = (c >> 16) & 0xFF;
            let g = (c >> 8) & 0xFF;
            let b = c & 0xFF;
            r > 200 && g < 100 && b < 100
        };
        ok = is_red(50, 85)
            && is_red(150, 85)
            && !is_red(100, 85)
            && is_red(230, 165)
            && !is_red(20, 20)
            && !is_red(35, 35);
    }
    let detail = match &got {
        Some(b) => format!("{}x{}", b.width(), b.height()),
        None => "no image".to_string(),
    };
    ui::writeln_stdout(&format!("markup {}", if ok { "OK".to_string() } else { format!("FAIL {}", detail) }));
    toast::close_now();
    ok
}

pub fn run() -> i32 {
    toast::set_silent(true);
    let ok_l = listener_test();

    if let Some(b) = overlay::capture_screen(0, 0, 200, 100) {
        clipboard::set_image(&b);
    }
    let got = clipboard::get_image();
    let ok1 = matches!(&got, Some(b) if b.width() == 200 && b.height() == 100);
    ui::writeln_stdout(&format!("clipboard {}", if ok1 { "OK" } else { "FAIL" }));

    let full = RectI::new(0, 0, 800, 600);
    let ov = Rc::new(RefCell::new(Overlay::new(
        shot::backdrop(800, 600, None).expect("backdrop"),
        full,
        full,
        full,
        true,
    )));
    Overlay::show_window(&ov);
    Overlay::down_rc(&ov, PointI { x: 100, y: 100 });
    Overlay::drag_rc(&ov, PointI { x: 250, y: 200 });
    let (_, badge) = {
        let st = ov.borrow();
        st.badge_rect(st.sel)
    };
    Overlay::up_rc(&ov, PointI { x: 400, y: 300 });
    do_events();
    let got = clipboard::get_image();
    let ok2 = matches!(&got, Some(b) if b.width() == 300 && b.height() == 200)
        && ov.borrow().closed
        && badge == "150 × 100";
    let detail2 = match &got {
        Some(b) => format!("{}x{} {}", b.width(), b.height(), badge),
        None => format!("no image {}", badge),
    };
    ui::writeln_stdout(&format!("overlay {}", if ok2 { "OK".to_string() } else { format!("FAIL {}", detail2) }));
    toast::close_now();

    if let Some(img) = got {
        history::add(Clip::from_image(img));
    }
    history::add(Clip::from_text("second".to_string()));
    history::add(Clip::from_text("hello snip".to_string()));
    history::add(Clip::from_text("second".to_string()));
    let mut ok3 = history::count() == 3 && history::first_text().as_deref() == Some("second");

    let ov2 = Rc::new(RefCell::new(Overlay::new(
        shot::backdrop(800, 600, None).expect("backdrop"),
        full,
        full,
        RectI::new(0, 0, 800, 560),
        true,
    )));
    Overlay::show_window(&ov2);
    ov2.borrow_mut().anim = 1.0;
    let r = ov2.borrow().item_rect(1);
    Overlay::down_rc(&ov2, PointI { x: r.x + r.w / 2, y: r.y + r.h / 2 });
    do_events();
    let got_txt = clipboard::get_text();
    ok3 &= got_txt.as_deref() == Some("hello snip")
        && ov2.borrow().closed
        && history::first_text().as_deref() == Some("hello snip");
    ui::writeln_stdout(&format!(
        "drawer {}",
        if ok3 {
            "OK".to_string()
        } else {
            format!("FAIL {}", got_txt.unwrap_or_default())
        }
    ));
    toast::close_now();

    let ok4 = markup_test();
    if ok_l && ok1 && ok2 && ok3 && ok4 { 0 } else { 1 }
}
