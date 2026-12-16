use tao::window::Icon;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
};

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_MAINWINDOW: i32 = 2; // Windows 11 Mica

const ICON_64_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

/// Detects whether Windows apps are currently configured to use Dark Mode.
pub fn is_system_dark_mode() -> bool {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut size,
        )
    };

    if status == ERROR_SUCCESS {
        data == 0
    } else {
        true
    }
}

/// Applies native Windows 11 DWM immersive dark/light titlebar and Mica backdrop.
pub fn apply_window_backdrop(hwnd: isize, is_dark: bool) {
    if hwnd == 0 {
        return;
    }

    let hwnd = hwnd as HWND;
    let dark_val: i32 = if is_dark { 1 } else { 0 };
    let mica_val: i32 = DWMSBT_MAINWINDOW;

    // COLORREF is 0x00BBGGRR: match the top surface of our Mica canvas seamlessly
    let caption_color: u32 = if is_dark {
        0x0024_1E1B // #1B1E24
    } else {
        0x00F9_F5F2 // #F2F5F9
    };

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &mica_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Loads the embedded 64x64 anti-aliased RGBA icon for titlebar, Alt+Tab, and taskbar.
pub fn build_app_icon() -> Option<Icon> {
    Icon::from_rgba(ICON_64_RGBA.to_vec(), 64, 64).ok()
}
