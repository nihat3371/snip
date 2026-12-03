use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC,
    DeleteObject, EndPaint, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    KillTimer, LoadCursorW, RegisterClassW, SetForegroundWindow, SetLayeredWindowAttributes,
    SetTimer, SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, HTCLIENT, IDC_CROSS, IDC_HAND,
    LWA_ALPHA, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOW, SW_SHOWNA, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::clipboard;
use crate::gdip::{
    argb, rgb, to_wide_nul, with_alpha, Argb, Bitmap, Font, Graphics, Path, Pen, PointI, RectF,
    RectI, SizeF, SolidBrush, COMBINE_MODE_INTERSECT, COMPOSITING_MODE_SOURCE_COPY,
    COMPOSITING_MODE_SOURCE_OVER, INTERPOLATION_MODE_NEAREST_NEIGHBOR, PIXEL_FORMAT_32BPP_ARGB,
    PIXEL_FORMAT_32BPP_PARGB, TEXT_RENDERING_HINT_CLEAR_TYPE_GRID_FIT,
};
use crate::history;
use crate::toast;
use crate::ui;

const PANEL_BG: Argb = rgb(30, 31, 36);
const PANEL_LINE: Argb = rgb(44, 46, 54);
const PANEL_EDGE: Argb = rgb(66, 69, 80);
const PANEL_SUB: Argb = rgb(176, 179, 190);
const PANEL_HOVER: Argb = rgb(46, 48, 57);

const TIMER_ANIM: usize = 1;

thread_local! {
    static CLASS_REG: RefCell<bool> = const { RefCell::new(false) };
    static CURRENT: RefCell<Option<Rc<RefCell<Overlay>>>> = const { RefCell::new(None) };
}

pub fn capture_screen(x: i32, y: i32, w: i32, h: i32) -> Option<Bitmap> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits = null_mut();
        let hbm = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, hbm);
        BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY);

        let bmp = Bitmap::new_pargb(w, h);
        if let Some(ref b) = bmp {
            if let Some(mut locked) = b.lock_write(RectI::new(0, 0, w, h), PIXEL_FORMAT_32BPP_PARGB) {
                let src = bits as *const u8;
                let row_bytes = (w as usize) * 4;
                for row in 0..(h as usize) {
                    let s = src.add(row * row_bytes);
                    let d = locked.scan0.offset((row as isize) * (locked.stride as isize));
                    std::ptr::copy_nonoverlapping(s, d, row_bytes);
                    for col in 0..(w as usize) {
                        *d.add(col * 4 + 3) = 255;
                    }
                }
                b.unlock(&mut locked);
            }
        }

        SelectObject(mem_dc, old);
        DeleteObject(hbm);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
        bmp
    }
}

pub fn primary_monitor_rects() -> (RectI, RectI) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            (RectI::from_win_rect(mi.rcMonitor), RectI::from_win_rect(mi.rcWork))
        } else {
            let r = RectI::new(0, 0, 1920, 1080);
            (r, r)
        }
    }
}

pub struct Overlay {
    pub hwnd: HWND,
    shot: Bitmap,
    dim: Bitmap,
    bounds: RectI,
    primary: RectI,
    work: RectI,
    hint_font: Font,
    badge_font: Font,
    row_font: Font,
    sub_font: Font,
    head_font: Font,
    clock: Instant,
    start: PointI,
    dragging: bool,
    hover: i32,
    pub sel: RectI,
    pub anim: f32,
    pub closed: bool,
    silent: bool,
}

impl Overlay {
    pub fn new(shot: Bitmap, bounds: RectI, primary: RectI, work: RectI, silent: bool) -> Self {
        let w = shot.width();
        let h = shot.height();
        let all = RectI::new(0, 0, w, h);
        let dim = Bitmap::new_pargb(w, h).expect("dim bitmap");
        if let Some(g) = Graphics::from_bitmap(&dim) {
            let b = SolidBrush::new(argb(150, 0, 0, 0));
            g.draw_image_rect_rect(&shot, all, all);
            g.fill_rect(&b, all);
        }
        Self {
            hwnd: null_mut(),
            shot,
            dim,
            bounds,
            primary,
            work,
            hint_font: ui::font(15.0),
            badge_font: ui::font(13.0),
            row_font: ui::font(16.0),
            sub_font: ui::font(13.0),
            head_font: ui::font_semibold(15.0),
            clock: Instant::now(),
            start: PointI::default(),
            dragging: false,
            hover: -1,
            sel: RectI::EMPTY,
            anim: 0.0,
            closed: false,
            silent,
        }
    }

