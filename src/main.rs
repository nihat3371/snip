#![windows_subsystem = "windows"]

mod clipboard;
mod editor;
mod gdip;
mod history;
mod host;
mod overlay;
mod selftest;
mod shot;
mod toast;
mod ui;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;

fn enable_dpi_awareness() {
    unsafe {
        let user32 = gdip::to_wide_nul("user32.dll");
        let hmod = GetModuleHandleW(user32.as_ptr());
        if !hmod.is_null() {
            let name = b"SetProcessDpiAwarenessContext\0";
            if let Some(f) = GetProcAddress(hmod, name.as_ptr()) {
                let func: unsafe extern "system" fn(DPI_AWARENESS_CONTEXT) -> i32 =
                    std::mem::transmute(f);
                if func(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 {
                    return;
                }
            }
        }
        SetProcessDPIAware();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--en") {
        ui::set_forced("en");
    }
    if let Some(li) = args.iter().position(|a| a == "--lang") {
        if let Some(val) = args.get(li + 1) {
            ui::set_lang(val);
        }
    }

    enable_dpi_awareness();
    let _gdip = gdip::GdipGuard::init();
    ui::init_scale();

    let code = if args.first().map(String::as_str) == Some("--test") {
        selftest::run()
    } else if args.len() > 1 && args[0] == "--shot" {
        let backdrop = args
            .get(2)
            .filter(|a| !a.starts_with("--"))
            .map(String::as_str);
        let drawer = args.iter().any(|a| a == "--drawer");
        let markup = args.iter().any(|a| a == "--markup");
        shot::run(&args[1], backdrop, drawer, markup);
        0
    } else {
        host::run()
    };

    history::clear();
    ui::shutdown();
    drop(_gdip);
    if code != 0 {
        std::process::exit(code);
    }
}
