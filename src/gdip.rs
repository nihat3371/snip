#![allow(dead_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Graphics::Gdi::{HBITMAP, HDC, HPALETTE};

pub type GpStatus = i32;
pub type Argb = u32;

pub const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
pub const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

pub const UNIT_WORLD: i32 = 0;
pub const UNIT_PIXEL: i32 = 2;

pub const SMOOTHING_MODE_NONE: i32 = 3;
pub const SMOOTHING_MODE_ANTI_ALIAS: i32 = 4;

pub const PIXEL_OFFSET_MODE_HIGH_QUALITY: i32 = 2;

pub const TEXT_RENDERING_HINT_ANTI_ALIAS_GRID_FIT: i32 = 3;
pub const TEXT_RENDERING_HINT_CLEAR_TYPE_GRID_FIT: i32 = 5;

pub const COMPOSITING_MODE_SOURCE_OVER: i32 = 0;
pub const COMPOSITING_MODE_SOURCE_COPY: i32 = 1;

pub const INTERPOLATION_MODE_NEAREST_NEIGHBOR: i32 = 5;
pub const INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC: i32 = 7;

pub const COMBINE_MODE_REPLACE: i32 = 0;
pub const COMBINE_MODE_INTERSECT: i32 = 1;

pub const LINE_CAP_ROUND: i32 = 2;
pub const LINE_JOIN_ROUND: i32 = 2;

pub const FILL_MODE_ALTERNATE: i32 = 0;

pub const STRING_ALIGNMENT_NEAR: i32 = 0;
pub const STRING_ALIGNMENT_CENTER: i32 = 1;

pub const STRING_TRIMMING_ELLIPSIS_CHARACTER: i32 = 3;
pub const STRING_FORMAT_FLAG_NO_WRAP: i32 = 0x0000_1000;

pub const MATRIX_ORDER_PREPEND: i32 = 0;

pub const IMAGE_LOCK_MODE_READ: u32 = 1;
pub const IMAGE_LOCK_MODE_WRITE: u32 = 2;

pub const PNG_ENCODER_CLSID: GUID = GUID {
    data1: 0x557c_f406,
    data2: 0x1a04,
    data3: 0x11d3,
    data4: [0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e],
};