    pub fn open() {
        let already = CURRENT.with(|c| c.borrow().is_some());
        if already {
            return;
        }
        toast::close_now();
        let (vs_x, vs_y, vs_w, vs_h) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let Some(shot) = capture_screen(vs_x, vs_y, vs_w, vs_h) else {
            return;
        };
        let (p_raw, w_raw) = primary_monitor_rects();
        let p = p_raw.offset(-vs_x, -vs_y);
        let w = w_raw.offset(-vs_x, -vs_y);
        let bounds = RectI::new(vs_x, vs_y, vs_w, vs_h);
        let ov = Rc::new(RefCell::new(Overlay::new(shot, bounds, p, w, false)));
        CURRENT.with(|c| *c.borrow_mut() = Some(ov.clone()));
        Self::show_window(&ov);
    }

    pub fn show_window(ov: &Rc<RefCell<Overlay>>) {
        ensure_class();
        let (bounds, silent) = {
            let st = ov.borrow();
            (st.bounds, st.silent)
        };
        let class_name = to_wide_nul("SnipOverlay");
        let title = to_wide_nul("Snip");
        let hinst = unsafe { GetModuleHandleW(null()) };
        let mut ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        if silent {
            ex |= WS_EX_LAYERED;
        }
        let raw_rc = Rc::into_raw(ov.clone());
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
            let mut st = ov.borrow_mut();
            st.hwnd = hwnd;
            st.clock = Instant::now();
        }
        unsafe {
            if silent {
                SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
                ShowWindow(hwnd, SW_SHOWNA);
            } else {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            SetTimer(hwnd, TIMER_ANIM, 15, None);
        }
    }

    pub fn close_rc(ov: &Rc<RefCell<Overlay>>) {
        let hwnd = {
            let mut st = ov.borrow_mut();
            if st.closed {
                return;
            }
            st.closed = true;
            st.hwnd
        };
        if !hwnd.is_null() {
            unsafe {
                KillTimer(hwnd, TIMER_ANIM);
                DestroyWindow(hwnd);
            }
        }
    }

    pub fn draw(&self, g: &Graphics, clip: RectI) {
        g.set_compositing(COMPOSITING_MODE_SOURCE_COPY);
        g.set_interpolation(INTERPOLATION_MODE_NEAREST_NEIGHBOR);
        g.draw_image_rect_rect(&self.dim, clip, clip);
        let has = self.sel.w > 2 && self.sel.h > 2;
        if has {
            let r = self.sel.intersect(clip);
            if r.w > 0 && r.h > 0 {
                g.draw_image_rect_rect(&self.shot, r, r);
            }
        }
        g.set_compositing(COMPOSITING_MODE_SOURCE_OVER);
        if !self.dragging && self.anim > 0.0 {
            self.draw_panel(g);
        }
        if has {
            self.draw_selection(g);
        } else if !self.dragging {
            self.draw_hint(g);
        }
    }

    fn row_h(&self) -> i32 { ui::px(62.0) }
    fn head(&self) -> i32 { ui::px(46.0) }

    fn rows(&self) -> i32 {
        let count = history::count() as i32;
        let fit = (self.work.h - ui::px(24.0) - self.head() - ui::px(8.0)) / self.row_h();
        1.max(1.max(count).min((history::MAX as i32).min(fit)))
    }

    fn item_count(&self) -> usize {
        history::count().min(self.rows().max(0) as usize)
    }

    fn panel_rect(&self) -> RectI {
        let w = ui::px(400.0);
        let h = self.head() + self.rows() * self.row_h() + ui::px(8.0);
        let mut r = RectI::new(
            self.work.right() - w - ui::px(12.0),
            self.work.bottom() - h - ui::px(12.0),
            w,
            h,
        );
        let e = 1.0 - (1.0 - self.anim).powi(3);
        r = r.offset(0, ((1.0 - e) * (h + ui::px(12.0)) as f32) as i32);
        r
    }

    fn panel_area(&self) -> RectI {
        let r = self.panel_rect();
        let h = self.head() + self.rows() * self.row_h() + ui::px(8.0);
        RectI::from_ltrb(
            r.left() - ui::px(12.0),
            self.work.bottom() - h - ui::px(24.0),
            r.right() + ui::px(12.0),
            self.work.bottom(),
        )
    }

