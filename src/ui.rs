use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
use windows_sys::Win32::System::Console::{
    AttachConsole, GetConsoleMode, GetStdHandle, WriteConsoleW, ATTACH_PARENT_PROCESS,
    STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileType, WriteFile, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_TYPE_CHAR, FILE_TYPE_UNKNOWN, OPEN_EXISTING,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;

use crate::gdip::{
    rgb, to_wide, to_wide_nul, Argb, Bitmap, Font, Graphics, Path, RectF, SizeF, SolidBrush,
    StringFormat, INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC, PIXEL_OFFSET_MODE_HIGH_QUALITY,
    SMOOTHING_MODE_ANTI_ALIAS, TEXT_RENDERING_HINT_ANTI_ALIAS_GRID_FIT,
};

pub const ACCENT: Argb = rgb(124, 140, 255);
pub const PILL: Argb = rgb(22, 23, 27);
pub const TEXT: Argb = rgb(242, 243, 245);
pub const MUTED: Argb = rgb(154, 156, 165);
pub const EDGE: Argb = rgb(48, 50, 58);

const SETTINGS_KEY: &str = "Software\\Snip";

struct UiGfx {
    measure_bmp: Option<Bitmap>,
    measure_gfx: Option<Graphics>,
    typo: Option<StringFormat>,
}

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static LANG: Cell<Option<&'static str>> = const { Cell::new(None) };
    static FORCED: Cell<Option<&'static str>> = const { Cell::new(None) };
    static CONSOLE_READY: Cell<bool> = const { Cell::new(false) };
    static UI_GFX: RefCell<UiGfx> = const {
        RefCell::new(UiGfx {
            measure_bmp: None,
            measure_gfx: None,
            typo: None,
        })
    };
}

pub fn init_scale() {
    let dpi = unsafe {
        let hdc = GetDC(null_mut());
        let d = if !hdc.is_null() {
            let v = GetDeviceCaps(hdc, LOGPIXELSX as i32);
            ReleaseDC(null_mut(), hdc);
            v
        } else {
            96
        };
        d
    };
    let s = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
    SCALE.with(|v| v.set(s));
    UI_GFX.with(|u| {
        let mut st = u.borrow_mut();
        let bmp = Bitmap::new_argb(1, 1);
        let gfx = bmp.as_ref().and_then(Graphics::from_bitmap);
        st.measure_bmp = bmp;
        st.measure_gfx = gfx;
        st.typo = Some(StringFormat::generic_typographic());
    });
}

pub fn shutdown() {
    UI_GFX.with(|u| {
        let mut st = u.borrow_mut();
        st.measure_gfx = None;
        st.measure_bmp = None;
        st.typo = None;
    });
}

pub fn set_forced(lang: &'static str) {
    FORCED.with(|v| v.set(Some(lang)));
}

pub fn lang() -> &'static str {
    if let Some(l) = LANG.with(|v| v.get()) {
        return l;
    }
    let val = read_reg_string(SETTINGS_KEY, "Lang");
    let l = match val.as_deref().map(str::trim) {
        Some("tr") => "tr",
        _ => "en",
    };
    LANG.with(|v| v.set(Some(l)));
    l
}

pub fn set_lang(value: &str) {
    let l = if value.trim() == "tr" { "tr" } else { "en" };
    LANG.with(|v| v.set(Some(l)));
    write_reg_string(SETTINGS_KEY, "Lang", l);
}

pub fn is_tr() -> bool {
    FORCED.with(|v| v.get()).unwrap_or_else(lang) == "tr"
}

pub fn t<'a>(en: &'a str, tr_text: &'a str) -> &'a str {
    if is_tr() { tr_text } else { en }
}

pub fn px(v: f32) -> i32 {
    let s = SCALE.with(|sc| sc.get());
    ((v * s) as f64).round_ties_even() as i32
}

pub fn font(size: f32) -> Font {
    Font::new("Segoe UI", px(size) as f32)
}

pub fn font_semibold(size: f32) -> Font {
    Font::new("Segoe UI Semibold", px(size) as f32)
}

pub fn with_typo<R>(f: impl FnOnce(&StringFormat) -> R) -> R {
    UI_GFX.with(|u| {
        let st = u.borrow();
        let fmt = st.typo.as_ref().expect("Ui::init_scale must be called first");
        f(fmt)
    })
}

pub fn clone_typo() -> StringFormat {
    with_typo(|fmt| fmt.clone_fmt())
}

pub fn measure(s: &str, f: &Font) -> SizeF {
    UI_GFX.with(|u| {
        let st = u.borrow();
        let g = st.measure_gfx.as_ref().expect("Ui::init_scale must be called first");
        let fmt = st.typo.as_ref().expect("Ui::init_scale must be called first");
        g.measure_string(s, f, fmt)
    })
}