#[inline]
pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Argb {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> Argb {
    argb(255, r, g, b)
}

#[inline]
pub const fn with_alpha(a: u8, c: Argb) -> Argb {
    ((a as u32) << 24) | (c & 0x00FF_FFFF)
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    pub const EMPTY: RectI = RectI { x: 0, y: 0, w: 0, h: 0 };

    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn from_ltrb(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { x: l, y: t, w: r - l, h: b - t }
    }

    pub const fn left(self) -> i32 { self.x }
    pub const fn top(self) -> i32 { self.y }
    pub const fn right(self) -> i32 { self.x + self.w }
    pub const fn bottom(self) -> i32 { self.y + self.h }
    pub const fn is_empty(self) -> bool { self.w <= 0 || self.h <= 0 }

    pub const fn contains_pt(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self { x: self.x + dx, y: self.y + dy, w: self.w, h: self.h }
    }

    pub const fn inflate(self, dx: i32, dy: i32) -> Self {
        Self { x: self.x - dx, y: self.y - dy, w: self.w + dx * 2, h: self.h + dy * 2 }
    }

    pub fn intersect(self, other: Self) -> Self {
        let l = self.left().max(other.left());
        let t = self.top().max(other.top());
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        if r > l && b > t {
            Self::from_ltrb(l, t, r, b)
        } else {
            Self::EMPTY
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() { return other; }
        if other.is_empty() { return self; }
        let l = self.left().min(other.left());
        let t = self.top().min(other.top());
        let r = self.right().max(other.right());
        let b = self.bottom().max(other.bottom());
        Self::from_ltrb(l, t, r, b)
    }

    pub const fn to_f(self) -> RectF {
        RectF { x: self.x as f32, y: self.y as f32, w: self.w as f32, h: self.h as f32 }
    }

    pub const fn to_win_rect(self) -> windows_sys::Win32::Foundation::RECT {
        windows_sys::Win32::Foundation::RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }

    pub const fn from_win_rect(r: windows_sys::Win32::Foundation::RECT) -> Self {
        Self::from_ltrb(r.left, r.top, r.right, r.bottom)
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_ltrb(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self { x: l, y: t, w: r - l, h: b - t }
    }

    pub fn left(self) -> f32 { self.x }
    pub fn top(self) -> f32 { self.y }
    pub fn right(self) -> f32 { self.x + self.w }
    pub fn bottom(self) -> f32 { self.y + self.h }

    pub fn ceiling(self) -> RectI {
        RectI {
            x: self.x.ceil() as i32,
            y: self.y.ceil() as i32,
            w: self.w.ceil() as i32,
            h: self.h.ceil() as i32,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PointI {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct SizeF {
    pub w: f32,
    pub h: f32,
}

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
pub struct BitmapData {
    pub width: u32,
    pub height: u32,
    pub stride: i32,
    pub pixel_format: i32,
    pub scan0: *mut u8,
    pub reserved: usize,
}

pub enum GpGraphics {}
pub enum GpBitmap {}
pub enum GpImage {}
pub enum GpPen {}
pub enum GpBrush {}
pub enum GpSolidFill {}
pub enum GpPath {}
pub enum GpFontFamily {}
pub enum GpFont {}
pub enum GpStringFormat {}
pub enum GpCustomLineCap {}
pub enum GpAdjustableArrowCap {}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> GpStatus;
    fn GdiplusShutdown(token: usize);

    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut GpGraphics) -> GpStatus;
    fn GdipGetImageGraphicsContext(image: *mut GpImage, graphics: *mut *mut GpGraphics) -> GpStatus;
    fn GdipDeleteGraphics(graphics: *mut GpGraphics) -> GpStatus;
    fn GdipSaveGraphics(graphics: *mut GpGraphics, state: *mut u32) -> GpStatus;
    fn GdipRestoreGraphics(graphics: *mut GpGraphics, state: u32) -> GpStatus;
    fn GdipGraphicsClear(graphics: *mut GpGraphics, color: Argb) -> GpStatus;

    fn GdipSetSmoothingMode(graphics: *mut GpGraphics, mode: i32) -> GpStatus;
    fn GdipSetPixelOffsetMode(graphics: *mut GpGraphics, mode: i32) -> GpStatus;
    fn GdipSetTextRenderingHint(graphics: *mut GpGraphics, mode: i32) -> GpStatus;
    fn GdipSetCompositingMode(graphics: *mut GpGraphics, mode: i32) -> GpStatus;
    fn GdipSetInterpolationMode(graphics: *mut GpGraphics, mode: i32) -> GpStatus;
    fn GdipSetClipRectI(graphics: *mut GpGraphics, x: i32, y: i32, w: i32, h: i32, combine_mode: i32) -> GpStatus;
    fn GdipTranslateWorldTransform(graphics: *mut GpGraphics, dx: f32, dy: f32, order: i32) -> GpStatus;
    fn GdipScaleWorldTransform(graphics: *mut GpGraphics, sx: f32, sy: f32, order: i32) -> GpStatus;

    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *mut u8,
        bitmap: *mut *mut GpBitmap,
    ) -> GpStatus;
    fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut GpBitmap) -> GpStatus;
    fn GdipCreateBitmapFromHBITMAP(hbm: HBITMAP, hpal: HPALETTE, bitmap: *mut *mut GpBitmap) -> GpStatus;
    fn GdipCreateBitmapFromGdiDib(
        gdi_bitmap_info: *const c_void,
        gdi_bitmap_data: *mut c_void,
        bitmap: *mut *mut GpBitmap,
    ) -> GpStatus;
    fn GdipCreateHBITMAPFromBitmap(bitmap: *mut GpBitmap, hbm_return: *mut HBITMAP, background: Argb) -> GpStatus;
    fn GdipCloneBitmapAreaI(
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        format: i32,
        src: *mut GpBitmap,
        dst: *mut *mut GpBitmap,
    ) -> GpStatus;
    fn GdipBitmapLockBits(
        bitmap: *mut GpBitmap,
        rect: *const RectI,
        flags: u32,
        format: i32,
        locked_bitmap_data: *mut BitmapData,
    ) -> GpStatus;
    fn GdipBitmapUnlockBits(bitmap: *mut GpBitmap, locked_bitmap_data: *mut BitmapData) -> GpStatus;
    fn GdipBitmapGetPixel(bitmap: *mut GpBitmap, x: i32, y: i32, color: *mut Argb) -> GpStatus;

    fn GdipGetImageWidth(image: *mut GpImage, width: *mut u32) -> GpStatus;
    fn GdipGetImageHeight(image: *mut GpImage, height: *mut u32) -> GpStatus;
    fn GdipDisposeImage(image: *mut GpImage) -> GpStatus;
    fn GdipSaveImageToFile(
        image: *mut GpImage,
        filename: *const u16,
        clsid_encoder: *const GUID,
        encoder_params: *const c_void,
    ) -> GpStatus;

    fn GdipDrawImageRectI(graphics: *mut GpGraphics, image: *mut GpImage, x: i32, y: i32, w: i32, h: i32) -> GpStatus;
    fn GdipDrawImageRectRectI(
        graphics: *mut GpGraphics,
        image: *mut GpImage,
        dstx: i32,
        dsty: i32,
        dstw: i32,
        dsth: i32,
        srcx: i32,
        srcy: i32,
        srcw: i32,
        srch: i32,
        src_unit: i32,
        image_attributes: *const c_void,
        callback: *const c_void,
        callback_data: *const c_void,
    ) -> GpStatus;

    fn GdipCreateSolidFill(color: Argb, brush: *mut *mut GpSolidFill) -> GpStatus;
    fn GdipDeleteBrush(brush: *mut GpBrush) -> GpStatus;
    fn GdipFillRectangleI(graphics: *mut GpGraphics, brush: *mut GpBrush, x: i32, y: i32, w: i32, h: i32) -> GpStatus;
    fn GdipFillPath(graphics: *mut GpGraphics, brush: *mut GpBrush, path: *mut GpPath) -> GpStatus;

    fn GdipCreatePen1(color: Argb, width: f32, unit: i32, pen: *mut *mut GpPen) -> GpStatus;
    fn GdipDeletePen(pen: *mut GpPen) -> GpStatus;
    fn GdipSetPenStartCap(pen: *mut GpPen, start_cap: i32) -> GpStatus;
    fn GdipSetPenEndCap(pen: *mut GpPen, end_cap: i32) -> GpStatus;
    fn GdipSetPenLineJoin(pen: *mut GpPen, line_join: i32) -> GpStatus;
    fn GdipSetPenCustomEndCap(pen: *mut GpPen, custom_cap: *mut GpCustomLineCap) -> GpStatus;

    fn GdipCreateAdjustableArrowCap(
        height: f32,
        width: f32,
        is_filled: i32,
        cap: *mut *mut GpAdjustableArrowCap,
    ) -> GpStatus;
    fn GdipDeleteCustomLineCap(custom_cap: *mut GpCustomLineCap) -> GpStatus;

    fn GdipDrawLine(graphics: *mut GpGraphics, pen: *mut GpPen, x1: f32, y1: f32, x2: f32, y2: f32) -> GpStatus;
    fn GdipDrawLineI(graphics: *mut GpGraphics, pen: *mut GpPen, x1: i32, y1: i32, x2: i32, y2: i32) -> GpStatus;
    fn GdipDrawLines(graphics: *mut GpGraphics, pen: *mut GpPen, points: *const PointF, count: i32) -> GpStatus;
    fn GdipDrawLinesI(graphics: *mut GpGraphics, pen: *mut GpPen, points: *const PointI, count: i32) -> GpStatus;
    fn GdipDrawRectangleI(graphics: *mut GpGraphics, pen: *mut GpPen, x: i32, y: i32, w: i32, h: i32) -> GpStatus;
    fn GdipDrawBezier(
        graphics: *mut GpGraphics,
        pen: *mut GpPen,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> GpStatus;
    fn GdipDrawPath(graphics: *mut GpGraphics, pen: *mut GpPen, path: *mut GpPath) -> GpStatus;

    fn GdipCreatePath(fill_mode: i32, path: *mut *mut GpPath) -> GpStatus;
    fn GdipDeletePath(path: *mut GpPath) -> GpStatus;
    fn GdipAddPathArc(
        path: *mut GpPath,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        start_angle: f32,
        sweep_angle: f32,
    ) -> GpStatus;
    fn GdipClosePathFigure(path: *mut GpPath) -> GpStatus;

    fn GdipCreateFontFamilyFromName(
        name: *const u16,
        font_collection: *mut c_void,
        font_family: *mut *mut GpFontFamily,
    ) -> GpStatus;
    fn GdipDeleteFontFamily(font_family: *mut GpFontFamily) -> GpStatus;
    fn GdipCreateFont(
        font_family: *const GpFontFamily,
        em_size: f32,
        style: i32,
        unit: i32,
        font: *mut *mut GpFont,
    ) -> GpStatus;
    fn GdipDeleteFont(font: *mut GpFont) -> GpStatus;

    fn GdipStringFormatGetGenericTypographic(format: *mut *mut GpStringFormat) -> GpStatus;
    fn GdipCloneStringFormat(format: *const GpStringFormat, new_format: *mut *mut GpStringFormat) -> GpStatus;
    fn GdipDeleteStringFormat(format: *mut GpStringFormat) -> GpStatus;
    fn GdipGetStringFormatFlags(format: *const GpStringFormat, flags: *mut i32) -> GpStatus;
    fn GdipSetStringFormatFlags(format: *mut GpStringFormat, flags: i32) -> GpStatus;
    fn GdipSetStringFormatAlign(format: *mut GpStringFormat, align: i32) -> GpStatus;
    fn GdipSetStringFormatLineAlign(format: *mut GpStringFormat, align: i32) -> GpStatus;
    fn GdipSetStringFormatTrimming(format: *mut GpStringFormat, trimming: i32) -> GpStatus;

    fn GdipDrawString(
        graphics: *mut GpGraphics,
        string: *const u16,
        length: i32,
        font: *const GpFont,
        layout_rect: *const RectF,
        string_format: *const GpStringFormat,
        brush: *const GpBrush,
    ) -> GpStatus;
    fn GdipMeasureString(
        graphics: *mut GpGraphics,
        string: *const u16,
        length: i32,
        font: *const GpFont,
        layout_rect: *const RectF,
        string_format: *const GpStringFormat,
        bounding_box: *mut RectF,
        codepoints_fitted: *mut i32,
        lines_filled: *mut i32,
    ) -> GpStatus;
}

pub struct GdipGuard {
    token: usize,
}

impl GdipGuard {
    pub fn init() -> Self {
        let mut token = 0usize;
        let input = GdiplusStartupInput {
            gdiplus_version: 1,
            debug_event_callback: 0,
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        unsafe {
            GdiplusStartup(&mut token, &input, null_mut());
        }
        Self { token }
    }
}

impl Drop for GdipGuard {
    fn drop(&mut self) {
        if self.token != 0 {
            unsafe { GdiplusShutdown(self.token) };
        }
    }
}

pub fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub struct Bitmap {
    pub raw: *mut GpBitmap,
}

impl Bitmap {
    pub fn new(w: i32, h: i32, format: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut raw = null_mut();
        let st = unsafe { GdipCreateBitmapFromScan0(w, h, 0, format, null_mut(), &mut raw) };
        if st == 0 && !raw.is_null() {
            Some(Self { raw })
        } else {
            None
        }
    }

    pub fn new_argb(w: i32, h: i32) -> Option<Self> {
        Self::new(w, h, PIXEL_FORMAT_32BPP_ARGB)
    }

    pub fn new_pargb(w: i32, h: i32) -> Option<Self> {
        Self::new(w, h, PIXEL_FORMAT_32BPP_PARGB)
    }

    pub fn from_file(path: &str) -> Option<Self> {
        let w = to_wide_nul(path);
        let mut raw = null_mut();
        let st = unsafe { GdipCreateBitmapFromFile(w.as_ptr(), &mut raw) };
        if st == 0 && !raw.is_null() {
            Some(Self { raw })
        } else {
            None
        }
    }

    pub fn from_hbitmap(hbm: HBITMAP) -> Option<Self> {
        let mut raw = null_mut();
        let st = unsafe { GdipCreateBitmapFromHBITMAP(hbm, null_mut(), &mut raw) };
        if st == 0 && !raw.is_null() {
            Some(Self { raw })
        } else {
            None
        }
    }

    pub fn from_gdi_dib(bmi: *const c_void, bits: *mut c_void) -> Option<Self> {
        let mut raw = null_mut();
        let st = unsafe { GdipCreateBitmapFromGdiDib(bmi, bits, &mut raw) };
        if st == 0 && !raw.is_null() {
            Some(Self { raw })
        } else {
            None
        }
    }

    pub fn width(&self) -> i32 {
        let mut w = 0u32;
        unsafe { GdipGetImageWidth(self.raw as *mut GpImage, &mut w) };
        w as i32
    }

    pub fn height(&self) -> i32 {
        let mut h = 0u32;
        unsafe { GdipGetImageHeight(self.raw as *mut GpImage, &mut h) };
        h as i32
    }

    pub fn clone_area(&self, r: RectI, format: i32) -> Option<Self> {
        let mut dst = null_mut();
        let st = unsafe { GdipCloneBitmapAreaI(r.x, r.y, r.w, r.h, format, self.raw, &mut dst) };
        if st == 0 && !dst.is_null() {
            Some(Self { raw: dst })
        } else {
            None
        }
    }

    pub fn clone_argb(&self) -> Option<Self> {
        let w = self.width();
        let h = self.height();
        let dst = Self::new_argb(w, h)?;
        if let Some(g) = Graphics::from_bitmap(&dst) {
            g.draw_image_rect(self, 0, 0, w, h);
        }
        Some(dst)
    }

    pub fn get_hbitmap(&self, background: Argb) -> HBITMAP {
        let mut hbm: HBITMAP = null_mut();
        unsafe { GdipCreateHBITMAPFromBitmap(self.raw, &mut hbm, background) };
        hbm
    }

    pub fn get_pixel(&self, x: i32, y: i32) -> Argb {
        let mut c = 0u32;
        unsafe { GdipBitmapGetPixel(self.raw, x, y, &mut c) };
        c
    }

    pub fn lock_read_argb(&self, r: RectI) -> Option<BitmapData> {
        let mut data = BitmapData {
            width: 0,
            height: 0,
            stride: 0,
            pixel_format: 0,
            scan0: null_mut(),
            reserved: 0,
        };
        let st = unsafe {
            GdipBitmapLockBits(self.raw, &r, IMAGE_LOCK_MODE_READ, PIXEL_FORMAT_32BPP_ARGB, &mut data)
        };
        if st == 0 { Some(data) } else { None }
    }

    pub fn lock_write(&self, r: RectI, format: i32) -> Option<BitmapData> {
        let mut data = BitmapData {
            width: 0,
            height: 0,
            stride: 0,
            pixel_format: 0,
            scan0: null_mut(),
            reserved: 0,
        };
        let st = unsafe {
            GdipBitmapLockBits(self.raw, &r, IMAGE_LOCK_MODE_WRITE, format, &mut data)
        };
        if st == 0 { Some(data) } else { None }
    }

    pub fn unlock(&self, data: &mut BitmapData) {
        unsafe { GdipBitmapUnlockBits(self.raw, data) };
    }

    pub fn save_png(&self, path: &str) -> bool {
        let w = to_wide_nul(path);
        let st = unsafe {
            GdipSaveImageToFile(self.raw as *mut GpImage, w.as_ptr(), &PNG_ENCODER_CLSID, null())
        };
        st == 0
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDisposeImage(self.raw as *mut GpImage) };
        }
    }
}

pub struct Graphics {
    pub raw: *mut GpGraphics,
}

impl Graphics {
    pub fn from_hdc(hdc: HDC) -> Option<Self> {
        let mut raw = null_mut();
        let st = unsafe { GdipCreateFromHDC(hdc, &mut raw) };
        if st == 0 && !raw.is_null() { Some(Self { raw }) } else { None }
    }

    pub fn from_bitmap(bmp: &Bitmap) -> Option<Self> {
        let mut raw = null_mut();
        let st = unsafe { GdipGetImageGraphicsContext(bmp.raw as *mut GpImage, &mut raw) };
        if st == 0 && !raw.is_null() { Some(Self { raw }) } else { None }
    }

    pub fn save(&self) -> u32 {
        let mut state = 0u32;
        unsafe { GdipSaveGraphics(self.raw, &mut state) };
        state
    }

    pub fn restore(&self, state: u32) {
        unsafe { GdipRestoreGraphics(self.raw, state) };
    }

    pub fn clear(&self, color: Argb) {
        unsafe { GdipGraphicsClear(self.raw, color) };
    }

    pub fn set_smoothing(&self, mode: i32) {
        unsafe { GdipSetSmoothingMode(self.raw, mode) };
    }

    pub fn set_pixel_offset(&self, mode: i32) {
        unsafe { GdipSetPixelOffsetMode(self.raw, mode) };
    }

    pub fn set_text_hint(&self, mode: i32) {
        unsafe { GdipSetTextRenderingHint(self.raw, mode) };
    }

    pub fn set_compositing(&self, mode: i32) {
        unsafe { GdipSetCompositingMode(self.raw, mode) };
    }

    pub fn set_interpolation(&self, mode: i32) {
        unsafe { GdipSetInterpolationMode(self.raw, mode) };
    }

    pub fn set_clip_rect(&self, r: RectI, combine_mode: i32) {
        unsafe { GdipSetClipRectI(self.raw, r.x, r.y, r.w, r.h, combine_mode) };
    }

    pub fn translate(&self, dx: f32, dy: f32) {
        unsafe { GdipTranslateWorldTransform(self.raw, dx, dy, MATRIX_ORDER_PREPEND) };
    }

    pub fn scale(&self, sx: f32, sy: f32) {
        unsafe { GdipScaleWorldTransform(self.raw, sx, sy, MATRIX_ORDER_PREPEND) };
    }

    pub fn draw_image_rect(&self, bmp: &Bitmap, x: i32, y: i32, w: i32, h: i32) {
        unsafe { GdipDrawImageRectI(self.raw, bmp.raw as *mut GpImage, x, y, w, h) };
    }

    pub fn draw_image_rect_rect(&self, bmp: &Bitmap, dst: RectI, src: RectI) {
        unsafe {
            GdipDrawImageRectRectI(
                self.raw,
                bmp.raw as *mut GpImage,
                dst.x, dst.y, dst.w, dst.h,
                src.x, src.y, src.w, src.h,
                UNIT_PIXEL,
                null(),
                null(),
                null(),
            );
        }
    }

    pub fn fill_rect(&self, brush: &SolidBrush, r: RectI) {
        unsafe { GdipFillRectangleI(self.raw, brush.raw as *mut GpBrush, r.x, r.y, r.w, r.h) };
    }

    pub fn fill_path(&self, brush: &SolidBrush, path: &Path) {
        unsafe { GdipFillPath(self.raw, brush.raw as *mut GpBrush, path.raw) };
    }

    pub fn draw_path(&self, pen: &Pen, path: &Path) {
        unsafe { GdipDrawPath(self.raw, pen.raw, path.raw) };
    }

    pub fn draw_rect(&self, pen: &Pen, x: i32, y: i32, w: i32, h: i32) {
        unsafe { GdipDrawRectangleI(self.raw, pen.raw, x, y, w, h) };
    }

    pub fn draw_line_i(&self, pen: &Pen, x1: i32, y1: i32, x2: i32, y2: i32) {
        unsafe { GdipDrawLineI(self.raw, pen.raw, x1, y1, x2, y2) };
    }

    pub fn draw_line_f(&self, pen: &Pen, x1: f32, y1: f32, x2: f32, y2: f32) {
        unsafe { GdipDrawLine(self.raw, pen.raw, x1, y1, x2, y2) };
    }

    pub fn draw_lines_i(&self, pen: &Pen, pts: &[PointI]) {
        if pts.len() >= 2 {
            unsafe { GdipDrawLinesI(self.raw, pen.raw, pts.as_ptr(), pts.len() as i32) };
        }
    }

    pub fn draw_lines_f(&self, pen: &Pen, pts: &[PointF]) {
        if pts.len() >= 2 {
            unsafe { GdipDrawLines(self.raw, pen.raw, pts.as_ptr(), pts.len() as i32) };
        }
    }

    pub fn draw_bezier(
        &self,
        pen: &Pen,
        x1: f32, y1: f32,
        x2: f32, y2: f32,
        x3: f32, y3: f32,
        x4: f32, y4: f32,
    ) {
        unsafe { GdipDrawBezier(self.raw, pen.raw, x1, y1, x2, y2, x3, y3, x4, y4) };
    }

    pub fn draw_string_pt(
        &self,
        s: &str,
        font: &Font,
        brush: &SolidBrush,
        x: f32,
        y: f32,
        fmt: &StringFormat,
    ) {
        let w = to_wide(s);
        let rect = RectF::new(x, y, 0.0, 0.0);
        unsafe {
            GdipDrawString(
                self.raw,
                w.as_ptr(),
                w.len() as i32,
                font.raw,
                &rect,
                fmt.raw,
                brush.raw as *const GpBrush,
            );
        }
    }

    pub fn draw_string_rect(
        &self,
        s: &str,
        font: &Font,
        brush: &SolidBrush,
        rect: RectF,
        fmt: &StringFormat,
    ) {
        let w = to_wide(s);
        unsafe {
            GdipDrawString(
                self.raw,
                w.as_ptr(),
                w.len() as i32,
                font.raw,
                &rect,
                fmt.raw,
                brush.raw as *const GpBrush,
            );
        }
    }

    pub fn measure_string(&self, s: &str, font: &Font, fmt: &StringFormat) -> SizeF {
        let w = to_wide(s);
        let layout = RectF::new(0.0, 0.0, 0.0, 0.0);
        let mut bbox = RectF::default();
        unsafe {
            GdipMeasureString(
                self.raw,
                w.as_ptr(),
                w.len() as i32,
                font.raw,
                &layout,
                fmt.raw,
                &mut bbox,
                null_mut(),
                null_mut(),
            );
        }
        SizeF { w: bbox.w, h: bbox.h }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeleteGraphics(self.raw) };
        }
    }
}

pub struct SolidBrush {
    pub raw: *mut GpSolidFill,
}

impl SolidBrush {
    pub fn new(color: Argb) -> Self {
        let mut raw = null_mut();
        unsafe { GdipCreateSolidFill(color, &mut raw) };
        Self { raw }
    }
}

impl Drop for SolidBrush {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeleteBrush(self.raw as *mut GpBrush) };
        }
    }
}