    pub fn item_rect(&self, i: usize) -> RectI {
        let p = self.panel_rect();
        let rh = self.row_h();
        RectI::new(
            p.x + ui::px(6.0),
            p.y + self.head() + (i as i32) * rh,
            p.w - ui::px(12.0),
            rh - ui::px(2.0),
        )
    }

    fn hit_item(&self, pt: PointI) -> i32 {
        if self.dragging || self.anim <= 0.0 {
            return -1;
        }
        let n = self.item_count();
        for i in 0..n {
            if self.item_rect(i).contains_pt(pt.x, pt.y) {
                return i as i32;
            }
        }
        -1
    }

    fn draw_panel(&self, g: &Graphics) {
        let state = g.save();
        g.set_clip_rect(
            RectI::from_ltrb(0, 0, self.bounds.w, self.work.bottom()),
            COMBINE_MODE_INTERSECT,
        );
        ui::smooth(g);
        g.set_text_hint(TEXT_RENDERING_HINT_CLEAR_TYPE_GRID_FIT);
        let p = self.panel_rect();
        for s in (1..=3).rev() {
            let inf = p.inflate(ui::px((s * 3) as f32), ui::px((s * 3) as f32));
            ui::fill_round(g, inf.to_f(), ui::px((14 + s * 3) as f32) as f32, argb(28, 0, 0, 0));
        }
        ui::fill_round(g, p.to_f(), ui::px(14.0) as f32, PANEL_BG);
        {
            let path = Path::round_rect(p.to_f(), ui::px(14.0) as f32);
            let e = Pen::new(PANEL_EDGE, 1.0);
            g.draw_path(&e, &path);
        }

        let sub = SolidBrush::new(PANEL_SUB);
        let text = SolidBrush::new(ui::TEXT);
        let line = Pen::new(PANEL_LINE, 1.0);
        let one = ui::clone_typo();
        one.set_no_wrap();
        one.set_ellipsis_char();
        let mid = ui::clone_typo();
        mid.set_center();

        ui::with_typo(|typo| {
            g.draw_string_pt(
                ui::t("Clipboard", "Pano"),
                &self.head_font,
                &text,
                (p.x + ui::px(16.0)) as f32,
                (p.y + ui::px(15.0)) as f32,
                typo,
            );
            let hint = ui::t("click or press 1-0", "tıkla ya da 1-0");
            let hw = ui::measure(hint, &self.sub_font).w;
            g.draw_string_pt(
                hint,
                &self.sub_font,
                &sub,
                (p.right() - ui::px(16.0)) as f32 - hw,
                (p.y + ui::px(17.0)) as f32,
                typo,
            );
        });

        let item_count = self.item_count();
        history::with_items(|items| {
            if items.is_empty() {
                ui::with_typo(|typo| {
                    g.draw_string_pt(
                        ui::t("Things you copy show up here", "Kopyaladıkların burada görünür"),
                        &self.row_font,
                        &sub,
                        (p.x + ui::px(16.0)) as f32,
                        (p.y + self.head() + ui::px(18.0)) as f32,
                        typo,
                    );
                });
            }
            for i in 0..item_count {
                let c = &items[i];
                let r = self.item_rect(i);
                if i as i32 == self.hover {
                    ui::fill_round(g, r.to_f(), ui::px(10.0) as f32, PANEL_HOVER);
                } else if i > 0 && (i as i32 - 1) != self.hover {
                    g.draw_line_i(&line, r.x + ui::px(10.0), r.y - 1, r.right() - ui::px(10.0), r.y - 1);
                }
                let tb = RectI::new(
                    r.x + ui::px(10.0),
                    r.y + (r.h - ui::px(40.0)) / 2,
                    ui::px(56.0),
                    ui::px(40.0),
                );
                let (title, info) = if let (Some(ref thumb), Some(ref img)) = (&c.thumb, &c.image) {
                    let tw = thumb.width();
                    let th = thumb.height();
                    g.draw_image_rect(thumb, tb.x + (tb.w - tw) / 2, tb.y + (tb.h - th) / 2, tw, th);
                    (
                        ui::t("Image", "Görsel").to_string(),
                        format!("{} × {}", img.width(), img.height()),
                    )
                } else {
                    ui::fill_round(g, tb.to_f(), ui::px(8.0) as f32, PANEL_LINE);
                    g.draw_string_rect("Aa", &self.row_font, &sub, tb.to_f(), &mid);
                    let txt = c.text.as_deref().unwrap_or("");
                    (
                        ui::one_line(txt, 120),
                        format!("{}{}", txt.encode_utf16().count(), ui::t(" chars", " karakter")),
                    )
                };
                let kc = RectI::new(
                    r.right() - ui::px(34.0),
                    r.y + (r.h - ui::px(24.0)) / 2,
                    ui::px(24.0),
                    ui::px(24.0),
                );
                ui::fill_round(
                    g,
                    kc.to_f(),
                    ui::px(6.0) as f32,
                    if i as i32 == self.hover { PANEL_EDGE } else { PANEL_LINE },
                );
                let key_txt = ((i + 1) % 10).to_string();
                g.draw_string_rect(&key_txt, &self.sub_font, &text, kc.to_f(), &mid);

                let tx = (tb.right() + ui::px(12.0)) as f32;
                let tw = (kc.left() - ui::px(10.0)) as f32 - tx;
                let ty = r.y as f32 + (r.h - ui::px(42.0)) as f32 / 2.0;
                g.draw_string_rect(&title, &self.row_font, &text, RectF::new(tx, ty, tw, ui::px(23.0) as f32), &one);
                let sub_txt = format!("{}  ·  {}", info, history::ago(c.at));
                g.draw_string_rect(
                    &sub_txt,
                    &self.sub_font,
                    &sub,
                    RectF::new(tx, ty + ui::px(24.0) as f32, tw, ui::px(19.0) as f32),
                    &one,
                );
            }
        });

        g.restore(state);
    }