pub fn smooth(g: &Graphics) {
    g.set_smoothing(SMOOTHING_MODE_ANTI_ALIAS);
    g.set_pixel_offset(PIXEL_OFFSET_MODE_HIGH_QUALITY);
    g.set_text_hint(TEXT_RENDERING_HINT_ANTI_ALIAS_GRID_FIT);
}

pub fn fill_round(g: &Graphics, r: RectF, rad: f32, fill: Argb) {
    let path = Path::round_rect(r, rad);
    let brush = SolidBrush::new(fill);
    g.fill_path(&brush, &path);
}

pub fn fit(img: &Bitmap, w: i32, h: i32) -> Option<Bitmap> {
    let iw = img.width();
    let ih = img.height();
    if iw <= 0 || ih <= 0 {
        return None;
    }
    let k = 1.0f32.min((w as f32 / iw as f32).min(h as f32 / ih as f32));
    let bw = ((iw as f32 * k) as i32).max(1);
    let bh = ((ih as f32 * k) as i32).max(1);
    let b = Bitmap::new_pargb(bw, bh)?;
    if let Some(g) = Graphics::from_bitmap(&b) {
        g.set_interpolation(INTERPOLATION_MODE_HIGH_QUALITY_BICUBIC);
        g.set_pixel_offset(PIXEL_OFFSET_MODE_HIGH_QUALITY);
        g.draw_image_rect(img, 0, 0, bw, bh);
    }
    Some(b)
}

pub fn one_line(s: &str, max: usize) -> String {
    let joined: String = s
        .split(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.chars().count() > max {
        let mut out: String = joined.chars().take(max).collect();
        out.push('…');
        out
    } else {
        joined
    }
}

pub fn read_reg_string(subkey: &str, value_name: &str) -> Option<String> {
    unsafe {
        let sub_w = to_wide_nul(subkey);
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let val_w = to_wide_nul(value_name);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        let st = RegQueryValueExW(hkey, val_w.as_ptr(), null_mut(), &mut kind, null_mut(), &mut bytes);
        if st != ERROR_SUCCESS || bytes == 0 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let st = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut bytes,
        );
        RegCloseKey(hkey);
        if st != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

pub fn write_reg_string(subkey: &str, value_name: &str, value: &str) {
    unsafe {
        let sub_w = to_wide_nul(subkey);
        let mut hkey: HKEY = null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            null_mut(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            null(),
            &mut hkey,
            null_mut(),
        ) != ERROR_SUCCESS
        {
            return;
        }
        let val_w = to_wide_nul(value_name);
        let data_w = to_wide_nul(value);
        RegSetValueExW(
            hkey,
            val_w.as_ptr(),
            0,
            REG_SZ,
            data_w.as_ptr() as *const u8,
            (data_w.len() * 2) as u32,
        );
        RegCloseKey(hkey);
    }
}

pub fn writeln_stdout(line: &str) {
    let mut full = String::with_capacity(line.len() + 2);
    full.push_str(line);
    full.push_str("\r\n");

    unsafe {
        let mut h = GetStdHandle(STD_OUTPUT_HANDLE);
        let valid = !h.is_null() && h != INVALID_HANDLE_VALUE && GetFileType(h) != FILE_TYPE_UNKNOWN;
        if !valid {
            let need_attach = CONSOLE_READY.with(|c| {
                if !c.get() {
                    c.set(true);
                    true
                } else {
                    false
                }
            });
            if need_attach {
                AttachConsole(ATTACH_PARENT_PROCESS);
            }
            h = GetStdHandle(STD_OUTPUT_HANDLE);
            if h.is_null() || h == INVALID_HANDLE_VALUE || GetFileType(h) == FILE_TYPE_UNKNOWN {
                let conout = to_wide_nul("CONOUT$");
                let ch = CreateFileW(
                    conout.as_ptr(),
                    FILE_GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                );
                if ch != INVALID_HANDLE_VALUE && !ch.is_null() {
                    let w = to_wide(&full);
                    let mut written = 0u32;
                    WriteConsoleW(ch, w.as_ptr() as *const _, w.len() as u32, &mut written, null());
                    windows_sys::Win32::Foundation::CloseHandle(ch);
                }
                return;
            }
        }

        let mut mode = 0u32;
        if GetFileType(h) == FILE_TYPE_CHAR && GetConsoleMode(h, &mut mode) != 0 {
            let w = to_wide(&full);
            let mut written = 0u32;
            WriteConsoleW(h, w.as_ptr() as *const _, w.len() as u32, &mut written, null());
        } else {
            let bytes = full.as_bytes();
            let mut written = 0u32;
            WriteFile(h, bytes.as_ptr(), bytes.len() as u32, &mut written, null_mut());
        }
    }
}
