use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SelectObject, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_ESCAPE, VK_NUMPAD1, VK_NUMPAD2, VK_NUMPAD3, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadCursorW,
    LoadImageW, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, HTCAPTION, HTCLIENT,
    ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_CROSS, IDC_HAND, IMAGE_ICON, LWA_ALPHA, SW_SHOW,
    SW_SHOWNA, WM_CREATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_PAINT, WM_SETCURSOR, WM_SETICON, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::clipboard;
use crate::gdip::{
    argb, rgb, to_wide_nul, Argb, ArrowCap, Bitmap, Font, Graphics, Path, Pen, PointF, PointI,
    RectF, RectI, SolidBrush, COMBINE_MODE_REPLACE, INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC,
    INTERPOLATION_MODE_NEAREST_NEIGHBOR, SMOOTHING_MODE_NONE,
    TEXT_RENDERING_HINT_CLEAR_TYPE_GRID_FIT,
};
use crate::toast;
use crate::ui;

const RED: Argb = rgb(235, 59, 59);
const BG: Argb = rgb(30, 31, 36);
const BTN: Argb = rgb(44, 46, 54);
const BTN_HOT: Argb = rgb(60, 63, 74);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tool {
    Box = 0,
    Arrow = 1,
    Pen = 2,
}

struct Mark {
    kind: Tool,
    pts: Vec<PointF>,
}

thread_local! {
    static CLASS_REG: RefCell<bool> = const { RefCell::new(false) };
    static SILENT: RefCell<bool> = const { RefCell::new(false) };
    static CURRENT: RefCell<Option<Rc<RefCell<Editor>>>> = const { RefCell::new(None) };
}

pub fn set_silent(s: bool) {
    SILENT.with(|v| *v.borrow_mut() = s);
}

pub fn current() -> Option<Rc<RefCell<Editor>>> {
    CURRENT.with(|c| c.borrow().clone())
}

pub fn open(source: &Bitmap) {
    if let Some(prev) = current() {
        Editor::close_rc(&prev);
    }
    let silent = SILENT.with(|v| *v.borrow());
    let ed = Rc::new(RefCell::new(Editor::new(source, silent)));
    CURRENT.with(|c| *c.borrow_mut() = Some(ed.clone()));
    Editor::show_window(&ed);
}

fn label(i: usize) -> &'static str {
    match i {
        0 => ui::t("Box", "Kutu"),
        1 => ui::t("Arrow", "Ok"),
        2 => ui::t("Pen", "Kalem"),
        3 => ui::t("Undo", "Geri al"),
        4 => ui::t("Copy", "Kopyala"),
        _ => "×",
    }
}

fn work_area_under_cursor() -> RectI {
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            RectI::from_win_rect(mi.rcWork)
        } else {
            RectI::new(0, 0, 1920, 1040)
        }
    }
}

pub struct Editor {
    pub hwnd: HWND,
    img: Bitmap,
    marks: Vec<Mark>,
    font: Font,
    small: Font,
    k: f32,
    pub view: RectI,
    pub buttons: [RectI; 6],
    pub bounds: RectI,
    live: Option<Mark>,
    tool: Tool,
    hot: i32,
    tracking_leave: bool,
    pub closed: bool,
    silent: bool,
}

impl Editor {
    pub fn new(source: &Bitmap, silent: bool) -> Self {
        let img = source.clone_argb().expect("clone editor image");
        let font = ui::font(14.0);
        let small = ui::font(12.0);

        let pad = ui::px(12.0);
        let bar = ui::px(56.0);
        let h = ui::px(34.0);
        let y = (bar - h) / 2 + ui::px(2.0);
        let mut x = pad;
        let mut buttons = [RectI::EMPTY; 6];
        for i in 0..4 {
            let w = ui::measure(label(i), &font).w as i32 + ui::px(if i < 3 { 44.0 } else { 26.0 });
            buttons[i] = RectI::new(x, y, w, h);
            x += w + ui::px(if i == 2 { 14.0 } else { 6.0 });
        }
        let cw = (ui::measure(label(4), &font).w + ui::measure("Enter", &small).w) as i32 + ui::px(36.0);
        let min_w = x + ui::px(16.0) + cw + ui::px(6.0) + h + pad;
        let wa = work_area_under_cursor();
        let iw = img.width() as f32;
        let ih = img.height() as f32;
        let k = 1.0f32.min(
            ((wa.w as f32 * 0.85 - (pad * 2) as f32) / iw)
                .min((wa.h as f32 * 0.85 - (bar + pad) as f32) / ih),
        );
        let vw = ((iw * k) as i32).max(1);
        let vh = ((ih * k) as i32).max(1);
        let w = (vw + pad * 2).max(min_w);
        let total_h = bar + vh + pad;
        let view = RectI::new((w - vw) / 2, bar, vw, vh);
        buttons[5] = RectI::new(w - pad - h, y, h, h);
        buttons[4] = RectI::new(buttons[5].x - ui::px(6.0) - cw, y, cw, h);
        let bounds = RectI::new(wa.x + (wa.w - w) / 2, wa.y + (wa.h - total_h) / 2, w, total_h);

        Self {
            hwnd: null_mut(),
            img,
            marks: Vec::new(),
            font,
            small,
            k,
            view,
            buttons,
            bounds,
            live: None,
            tool: Tool::Box,
            hot: -1,
            tracking_leave: false,
            closed: false,
            silent,
        }
    }