    fn draw_selection(&self, g: &Graphics) {
        let s = self.sel;
        {
            let p = Pen::new(with_alpha(220, ui::TEXT), 1.0);
            g.draw_rect(&p, s.x, s.y, s.w - 1, s.h - 1);
        }
        ui::smooth(g);
        let k = ui::px(16.0).min((s.w / 2).min(s.h / 2));
        let (l, t, r, b) = (s.left(), s.top(), s.right() - 1, s.bottom() - 1);
        {
            let p = Pen::new(ui::ACCENT, ui::px(3.0) as f32);
            p.set_round_caps();
            g.draw_lines_i(&p, &[PointI { x: l, y: t + k }, PointI { x: l, y: t }, PointI { x: l + k, y: t }]);
            g.draw_lines_i(&p, &[PointI { x: r - k, y: t }, PointI { x: r, y: t }, PointI { x: r, y: t + k }]);
            g.draw_lines_i(&p, &[PointI { x: l, y: b - k }, PointI { x: l, y: b }, PointI { x: l + k, y: b }]);
            g.draw_lines_i(&p, &[PointI { x: r - k, y: b }, PointI { x: r, y: b }, PointI { x: r, y: b - k }]);
        }
        let (br, txt) = self.badge_rect(s);
        ui::fill_round(g, br, ui::px(8.0) as f32, ui::PILL);
        let tb = SolidBrush::new(ui::TEXT);
        let f = ui::clone_typo();
        f.set_center();
        g.draw_string_rect(&txt, &self.badge_font, &tb, br, &f);
    }

    pub fn badge_rect(&self, s: RectI) -> (RectF, String) {
        let txt = format!("{} × {}", s.w, s.h);
        let m = ui::measure(&txt, &self.badge_font);
        let w = m.w + ui::px(18.0) as f32;
        let h = m.h + ui::px(10.0) as f32;
        let mut y = (s.bottom() + ui::px(10.0)) as f32;
        let sh = self.shot.height() as f32;
        let sw = self.shot.width() as f32;
        if y + h > sh {
            y = (s.top() - ui::px(10.0)) as f32 - h;
        }
        if y < 0.0 {
            y = (s.bottom() - ui::px(10.0)) as f32 - h;
        }
        let x = (s.left().max(0) as f32).min(sw - w);
        (RectF::new(x, y, w, h), txt)
    }

