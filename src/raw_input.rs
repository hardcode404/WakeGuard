use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyNameTextW, MAPVK_VK_TO_VSC, MapVirtualKeyW,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RAWKEYBOARD, RAWMOUSE, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_DEVICENAME,
    RIM_TYPEHID, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    PostMessageW, RegisterClassW, TranslateMessage, WM_APP, WM_INPUT, WM_QUIT, WNDCLASSW,
};

const WM_START_LISTEN: u32 = WM_APP + 1;
const WM_STOP_LISTEN: u32 = WM_APP + 2;

const RI_MOUSE_LEFT_BUTTON_DOWN: u16 = 0x0001;
const RI_MOUSE_RIGHT_BUTTON_DOWN: u16 = 0x0004;
const RI_MOUSE_MIDDLE_BUTTON_DOWN: u16 = 0x0010;
const RI_MOUSE_WHEEL: u16 = 0x0400;

#[derive(Debug, Clone)]
pub struct RawInputEvent {
    pub device_handle: isize,
    pub raw_device_name: String,
    pub device_type: &'static str,
    pub event_description: String,
    pub timestamp: Instant,
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct SharedListenerState {
    tx: Sender<RawInputEvent>,
    on_batch_ready: WakeCallback,
    is_listening: AtomicBool,
    last_notify: std::sync::Mutex<Instant>,
    name_cache: std::sync::Mutex<HashMap<isize, String>>,
}

static LISTENER_STATE: OnceLock<Arc<SharedListenerState>> = OnceLock::new();

pub struct RawInputController {
    hwnd: isize,
    rx: Receiver<RawInputEvent>,
    is_listening: Arc<AtomicBool>,
}

impl RawInputController {
    pub fn spawn(on_batch_ready: WakeCallback, start_immediately: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let (hwnd_tx, hwnd_rx) = mpsc::channel::<isize>();

        let is_listening = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(SharedListenerState {
            tx,
            on_batch_ready,
            is_listening: AtomicBool::new(false),
            last_notify: std::sync::Mutex::new(Instant::now() - std::time::Duration::from_secs(1)),
            name_cache: std::sync::Mutex::new(HashMap::new()),
        });
        let _ = LISTENER_STATE.set(shared);

        let is_listening_thread = Arc::clone(&is_listening);
        thread::spawn(move || {
            run_message_loop(hwnd_tx, is_listening_thread, start_immediately);
        });

        let hwnd = hwnd_rx.recv().unwrap_or(0);
        Self {
            hwnd,
            rx,
            is_listening,
        }
    }

    pub fn is_listening(&self) -> bool {
        self.is_listening.load(Ordering::Relaxed)
    }

    pub fn start(&self) {
        if self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_START_LISTEN, 0, 0);
            }
        }
    }

    pub fn stop(&self) {
        if self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_STOP_LISTEN, 0, 0);
            }
        }
    }

    pub fn drain_events(&self) -> Vec<RawInputEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

impl Drop for RawInputController {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_STOP_LISTEN, 0, 0);
                PostMessageW(self.hwnd as HWND, WM_QUIT, 0, 0);
            }
        }
    }
}