pub struct Pen {
    pub raw: *mut GpPen,
}

impl Pen {
    pub fn new(color: Argb, width: f32) -> Self {
        let mut raw = null_mut();
        unsafe { GdipCreatePen1(color, width, UNIT_WORLD, &mut raw) };
        Self { raw }
    }

    pub fn set_round_caps(&self) {
        unsafe {
            GdipSetPenStartCap(self.raw, LINE_CAP_ROUND);
            GdipSetPenEndCap(self.raw, LINE_CAP_ROUND);
            GdipSetPenLineJoin(self.raw, LINE_JOIN_ROUND);
        }
    }

    pub fn set_custom_end_cap(&self, cap: &ArrowCap) {
        unsafe { GdipSetPenCustomEndCap(self.raw, cap.raw as *mut GpCustomLineCap) };
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeletePen(self.raw) };
        }
    }
}

pub struct ArrowCap {
    pub raw: *mut GpAdjustableArrowCap,
}

impl ArrowCap {
    // Matches C# new AdjustableArrowCap(width, height, isFilled).
    // Note: GDI+ flat API takes (height, width, isFilled)!
    pub fn new(width: f32, height: f32, filled: bool) -> Self {
        let mut raw = null_mut();
        unsafe {
            GdipCreateAdjustableArrowCap(height, width, if filled { 1 } else { 0 }, &mut raw);
        }
        Self { raw }
    }
}

