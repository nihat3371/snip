use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BLENDFUNCTION, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, KillTimer,
    LoadCursorW, RegisterClassW, SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow,
    UpdateLayeredWindow, GWLP_USERDATA, HTCLIENT, IDC_ARROW, IDC_HAND, SW_SHOWNOACTIVATE,
    ULW_ALPHA, WM_CREATE, WM_DESTROY, WM_LBUTTONUP, WM_NCDESTROY, WM_SETCURSOR, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::editor;
use crate::gdip::{
    to_wide_nul, Bitmap, Graphics, Path, Pen, RectF, RectI, SolidBrush,
    INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC,
};
use crate::overlay;
use crate::ui;

const TIMER_TICK: usize = 1;

thread_local! {
    static CLASS_REG: RefCell<bool> = const { RefCell::new(false) };
    static SILENT: RefCell<bool> = const { RefCell::new(false) };
    static CURRENT: RefCell<Option<Rc<RefCell<Toast>>>> = const { RefCell::new(None) };
}

pub fn set_silent(s: bool) {
    SILENT.with(|v| *v.borrow_mut() = s);
}

pub fn current_hwnd() -> Option<HWND> {
    CURRENT.with(|c| c.borrow().as_ref().map(|t| t.borrow().hwnd))
}

pub fn is_open() -> bool {
    CURRENT.with(|c| c.borrow().is_some())
}

pub fn close_now() {
    let cur = CURRENT.with(|c| c.borrow().clone());
    if let Some(t) = cur {
        Toast::close_rc(&t);
    }
}

pub fn show(img: Option<Bitmap>, sub: &str, editable: bool) {
    close_now();
    let is_editable = editable && img.is_some();
    let hint = if is_editable {
        Some(ui::t("Click to mark up", "Tıkla, işaretle"))
    } else {
        None
    };
    let Some(frame) = render(img.as_ref(), sub, hint) else {
        return;
    };
    let (_, work) = overlay::primary_monitor_rects();
    let fw = frame.width();
    let fh = frame.height();
    let bounds = RectI::new(
        work.x + (work.w - fw) / 2,
        work.bottom() - fh - ui::px(48.0),
        fw,
        fh,
    );

    let toast = Rc::new(RefCell::new(Toast {
        hwnd: null_mut(),
        frame,
        source: img,
        editable: is_editable,
        bounds,
        clock: Instant::now(),
        dc: null_mut(),
        hbmp: null_mut(),
        old: null_mut(),
        t: 0.0,
        last: 0.0,
        closed: false,
    }));

    CURRENT.with(|c| *c.borrow_mut() = Some(toast.clone()));
    Toast::create_and_show(&toast);
}

pub fn render(img: Option<&Bitmap>, b: &str, hint: Option<&str>) -> Option<Bitmap> {
    let sep = if hint.is_some() { "  ·  " } else { "" };
    let pad = ui::px(12.0);
    let th = ui::px(44.0);
    let maxw = ui::px(72.0);
    let mut tw = 0i32;
    let mut tht = 0i32;
    let mut col = -pad;
    if let Some(im) = img {
        let iw = im.width();
        let ih = im.height();
        let k = 1.0f32.min((maxw as f32 / iw as f32).min(th as f32 / ih as f32));
        tw = ((iw as f32 * k) as i32).max(1);
        tht = ((ih as f32 * k) as i32).max(1);
        col = tw.max(ui::px(32.0));
    }
    let a = ui::t("Copied to clipboard", "Panoya kopyalandı");
    let f1 = ui::font(15.0);
    let f2 = ui::font(12.0);
    let b_sep = format!("{}{}", b, sep);
    let b_full = match hint {
        Some(h) => format!("{}{}", b_sep, h),
        None => b_sep.clone(),
    };
    let ma = ui::measure(a, &f1);
    let mb = ui::measure(&b_full, &f2);
    let w = pad * 3 + col + ma.w.max(mb.w).ceil() as i32 + ui::px(6.0);
    let h = pad * 2 + th;
    let bmp = Bitmap::new_argb(w, h)?;
    if let Some(g) = Graphics::from_bitmap(&bmp) {
        ui::smooth(&g);
        g.set_interpolation(INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC);
        let rbox = RectF::new(0.5, 0.5, (w - 1) as f32, (h - 1) as f32);
        ui::fill_round(&g, rbox, ui::px(14.0) as f32, ui::PILL);
        {
            let path = Path::round_rect(rbox, ui::px(14.0) as f32);
            let edge = Pen::new(ui::EDGE, 1.0);
            g.draw_path(&edge, &path);
        }
        if let Some(im) = img {
            g.draw_image_rect(im, pad + (col - tw) / 2, (h - tht) / 2, tw, tht);
        }
        let tx = (pad * 2 + col) as f32;
        let gap = ui::px(2.0) as f32;
        let ty = (h as f32 - (ma.h + gap + mb.h)) / 2.0;
        let t1 = SolidBrush::new(ui::TEXT);
        let t2 = SolidBrush::new(ui::MUTED);
        ui::with_typo(|typo| {
            g.draw_string_pt(a, &f1, &t1, tx, ty, typo);
            g.draw_string_pt(&b_sep, &f2, &t2, tx, ty + ma.h + gap, typo);
            if let Some(h_txt) = hint {
                let t3 = SolidBrush::new(ui::ACCENT);
                let bw = ui::measure(&b_sep, &f2).w;
                g.draw_string_pt(h_txt, &f2, &t3, tx + bw, ty + ma.h + gap, typo);
            }
        });
    }
    Some(bmp)
}