    fn hint_layout(&self) -> (RectF, &'static str, &'static str, SizeF) {
        let a = ui::t("Drag to select", "Seçmek için sürükle");
        let b = ui::t("Esc to cancel", "Esc iptal");
        let ma = ui::measure(a, &self.hint_font);
        let mb = ui::measure(b, &self.hint_font);
        let gap = ui::px(14.0) as f32;
        let padx = ui::px(18.0) as f32;
        let pady = ui::px(10.0) as f32;
        let tw = ma.w + gap + mb.w;
        let th = ma.h.max(mb.h);
        let cx = self.primary.x as f32 + self.primary.w as f32 / 2.0;
        (
            RectF::new(cx - tw / 2.0 - padx, (self.primary.y + ui::px(28.0)) as f32, tw + padx * 2.0, th + pady * 2.0),
            a,
            b,
            ma,
        )
    }

    fn draw_hint(&self, g: &Graphics) {
        ui::smooth(g);
        let (pill, a, b, ma) = self.hint_layout();
        ui::fill_round(g, pill, pill.h / 2.0, ui::PILL);
        let x = pill.x + ui::px(18.0) as f32;
        let y = pill.y + ui::px(10.0) as f32;
        let t = SolidBrush::new(ui::TEXT);
        let m = SolidBrush::new(ui::MUTED);
        ui::with_typo(|typo| {
            g.draw_string_pt(a, &self.hint_font, &t, x, y, typo);
            g.draw_string_pt(b, &self.hint_font, &m, x + ma.w + ui::px(14.0) as f32, y, typo);
        });
    }

    fn damage(&self, s: RectI) -> RectI {
        if s.w <= 2 || s.h <= 2 {
            return RectI::EMPTY;
        }
        let (br, _) = self.badge_rect(s);
        let badge = br.ceiling().inflate(2, 2);
        s.inflate(ui::px(4.0), ui::px(4.0)).union(badge)
    }

    pub fn pick_rc(ov: &Rc<RefCell<Overlay>>, i: i32) {
        let count = ov.borrow().item_count() as i32;
        if i < 0 || i >= count {
            return;
        }
        Self::close_rc(ov);
        if let Some((img, sub, editable)) = history::use_item(i as usize) {
            toast::show(img, &sub, editable);
        }
    }

    pub fn down_rc(ov: &Rc<RefCell<Overlay>>, p: PointI) {
        let hit_in_panel = {
            let st = ov.borrow();
            if st.anim > 0.0 && st.panel_rect().contains_pt(p.x, p.y) {
                Some(st.hit_item(p))
            } else {
                None
            }
        };
        if let Some(idx) = hit_in_panel {
            Self::pick_rc(ov, idx);
            return;
        }
        let (hwnd, panel_area, hint_rect) = {
            let mut st = ov.borrow_mut();
            let pa = st.panel_area();
            st.dragging = true;
            st.start = p;
            st.sel = RectI::EMPTY;
            let (pill, _, _, _) = st.hint_layout();
            (st.hwnd, pa, pill.ceiling().inflate(2, 2))
        };
        if !hwnd.is_null() {
            unsafe {
                SetCapture(hwnd);
                let wr1 = panel_area.to_win_rect();
                InvalidateRect(hwnd, &wr1, 0);
                let wr2 = hint_rect.to_win_rect();
                InvalidateRect(hwnd, &wr2, 0);
            }
        }
    }

    pub fn drag_rc(ov: &Rc<RefCell<Overlay>>, p: PointI) {
        let (hwnd, dmg) = {
            let mut st = ov.borrow_mut();
            let old = st.damage(st.sel);
            let full = RectI::new(0, 0, st.shot.width(), st.shot.height());
            let raw = RectI::from_ltrb(
                st.start.x.min(p.x),
                st.start.y.min(p.y),
                st.start.x.max(p.x),
                st.start.y.max(p.y),
            );
            st.sel = full.intersect(raw);
            let d = old.union(st.damage(st.sel));
            (st.hwnd, d)
        };
        if !hwnd.is_null() && !dmg.is_empty() {
            unsafe {
                let wr = dmg.to_win_rect();
                InvalidateRect(hwnd, &wr, 0);
            }
        }
    }