    pub fn width(&self) -> i32 { self.bounds.w }
    pub fn height(&self) -> i32 { self.bounds.h }

    fn stroke(&self) -> f32 {
        (ui::px(4.0) as f32 / self.k).max(2.0)
    }

    pub fn add_mark(&mut self, kind: Tool, pts: &[PointF]) {
        self.marks.push(Mark { kind, pts: pts.to_vec() });
    }

    fn show_window(ed: &Rc<RefCell<Editor>>) {
        ensure_class();
        let (bounds, silent) = {
            let st = ed.borrow();
            (st.bounds, st.silent)
        };
        let class_name = to_wide_nul("SnipEditor");
        let title = to_wide_nul("Snip");
        let hinst = unsafe { GetModuleHandleW(null()) };
        let ex = WS_EX_TOPMOST
            | if silent { WS_EX_LAYERED | WS_EX_TOOLWINDOW } else { 0 };
        let raw_rc = Rc::into_raw(ed.clone());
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
        ed.borrow_mut().hwnd = hwnd;
        unsafe {
            let icon_big = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, 32, 32, 0);
            let icon_small = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, 16, 16, 0);
            if !icon_big.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon_big as LPARAM);
            }
            if !icon_small.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon_small as LPARAM);
            }
            if silent {
                SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
                ShowWindow(hwnd, SW_SHOWNA);
            } else {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn close_rc(ed: &Rc<RefCell<Editor>>) {
        let hwnd = {
            let mut st = ed.borrow_mut();
            if st.closed {
                return;
            }
            st.closed = true;
            st.hwnd
        };
        if !hwnd.is_null() {
            unsafe { DestroyWindow(hwnd) };
        }
    }

    pub fn draw(&self, g: &Graphics) {
        g.clear(BG);
        ui::smooth(g);
        g.set_text_hint(TEXT_RENDERING_HINT_CLEAR_TYPE_GRID_FIT);
        for i in 0..self.buttons.len() {
            self.draw_button(g, i);
        }
        g.set_interpolation(if self.k < 1.0 {
            INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC
        } else {
            INTERPOLATION_MODE_NEAREST_NEIGHBOR
        });
        g.draw_image_rect_rect(
            &self.img,
            self.view,
            RectI::new(0, 0, self.img.width(), self.img.height()),
        );
        g.set_smoothing(SMOOTHING_MODE_NONE);
        {
            let edge = Pen::new(ui::EDGE, 1.0);
            g.draw_rect(&edge, self.view.x - 1, self.view.y - 1, self.view.w + 1, self.view.h + 1);
            g.draw_rect(&edge, 0, 0, self.bounds.w - 1, self.bounds.h - 1);
        }
        let s = g.save();
        g.set_clip_rect(self.view, COMBINE_MODE_REPLACE);
        g.translate(self.view.x as f32, self.view.y as f32);
        g.scale(self.k, self.k);
        ui::smooth(g);
        let sw = self.stroke();
        for m in &self.marks {
            draw_mark(g, m, sw);
        }
        if let Some(ref m) = self.live {
            draw_mark(g, m, sw);
        }
        g.restore(s);
    }

    fn draw_button(&self, g: &Graphics, i: usize) {
        let r = self.buttons[i];
        let sel = i < 3 && (self.tool as usize) == i;
        let primary = i == 4;
        let fill = if primary {
            if self.hot == i as i32 { rgb(150, 163, 255) } else { ui::ACCENT }
        } else if sel || self.hot == i as i32 {
            BTN_HOT
        } else if i == 5 {
            BG
        } else {
            BTN
        };
        ui::fill_round(g, r.to_f(), ui::px(8.0) as f32, fill);
        let fg = if primary { rgb(18, 20, 28) } else { ui::TEXT };
        let lbl = label(i);
        let m = ui::measure(lbl, &self.font);
        let mut tx = (r.x + ui::px(13.0)) as f32;
        let ty = r.y as f32 + (r.h as f32 - m.h) / 2.0;
        if i < 3 {
            draw_icon(
                g,
                i,
                RectF::new(
                    (r.x + ui::px(12.0)) as f32,
                    r.y as f32 + (r.h - ui::px(14.0)) as f32 / 2.0,
                    ui::px(14.0) as f32,
                    ui::px(14.0) as f32,
                ),
                if sel { RED } else { ui::MUTED },
            );
            tx = (r.x + ui::px(34.0)) as f32;
        }
        if i == 5 {
            tx = r.x as f32 + (r.w as f32 - m.w) / 2.0;
        }
        let b = SolidBrush::new(fg);
        ui::with_typo(|typo| {
            g.draw_string_pt(lbl, &self.font, &b, tx, ty, typo);
            if primary {
                let eb = SolidBrush::new(argb(150, 18, 20, 28));
                let em = ui::measure("Enter", &self.small);
                g.draw_string_pt(
                    "Enter",
                    &self.small,
                    &eb,
                    (r.right() - ui::px(12.0)) as f32 - em.w,
                    r.y as f32 + (r.h as f32 - em.h) / 2.0,
                    typo,
                );
            }
        });
    }

    fn to_img(&self, p: PointI) -> PointF {
        let x = ((p.x - self.view.x) as f32 / self.k)
            .max(0.0)
            .min(self.img.width() as f32);
        let y = ((p.y - self.view.y) as f32 / self.k)
            .max(0.0)
            .min(self.img.height() as f32);
        PointF { x, y }
    }

    fn hit_button(&self, p: PointI) -> i32 {
        for (i, r) in self.buttons.iter().enumerate() {
            if r.contains_pt(p.x, p.y) {
                return i as i32;
            }
        }
        -1
    }

    fn render_marked(&self) -> Option<Bitmap> {
        let w = self.img.width();
        let h = self.img.height();
        let b = Bitmap::new_argb(w, h)?;
        if let Some(g) = Graphics::from_bitmap(&b) {
            g.draw_image_rect(&self.img, 0, 0, w, h);
            ui::smooth(&g);
            let sw = self.stroke();
            for m in &self.marks {
                draw_mark(&g, m, sw);
            }
        }
        Some(b)
    }

    fn press_rc(ed: &Rc<RefCell<Editor>>, b: usize) {
        if b == 4 {
            Self::finish_rc(ed);
            return;
        }
        if b >= 5 {
            Self::close_rc(ed);
            return;
        }
        let hwnd = {
            let mut st = ed.borrow_mut();
            match b {
                0 => st.tool = Tool::Box,
                1 => st.tool = Tool::Arrow,
                2 => st.tool = Tool::Pen,
                3 => { st.marks.pop(); }
                _ => {}
            }
            st.hwnd
        };
        if !hwnd.is_null() {
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
    }

    fn finish_rc(ed: &Rc<RefCell<Editor>>) {
        let result = {
            let st = ed.borrow();
            if st.marks.is_empty() {
                None
            } else {
                st.render_marked()
            }
        };
        Self::close_rc(ed);
        if let Some(bmp) = result {
            let sub = format!("{} × {}", bmp.width(), bmp.height());
            clipboard::set_image(&bmp);
            toast::show(Some(bmp), &sub, false);
        }
    }
}

fn draw_icon(g: &Graphics, i: usize, r: RectF, c: Argb) {
    let p = Pen::new(c, ui::px(2.0) as f32);
    p.set_round_caps();
    if i == 0 {
        let path = Path::round_rect(r, ui::px(3.0) as f32);
        g.draw_path(&p, &path);
    } else if i == 1 {
        let cap = ArrowCap::new(2.4, 2.4, true);
        p.set_custom_end_cap(&cap);
        g.draw_line_f(&p, r.left() + 1.0, r.bottom() - 1.0, r.right() - 2.0, r.top() + 2.0);
    } else {
        g.draw_bezier(
            &p,
            r.left(),
            r.bottom() - 2.0,
            r.left() + r.w * 0.35,
            r.top() - 3.0,
            r.left() + r.w * 0.6,
            r.bottom() + 3.0,
            r.right(),
            r.top() + 2.0,
        );
    }
}

fn draw_mark(g: &Graphics, m: &Mark, w: f32) {
    if m.pts.len() < 2 {
        return;
    }
    let a = m.pts[0];
    let b = m.pts[m.pts.len() - 1];
    let p = Pen::new(RED, w);
    p.set_round_caps();
    match m.kind {
        Tool::Box => {
            let r = RectF::from_ltrb(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
            if r.w < 1.0 || r.h < 1.0 {
                return;
            }
            let rad = (w * 1.5).min(r.w.min(r.h) / 2.0).max(0.5);
            let path = Path::round_rect(r, rad);
            g.draw_path(&p, &path);
        }
        Tool::Arrow => {
            let cap = ArrowCap::new(3.2, 3.6, true);
            p.set_custom_end_cap(&cap);
            g.draw_line_f(&p, a.x, a.y, b.x, b.y);
        }
        Tool::Pen => {
            g.draw_lines_f(&p, &m.pts);
        }
    }
}

fn ensure_class() {
    CLASS_REG.with(|c| {
        if *c.borrow() {
            return;
        }
        let name = to_wide_nul("SnipEditor");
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

unsafe fn get_editor(hwnd: HWND) -> Option<Rc<RefCell<Editor>>> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Editor>;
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
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Editor>;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !ptr.is_null() {
            let ed = Rc::from_raw(ptr);
            ed.borrow_mut().closed = true;
            CURRENT.with(|c| {
                let mut cur = c.borrow_mut();
                if let Some(ref existing) = *cur {
                    if Rc::ptr_eq(existing, &ed) {
                        *cur = None;
                    }
                }
            });
            drop(ed);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let Some(ed) = get_editor(hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                let (w, h) = {
                    let st = ed.borrow();
                    (st.bounds.w, st.bounds.h)
                };
                if w > 0 && h > 0 {
                    let mem_dc = CreateCompatibleDC(hdc);
                    let hbm = CreateCompatibleBitmap(hdc, w, h);
                    let old = SelectObject(mem_dc, hbm);
                    if let Some(g) = Graphics::from_hdc(mem_dc) {
                        ed.borrow().draw(&g);
                    }
                    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                    SelectObject(mem_dc, old);
                    DeleteObject(hbm);
                    DeleteDC(mem_dc);
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                let cur = {
                    let st = ed.borrow();
                    if st.live.is_some() {
                        IDC_CROSS
                    } else if st.hit_button(PointI { x: pt.x, y: pt.y }) >= 0 {
                        IDC_HAND
                    } else if st.view.contains_pt(pt.x, pt.y) {
                        IDC_CROSS
                    } else {
                        IDC_ARROW
                    }
                };
                SetCursor(LoadCursorW(null_mut(), cur));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let pt = PointI {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            let action = {
                let mut st = ed.borrow_mut();
                let b = st.hit_button(pt);
                if b >= 0 {
                    1 + b
                } else if pt.y < st.view.y - ui::px(4.0) {
                    -1
                } else {
                    let kind = st.tool;
                    let p0 = st.to_img(pt);
                    st.live = Some(Mark { kind, pts: vec![p0] });
                    0
                }
            };
            if action > 0 {
                Editor::press_rc(&ed, (action - 1) as usize);
            } else if action == -1 {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            } else {
                SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            let pt = PointI {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            let (inv_view, inv_all, need_track) = {
                let mut st = ed.borrow_mut();
                let track = if !st.tracking_leave {
                    st.tracking_leave = true;
                    true
                } else {
                    false
                };
                if st.live.is_some() {
                    let q = st.to_img(pt);
                    let k = st.k;
                    if let Some(ref mut live) = st.live {
                        let last = *live.pts.last().unwrap();
                        if live.kind == Tool::Pen {
                            if (q.x - last.x).abs() + (q.y - last.y).abs() >= 1.5 / k {
                                live.pts.push(q);
                            }
                        } else if live.pts.len() == 1 {
                            live.pts.push(q);
                        } else {
                            live.pts[1] = q;
                        }
                    }
                    (Some(st.view), false, track)
                } else {
                    let h = st.hit_button(pt);
                    let changed = h != st.hot;
                    st.hot = h;
                    (None, changed, track)
                }
            };
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
            }
            if let Some(v) = inv_view {
                let wr = v.to_win_rect();
                InvalidateRect(hwnd, &wr, 0);
            } else if inv_all {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let had_live = {
                let mut st = ed.borrow_mut();
                if let Some(live) = st.live.take() {
                    if live.pts.len() >= 2 {
                        let a = live.pts[0];
                        let b = *live.pts.last().unwrap();
                        if (a.x - b.x).abs() + (a.y - b.y).abs() > 3.0 / st.k {
                            st.marks.push(live);
                        }
                    }
                    true
                } else {
                    false
                }
            };
            if had_live {
                ReleaseCapture();
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = {
                let mut st = ed.borrow_mut();
                st.tracking_leave = false;
                if st.hot != -1 {
                    st.hot = -1;
                    true
                } else {
                    false
                }
            };
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            if vk == VK_RETURN || (ctrl && vk == b'C' as u16) {
                Editor::finish_rc(&ed);
            } else if vk == VK_ESCAPE {
                Editor::close_rc(&ed);
            } else if ctrl && vk == b'Z' as u16 {
                Editor::press_rc(&ed, 3);
            } else if vk == b'1' as u16 || vk == VK_NUMPAD1 {
                Editor::press_rc(&ed, 0);
            } else if vk == b'2' as u16 || vk == VK_NUMPAD2 {
                Editor::press_rc(&ed, 1);
            } else if vk == b'3' as u16 || vk == VK_NUMPAD3 {
                Editor::press_rc(&ed, 2);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
