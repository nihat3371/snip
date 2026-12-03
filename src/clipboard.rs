use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null_mut};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_BITFIELDS, BI_RGB, HBITMAP};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

use crate::gdip::{to_wide_nul, Bitmap, RectI};

const CF_TEXT: u32 = 1;
const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_DIBV5: u32 = 17;

pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn open_retry() -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn alloc_unicode(text: &str) -> HGLOBAL {
    let w = to_wide_nul(text);
    let bytes = w.len() * 2;
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            return null_mut();
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            GlobalFree(hmem);
            return null_mut();
        }
        copy_nonoverlapping(w.as_ptr(), dst, w.len());
        GlobalUnlock(hmem);
        hmem
    }
}

fn alloc_dib(bmp: &Bitmap) -> HGLOBAL {
    let w = bmp.width();
    let h = bmp.height();
    if w <= 0 || h <= 0 {
        return null_mut();
    }
    let Some(mut data) = bmp.lock_read_argb(RectI::new(0, 0, w, h)) else {
        return null_mut();
    };
    let row_bytes = (w as usize) * 4;
    let img_bytes = row_bytes * (h as usize);
    let total = size_of::<BITMAPINFOHEADER>() + img_bytes;

    let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, total) };
    if hmem.is_null() {
        bmp.unlock(&mut data);
        return null_mut();
    }
    let dst = unsafe { GlobalLock(hmem) as *mut u8 };
    if dst.is_null() {
        unsafe { GlobalFree(hmem) };
        bmp.unlock(&mut data);
        return null_mut();
    }

    let hdr = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: h, // positive = bottom-up DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: img_bytes as u32,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    unsafe {
        copy_nonoverlapping(&hdr as *const _ as *const u8, dst, size_of::<BITMAPINFOHEADER>());
        let pixels = dst.add(size_of::<BITMAPINFOHEADER>());
        let stride = data.stride as isize;
        for y in 0..(h as usize) {
            let src_y = (h as usize - 1 - y) as isize;
            let src_row = data.scan0.offset(src_y * stride);
            let dst_row = pixels.add(y * row_bytes);
            copy_nonoverlapping(src_row, dst_row, row_bytes);
        }
        GlobalUnlock(hmem);
    }

    bmp.unlock(&mut data);
    hmem
}

pub fn set_text(text: &str) -> bool {
    let hmem = alloc_unicode(text);
    if hmem.is_null() {
        return false;
    }
    if !open_retry() {
        unsafe { GlobalFree(hmem) };
        return false;
    }
    let ok = unsafe {
        EmptyClipboard();
        let res = SetClipboardData(CF_UNICODETEXT, hmem as HANDLE);
        CloseClipboard();
        if res.is_null() {
            GlobalFree(hmem);
            false
        } else {
            true
        }
    };
    ok
}

pub fn set_image(bmp: &Bitmap) -> bool {
    let hmem = alloc_dib(bmp);
    if hmem.is_null() {
        return false;
    }
    if !open_retry() {
        unsafe { GlobalFree(hmem) };
        return false;
    }
    let ok = unsafe {
        EmptyClipboard();
        let res = SetClipboardData(CF_DIB, hmem as HANDLE);
        CloseClipboard();
        if res.is_null() {
            GlobalFree(hmem);
            false
        } else {
            true
        }
    };
    ok
}

pub fn set_text_and_image(text: &str, bmp: &Bitmap) -> bool {
    let htxt = alloc_unicode(text);
    let hdib = alloc_dib(bmp);
    if htxt.is_null() || hdib.is_null() {
        unsafe {
            if !htxt.is_null() { GlobalFree(htxt); }
            if !hdib.is_null() { GlobalFree(hdib); }
        }
        return false;
    }
    if !open_retry() {
        unsafe {
            GlobalFree(htxt);
            GlobalFree(hdib);
        }
        return false;
    }
    unsafe {
        EmptyClipboard();
        let r1 = SetClipboardData(CF_UNICODETEXT, htxt as HANDLE);
        let r2 = SetClipboardData(CF_DIB, hdib as HANDLE);
        CloseClipboard();
        if r1.is_null() { GlobalFree(htxt); }
        if r2.is_null() { GlobalFree(hdib); }
        !r1.is_null() && !r2.is_null()
    }
}

pub fn contains_text() -> bool {
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 || IsClipboardFormatAvailable(CF_TEXT) != 0
    }
}

pub fn contains_image() -> bool {
    unsafe {
        IsClipboardFormatAvailable(CF_DIB) != 0
            || IsClipboardFormatAvailable(CF_DIBV5) != 0
            || IsClipboardFormatAvailable(CF_BITMAP) != 0
    }
}

pub fn get_text() -> Option<String> {
    if !contains_text() || !open_retry() {
        return None;
    }
    let result = unsafe {
        let h = GetClipboardData(CF_UNICODETEXT) as HGLOBAL;
        if h.is_null() {
            None
        } else {
            let size = GlobalSize(h);
            let ptr = GlobalLock(h) as *const u16;
            if ptr.is_null() || size < 2 {
                if !ptr.is_null() { GlobalUnlock(h); }
                None
            } else {
                let max_units = size / 2;
                let slice = std::slice::from_raw_parts(ptr, max_units);
                let len = slice.iter().position(|&c| c == 0).unwrap_or(max_units);
                let s = String::from_utf16_lossy(&slice[..len]);
                GlobalUnlock(h);
                Some(s)
            }
        }
    };
    unsafe { CloseClipboard() };
    result
}

pub fn get_image() -> Option<Bitmap> {
    if !contains_image() || !open_retry() {
        return None;
    }
    let result = unsafe {
        let mut out: Option<Bitmap> = None;
        let h_dib = GetClipboardData(CF_DIB) as HGLOBAL;
        if !h_dib.is_null() {
            let size = GlobalSize(h_dib);
            let ptr = GlobalLock(h_dib) as *const u8;
            if !ptr.is_null() && size >= size_of::<BITMAPINFOHEADER>() {
                let hdr = *(ptr as *const BITMAPINFOHEADER);
                let hdr_size = hdr.biSize as usize;
                let palette_bytes = if hdr.biBitCount <= 8 {
                    let colors = if hdr.biClrUsed != 0 {
                        hdr.biClrUsed as usize
                    } else {
                        1usize << hdr.biBitCount
                    };
                    colors * 4
                } else if hdr.biCompression == BI_BITFIELDS && hdr_size == 40 {
                    12
                } else if hdr.biClrUsed != 0 {
                    (hdr.biClrUsed as usize) * 4
                } else {
                    0
                };
                if hdr_size >= 40 && hdr_size + palette_bytes < size {
                    let bits = ptr.add(hdr_size + palette_bytes) as *mut c_void;
                    if let Some(tmp) = Bitmap::from_gdi_dib(ptr as *const c_void, bits) {
                        out = tmp.clone_argb();
                    }
                }
            }
            if !ptr.is_null() {
                GlobalUnlock(h_dib);
            }
        }
        if out.is_none() {
            let h_bmp = GetClipboardData(CF_BITMAP) as HBITMAP;
            if !h_bmp.is_null() {
                if let Some(tmp) = Bitmap::from_hbitmap(h_bmp) {
                    out = tmp.clone_argb();
                }
            }
        }
        out
    };
    unsafe { CloseClipboard() };
    result
}