    pub fn up_rc(ov: &Rc<RefCell<Overlay>>, p: PointI) {
        if !ov.borrow().dragging {
            return;
        }
        Self::drag_rc(ov, p);
        let (hwnd, result) = {
            let mut st = ov.borrow_mut();
            st.dragging = false;
            let res = if st.sel.w > 2 && st.sel.h > 2 {
                st.shot
                    .clone_area(st.sel, PIXEL_FORMAT_32BPP_ARGB)
                    .and_then(|c| c.clone_argb())
            } else {
                None
            };
            (st.hwnd, res)
        };
        if !hwnd.is_null() {
            unsafe { ReleaseCapture() };
        }
        Self::close_rc(ov);
        if let Some(bmp) = result {
            let sub = format!("{} × {}", bmp.width(), bmp.height());
            clipboard::set_image(&bmp);
            toast::show(Some(bmp), &sub, true);
        }
    }
}

fn ensure_class() {
    CLASS_REG.with(|c| {
        if *c.borrow() {
            return;
        }
        let name = to_wide_nul("SnipOverlay");
        let hinst = unsafe { GetModuleHandleW(null()) };
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_CROSS) },
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
        };
        unsafe { RegisterClassW(&wc) };
        *c.borrow_mut() = true;
    });
}

unsafe fn get_overlay(hwnd: HWND) -> Option<Rc<RefCell<Overlay>>> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Overlay>;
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
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<Overlay>;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !ptr.is_null() {
            let ov = Rc::from_raw(ptr);
            ov.borrow_mut().closed = true;
            CURRENT.with(|c| {
                let mut cur = c.borrow_mut();
                if let Some(ref existing) = *cur {
                    if Rc::ptr_eq(existing, &ov) {
                        *cur = None;
                    }
                }
            });
            drop(ov);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let Some(ov) = get_overlay(hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let clip = RectI::from_win_rect(ps.rcPaint);
            if !hdc.is_null() && clip.w > 0 && clip.h > 0 {
                let mem_dc = CreateCompatibleDC(hdc);
                let hbm = CreateCompatibleBitmap(hdc, clip.w, clip.h);
                let old = SelectObject(mem_dc, hbm);
                if let Some(g) = Graphics::from_hdc(mem_dc) {
                    g.translate(-clip.x as f32, -clip.y as f32);
                    ov.borrow().draw(&g, clip);
                }
                BitBlt(hdc, clip.x, clip.y, clip.w, clip.h, mem_dc, 0, 0, SRCCOPY);
                SelectObject(mem_dc, old);
                DeleteObject(hbm);
                DeleteDC(mem_dc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                let (done, area) = {
                    let mut st = ov.borrow_mut();
                    let ms = st.clock.elapsed().as_secs_f32() * 1000.0;
                    st.anim = (ms / 200.0).min(1.0);
                    (st.anim >= 1.0, st.panel_area())
                };
                if done {
                    KillTimer(hwnd, TIMER_ANIM);
                }
                let wr = area.to_win_rect();
                InvalidateRect(hwnd, &wr, 0);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 == HTCLIENT {
                let cur = if ov.borrow().hover >= 0 { IDC_HAND } else { IDC_CROSS };
                windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(LoadCursorW(null_mut(), cur));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_RBUTTONDOWN => {
            Overlay::close_rc(&ov);
            0
        }
        WM_LBUTTONDOWN => {
            let pt = PointI {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            Overlay::down_rc(&ov, pt);
            0
        }
        WM_MOUSEMOVE => {
            let pt = PointI {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            if ov.borrow().dragging {
                Overlay::drag_rc(&ov, pt);
            } else {
                let mut inv = Vec::new();
                {
                    let mut st = ov.borrow_mut();
                    let h = st.hit_item(pt);
                    if h != st.hover {
                        if st.hover >= 0 {
                            inv.push(st.item_rect(st.hover as usize).inflate(2, 2));
                        }
                        if h >= 0 {
                            inv.push(st.item_rect(h as usize).inflate(2, 2));
                        }
                        st.hover = h;
                    }
                }
                for r in inv {
                    let wr = r.to_win_rect();
                    InvalidateRect(hwnd, &wr, 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let pt = PointI {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            Overlay::up_rc(&ov, pt);
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == 0x1B {
                // VK_ESCAPE
                Overlay::close_rc(&ov);
            } else if (0x30..=0x39).contains(&vk) {
                Overlay::pick_rc(&ov, ((vk - 0x30 + 9) % 10) as i32);
            } else if (0x60..=0x69).contains(&vk) {
                Overlay::pick_rc(&ov, ((vk - 0x60 + 9) % 10) as i32);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ANIM);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
