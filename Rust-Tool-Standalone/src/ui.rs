//! Small, dependency-free colored-output helpers.
//!
//! Windows terminals only render ANSI escape codes once "Virtual Terminal
//! Processing" is turned on for the console handle (this is off by default
//! for classic `cmd.exe`, but ships enabled on modern Windows 10/11 when we
//! ask for it). `enable_ansi_support()` turns it on at startup; if it fails
//! (very old Windows, or output redirected to a file) we silently fall back
//! to colorless text instead of printing garbled escape codes.

use std::sync::OnceLock;

static COLOR_ENABLED: OnceLock<bool> = OnceLock::new();

/// Call once at process startup, before any other output.
pub fn init() {
    let _ = COLOR_ENABLED.get_or_init(|| {
        if std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        #[cfg(windows)]
        {
            enable_windows_ansi()
        }
        #[cfg(not(windows))]
        {
            true
        }
    });
}

fn color_on() -> bool {
    *COLOR_ENABLED.get_or_init(|| !std::env::var_os("NO_COLOR").is_some())
}

fn paint(code: &str, msg: &str) -> String {
    if color_on() {
        format!("\u{1b}[{code}m{msg}\u{1b}[0m")
    } else {
        msg.to_string()
    }
}

pub fn ok(msg: &str) -> String {
    paint("1;32", msg) // bold green
}
pub fn warn(msg: &str) -> String {
    paint("1;33", msg) // bold yellow
}
pub fn err(msg: &str) -> String {
    paint("1;31", msg) // bold red
}
pub fn info(msg: &str) -> String {
    paint("1;36", msg) // bold cyan
}
pub fn header(msg: &str) -> String {
    paint("1;35", msg) // bold magenta
}
pub fn brand(msg: &str) -> String {
    paint("1;95", msg) // bright bold magenta
}
pub fn accent(msg: &str) -> String {
    paint("1;96", msg) // bright bold cyan
}
pub fn section(msg: &str) -> String {
    paint("1;33", msg) // bold yellow
}
pub fn num(msg: &str) -> String {
    paint("1;36", msg) // bold cyan
}
pub fn muted(msg: &str) -> String {
    paint("90", msg) // dark gray
}
pub fn bold(msg: &str) -> String {
    paint("1;97", msg) // bold bright white
}
pub fn dim(msg: &str) -> String {
    paint("2", msg) // dim/gray
}

/// Sets the Windows console / Windows Terminal tab title.
pub fn set_console_title(title: &str) {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleTitleW(lpConsoleTitle: *const u16) -> i32;
        }
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = SetConsoleTitleW(wide.as_ptr());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
    }
}

/// `[OK] message` in green.
pub fn say_ok(msg: &str) {
    println!("{} {}", ok("[OK]"), msg);
}
/// `[WARN] message` in yellow, on stderr so it's visible even when stdout is
/// captured/redirected, but still readable inline with normal output.
pub fn say_warn(msg: &str) {
    println!("{} {}", warn("[WARN]"), msg);
}
/// `[ERROR] message` in red.
pub fn say_err(msg: &str) {
    eprintln!("{} {}", err("[ERROR]"), msg);
}
/// `[INFO] message` in cyan.
pub fn say_info(msg: &str) {
    println!("{} {}", info("[INFO]"), msg);
}
/// A bold section header, e.g. `===== SUMMARY =====`.
pub fn say_header(msg: &str) {
    println!("{}", header(msg));
}

#[cfg(windows)]
fn enable_windows_ansi() -> bool {
    // Minimal raw FFI, no extra crate: ask kernel32 for the stdout handle
    // and flip ENABLE_VIRTUAL_TERMINAL_PROCESSING (0x0004) on in its mode.
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(nStdHandle: i32) -> *mut core::ffi::c_void;
        fn GetConsoleMode(hConsoleHandle: *mut core::ffi::c_void, lpMode: *mut u32) -> i32;
        fn SetConsoleMode(hConsoleHandle: *mut core::ffi::c_void, dwMode: u32) -> i32;
    }
    const STD_OUTPUT_HANDLE: i32 = -11;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() {
            return false;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}