impl Drop for ArrowCap {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeleteCustomLineCap(self.raw as *mut GpCustomLineCap) };
        }
    }
}

pub struct Path {
    pub raw: *mut GpPath,
}

impl Path {
    pub fn round_rect(r: RectF, rad: f32) -> Self {
        let mut raw = null_mut();
        let d = rad * 2.0;
        unsafe {
            GdipCreatePath(FILL_MODE_ALTERNATE, &mut raw);
            GdipAddPathArc(raw, r.x, r.y, d, d, 180.0, 90.0);
            GdipAddPathArc(raw, r.right() - d, r.y, d, d, 270.0, 90.0);
            GdipAddPathArc(raw, r.right() - d, r.bottom() - d, d, d, 0.0, 90.0);
            GdipAddPathArc(raw, r.x, r.bottom() - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(raw);
        }
        Self { raw }
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeletePath(self.raw) };
        }
    }
}

pub struct Font {
    pub raw: *mut GpFont,
}

impl Font {
    pub fn new(family_name: &str, px_size: f32) -> Self {
        let w = to_wide_nul(family_name);
        let mut fam = null_mut();
        let mut raw = null_mut();
        unsafe {
            GdipCreateFontFamilyFromName(w.as_ptr(), null_mut(), &mut fam);
            if !fam.is_null() {
                GdipCreateFont(fam, px_size, 0, UNIT_PIXEL, &mut raw);
                GdipDeleteFontFamily(fam);
            }
        }
        Self { raw }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeleteFont(self.raw) };
        }
    }
}