pub struct Toast {
    hwnd: HWND,
    frame: Bitmap,
    source: Option<Bitmap>,
    editable: bool,
    bounds: RectI,
    clock: Instant,
    dc: HDC,
    hbmp: HBITMAP,
    old: HGDIOBJ,
    t: f64,
    last: f64,
    closed: bool,
}

impl Toast {
    fn create_and_show(toast: &Rc<RefCell<Toast>>) {
        ensure_class();
        let (bounds, editable) = {
            let st = toast.borrow();
            (st.bounds, st.editable)
        };
        let class_name = to_wide_nul("SnipToast");
        let title = to_wide_nul("Snip");
        let hinst = unsafe { GetModuleHandleW(null()) };
        let ex = WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_NOACTIVATE
            | if editable { 0 } else { WS_EX_TRANSPARENT };
        let raw_rc = Rc::into_raw(toast.clone());
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                bounds.x,
                bounds.y,
                bounds.w,
                bounds.h,
                null_mut(),
                null_mut(),
                hinst,
                raw_rc as *const _,
            )
        };
        if hwnd.is_null() {
            unsafe { drop(Rc::from_raw(raw_rc)) };
            return;
        }
        {
            let mut st = toast.borrow_mut();
            st.hwnd = hwnd;
            unsafe {
                let screen = GetDC(null_mut());
                st.dc = CreateCompatibleDC(screen);
                ReleaseDC(null_mut(), screen);
                st.hbmp = st.frame.get_hbitmap(0);
                st.old = SelectObject(st.dc, st.hbmp);
            }
            st.clock = Instant::now();
            st.push(0);
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(hwnd, TIMER_TICK, 15, None);
        }
    }

    fn push(&self, mut alpha: i32) {
        if self.hwnd.is_null() || self.dc.is_null() {
            return;
        }
        if SILENT.with(|v| *v.borrow()) {
            alpha = 0;
        }
        let pos = POINT { x: self.bounds.x, y: self.bounds.y };
        let size = SIZE { cx: self.bounds.w, cy: self.bounds.h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha.clamp(0, 255) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &pos,
                &size,
                self.dc,
                &src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn tick_rc(toast: &Rc<RefCell<Toast>>) {
        let should_close = {
            let mut st = toast.borrow_mut();
            if st.closed {
                return;
            }
            let now = st.clock.elapsed().as_secs_f64() * 1000.0;
            st.t += now - st.last;
            st.last = now;
            if st.editable && st.t > 120.0 {
                let mut pt = POINT { x: 0, y: 0 };
                if unsafe { GetCursorPos(&mut pt) } != 0 && st.bounds.contains_pt(pt.x, pt.y) {
                    st.t = 120.0;
                }
            }
            let hold = if st.editable { 3500.0 } else { 1500.0 };
            if st.t < 120.0 {
                st.push((250.0 * st.t / 120.0) as i32);
                false
            } else if st.t < hold {
                st.push(250);
                false
            } else if st.t < hold + 250.0 {
                st.push((250.0 * (hold + 250.0 - st.t) / 250.0) as i32);
                false
            } else {
                true
            }
        };
        if should_close {
            Self::close_rc(toast);
        }
    }

    fn close_rc(toast: &Rc<RefCell<Toast>>) {
        let hwnd = {
            let mut st = toast.borrow_mut();
            if st.closed {
                return;
            }
            st.closed = true;
            st.hwnd
        };
        if !hwnd.is_null() {
            unsafe {
                KillTimer(hwnd, TIMER_TICK);
                DestroyWindow(hwnd);
            }
        }
    }

    fn cleanup_gdi(&mut self) {
        if !self.dc.is_null() {
            unsafe {
                if !self.old.is_null() {
                    SelectObject(self.dc, self.old);
                    self.old = null_mut();
                }
                if !self.hbmp.is_null() {
                    DeleteObject(self.hbmp);
                    self.hbmp = null_mut();
                }
                DeleteDC(self.dc);
                self.dc = null_mut();
            }
        }
    }
}

impl Drop for Toast {
    fn drop(&mut self) {
        self.cleanup_gdi();
    }
}

fn ensure_class() {
    CLASS_REG.with(|c| {
        if *c.borrow() {
            return;
        }
        let name = to_wide_nul("SnipToast");
        let hinst = unsafe { GetModuleHandleW(null()) };
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };
        *c.borrow_mut() = true;
    });
}

unsafe fn get_toast(hwnd: HWND) -> Option<Rc<RefCell<Toast>>> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Toast>;
    if ptr.is_null() {
        return None;
    }
    Rc::increment_strong_count(ptr);
    Some(Rc::from_raw(ptr))
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CREATE {
        let cs = lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
        if !cs.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
        return 0;
    }

    if msg == WM_NCDESTROY {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Toast>;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !ptr.is_null() {
            let toast = Rc::from_raw(ptr);
            {
                let mut st = toast.borrow_mut();
                st.closed = true;
                st.cleanup_gdi();
            }
            CURRENT.with(|c| {
                let mut cur = c.borrow_mut();
                if let Some(ref existing) = *cur {
                    if Rc::ptr_eq(existing, &toast) {
                        *cur = None;
                    }
                }
            });
            drop(toast);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let Some(toast) = get_toast(hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_TIMER => {
            if wparam == TIMER_TICK {
                Toast::tick_rc(&toast);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                let cur = if toast.borrow().editable { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(null_mut(), cur));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let img = {
                let mut st = toast.borrow_mut();
                if !st.editable {
                    None
                } else {
                    st.source.take()
                }
            };
            if let Some(bmp) = img {
                Toast::close_rc(&toast);
                editor::open(&bmp);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_TICK);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