fn run_message_loop(
    hwnd_tx: Sender<isize>,
    is_listening: Arc<AtomicBool>,
    start_immediately: bool,
) {
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "WakeGuardRawInputHiddenWnd\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );

        let _ = hwnd_tx.send(hwnd as isize);
        if hwnd.is_null() {
            return;
        }

        if start_immediately && register_devices(hwnd) {
            is_listening.store(true, Ordering::Relaxed);
            if let Some(st) = LISTENER_STATE.get() {
                st.is_listening.store(true, Ordering::Relaxed);
                (st.on_batch_ready)();
            }
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_START_LISTEN {
                if !is_listening.load(Ordering::Relaxed) && register_devices(hwnd) {
                    is_listening.store(true, Ordering::Relaxed);
                    if let Some(st) = LISTENER_STATE.get() {
                        st.is_listening.store(true, Ordering::Relaxed);
                        (st.on_batch_ready)();
                    }
                }
                continue;
            }
            if msg.message == WM_STOP_LISTEN {
                if is_listening.load(Ordering::Relaxed) {
                    unregister_devices();
                    is_listening.store(false, Ordering::Relaxed);
                    if let Some(st) = LISTENER_STATE.get() {
                        st.is_listening.store(false, Ordering::Relaxed);
                        (st.on_batch_ready)();
                    }
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if is_listening.load(Ordering::Relaxed) {
            unregister_devices();
            is_listening.store(false, Ordering::Relaxed);
        }
    }
}

unsafe fn register_devices(hwnd: HWND) -> bool {
    let core = [
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02, // Mouse
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06, // Keyboard
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
    ];

    let ok = unsafe {
        RegisterRawInputDevices(
            core.as_ptr(),
            core.len() as u32,
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        ) != 0
    };

    if !ok {
        return false;
    }

    let extra = [
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x04, // Joystick
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x05, // Gamepad
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x0C,
            usUsage: 0x01, // Consumer Control
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
    ];

    unsafe {
        RegisterRawInputDevices(
            extra.as_ptr(),
            extra.len() as u32,
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        );
    }

    true
}

unsafe fn unregister_devices() {
    let remove = [
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x04,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x05,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        },
        RAWINPUTDEVICE {
            usUsagePage: 0x0C,
            usUsage: 0x01,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        },
    ];

    unsafe {
        RegisterRawInputDevices(
            remove.as_ptr(),
            remove.len() as u32,
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        );
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        if let Some(state) = LISTENER_STATE.get() {
            if state.is_listening.load(Ordering::Relaxed) {
                unsafe {
                    process_raw_input(lparam as HRAWINPUT, state);
                }
            }
        }
        return 0;
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe fn process_raw_input(hraw: HRAWINPUT, state: &SharedListenerState) {
    let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let mut size: u32 = 0;

    if unsafe { GetRawInputData(hraw, RID_INPUT, std::ptr::null_mut(), &mut size, header_size) }
        != 0
        || size == 0
    {
        return;
    }

    let mut buf = vec![0u8; size as usize];
    if unsafe {
        GetRawInputData(
            hraw,
            RID_INPUT,
            buf.as_mut_ptr() as *mut _,
            &mut size,
            header_size,
        )
    } != size
    {
        return;
    }

    if (size as usize) < std::mem::size_of::<RAWINPUTHEADER>() {
        return;
    }

    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
    let hdevice = raw.header.hDevice;
    if hdevice.is_null() {
        return;
    }

    let (device_type, event_description) = match raw.header.dwType {
        RIM_TYPEMOUSE => {
            let mouse = unsafe { raw.data.mouse };
            ("Mouse", describe_mouse(&mouse))
        }
        RIM_TYPEKEYBOARD => {
            let kbd = unsafe { raw.data.keyboard };
            ("Keyboard", describe_keyboard(&kbd))
        }
        RIM_TYPEHID | _ => ("HID", "HID Input Report".to_string()),
    };

    let handle_key = hdevice as isize;
    let raw_device_name = get_cached_device_name(state, hdevice, handle_key);
    let now = Instant::now();

    let _ = state.tx.send(RawInputEvent {
        device_handle: handle_key,
        raw_device_name,
        device_type,
        event_description,
        timestamp: now,
    });

    if let Ok(mut last) = state.last_notify.try_lock() {
        if now.saturating_duration_since(*last).as_millis() >= 65 {
            *last = now;
            (state.on_batch_ready)();
        }
    }
}

fn get_cached_device_name(
    state: &SharedListenerState,
    hdevice: windows_sys::Win32::Foundation::HANDLE,
    handle_key: isize,
) -> String {
    if let Ok(cache) = state.name_cache.lock() {
        if let Some(name) = cache.get(&handle_key) {
            return name.clone();
        }
    }

    let name = unsafe { query_device_name(hdevice) };
    if let Ok(mut cache) = state.name_cache.lock() {
        cache.insert(handle_key, name.clone());
    }
    name
}

unsafe fn query_device_name(hdevice: windows_sys::Win32::Foundation::HANDLE) -> String {
    let mut char_count: u32 = 0;
    unsafe {
        GetRawInputDeviceInfoW(hdevice, RIDI_DEVICENAME, std::ptr::null_mut(), &mut char_count);
    }
    if char_count == 0 {
        return String::new();
    }

    let mut buf = vec![0u16; char_count as usize];
    let res = unsafe {
        GetRawInputDeviceInfoW(
            hdevice,
            RIDI_DEVICENAME,
            buf.as_mut_ptr() as *mut _,
            &mut char_count,
        )
    };
    if res == u32::MAX {
        return String::new();
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn describe_mouse(mouse: &RAWMOUSE) -> String {
    let flags = unsafe { mouse.Anonymous.Anonymous.usButtonFlags };
    if (flags & RI_MOUSE_LEFT_BUTTON_DOWN) != 0 {
        return "Left Click".to_string();
    }
    if (flags & RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 {
        return "Right Click".to_string();
    }
    if (flags & RI_MOUSE_MIDDLE_BUTTON_DOWN) != 0 {
        return "Middle Click".to_string();
    }
    if (flags & RI_MOUSE_WHEEL) != 0 {
        return "Scroll Wheel".to_string();
    }
    if mouse.lLastX != 0 || mouse.lLastY != 0 {
        return format!("Move (dx:{}, dy:{})", mouse.lLastX, mouse.lLastY);
    }
    "Mouse Event".to_string()
}

fn describe_keyboard(kbd: &RAWKEYBOARD) -> String {
    let is_up = (kbd.Flags & 0x01) != 0;
    let key_name = virtual_key_name(kbd.VKey);
    format!("Key {}: {key_name}", if is_up { "Up" } else { "Down" })
}

fn virtual_key_name(vk: u16) -> String {
    unsafe {
        let scancode = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC);
        if scancode != 0 {
            let mut buf = [0u16; 64];
            let len = GetKeyNameTextW((scancode << 16) as i32, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                return String::from_utf16_lossy(&buf[..len as usize]);
            }
        }
    }
    format!("VK 0x{vk:02X}")
}