pub struct StringFormat {
    pub raw: *mut GpStringFormat,
}

impl StringFormat {
    pub fn generic_typographic() -> Self {
        let mut raw = null_mut();
        unsafe { GdipStringFormatGetGenericTypographic(&mut raw) };
        Self { raw }
    }

    pub fn clone_fmt(&self) -> Self {
        let mut raw = null_mut();
        unsafe { GdipCloneStringFormat(self.raw, &mut raw) };
        Self { raw }
    }

    pub fn set_no_wrap(&self) {
        let mut flags = 0i32;
        unsafe {
            GdipGetStringFormatFlags(self.raw, &mut flags);
            GdipSetStringFormatFlags(self.raw, flags | STRING_FORMAT_FLAG_NO_WRAP);
        }
    }

    pub fn set_ellipsis_char(&self) {
        unsafe { GdipSetStringFormatTrimming(self.raw, STRING_TRIMMING_ELLIPSIS_CHARACTER) };
    }

    pub fn set_center(&self) {
        unsafe {
            GdipSetStringFormatAlign(self.raw, STRING_ALIGNMENT_CENTER);
            GdipSetStringFormatLineAlign(self.raw, STRING_ALIGNMENT_CENTER);
        }
    }
}

impl Drop for StringFormat {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { GdipDeleteStringFormat(self.raw) };
        }
    }
}
