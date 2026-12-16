use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceCategory {
    Mouse,
    Keyboard,
    Network,
    Media,
    Controller,
    Other,
}

impl DeviceCategory {
    pub fn classify(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower.contains("mouse") || lower.contains("pointing") || lower.contains("trackpad") {
            Self::Mouse
        } else if lower.contains("keyboard") {
            Self::Keyboard
        } else if lower.contains("ethernet")
            || lower.contains("wi-fi")
            || lower.contains("wifi")
            || lower.contains("wireless")
            || lower.contains("gbe")
            || lower.contains("nic")
            || lower.contains("network")
            || lower.contains("lan")
            || lower.contains("realtek")
            || lower.contains("intel(r) i2")
        {
            Self::Network
        } else if lower.contains("consumer control")
            || lower.contains("media")
            || lower.contains("audio")
        {
            Self::Media
        } else if lower.contains("controller")
            || lower.contains("gamepad")
            || lower.contains("joystick")
            || lower.contains("multi-axis")
        {
            Self::Controller
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone)]
pub struct WakeDevice {
    /// Exact name returned by `powercfg /devicequery` (used for enable/disable).
    pub name: String,
    /// Display name without trailing ` (001)` suffix.
    pub base_name: String,
    /// Optional trailing instance number like `001`.
    pub instance_tag: Option<String>,
    pub category: DeviceCategory,
    pub is_armed: bool,
    pub is_busy: bool,
    pub is_last_wake_culprit: bool,
    pub last_active: Option<Instant>,
    pub matched_hardware: Option<String>,
}

impl WakeDevice {
    pub fn new(name: String, is_armed: bool) -> Self {
        let (base_name, instance_tag) = split_instance_suffix(&name);
        let category = DeviceCategory::classify(&name);
        Self {
            name,
            base_name,
            instance_tag,
            category,
            is_armed,
            is_busy: false,
            is_last_wake_culprit: false,
            last_active: None,
            matched_hardware: None,
        }
    }

    pub fn to_dto(&self, now: Instant) -> WakeDeviceDto {
        let active_ms_ago = self.last_active.and_then(|t| {
            let elapsed = now.saturating_duration_since(t);
            if elapsed < Duration::from_secs(8) {
                Some(elapsed.as_millis() as u64)
            } else {
                None
            }
        });

        WakeDeviceDto {
            name: self.name.clone(),
            base_name: self.base_name.clone(),
            instance_tag: self.instance_tag.clone(),
            category: self.category,
            is_armed: self.is_armed,
            is_busy: self.is_busy,
            is_last_wake_culprit: self.is_last_wake_culprit,
            active_ms_ago,
            matched_hardware: self.matched_hardware.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeDeviceDto {
    pub name: String,
    pub base_name: String,
    pub instance_tag: Option<String>,
    pub category: DeviceCategory,
    pub is_armed: bool,
    pub is_busy: bool,
    pub is_last_wake_culprit: bool,
    pub active_ms_ago: Option<u64>,
    pub matched_hardware: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastWakeSource {
    pub source_type: String,
    pub friendly_name: String,
    pub description: String,
    pub manufacturer: String,
    pub owner: String,
}

impl LastWakeSource {
    pub fn display_name(&self) -> String {
        if !self.friendly_name.is_empty() {
            self.friendly_name.clone()
        } else if !self.description.is_empty() {
            self.description.clone()
        } else if !self.owner.is_empty() {
            self.owner.clone()
        } else if !self.source_type.is_empty() {
            self.source_type.clone()
        } else {
            "Unknown wake source".to_string()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastWakeInfo {
    pub raw_output: String,
    pub sources: Vec<LastWakeSource>,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct InputDeviceActivity {
    pub device_handle: isize,
    pub raw_device_name: String,
    pub instance_id: String,
    pub friendly_name: String,
    pub bus_reported_name: String,
    pub parent_name: String,
    pub device_type: String,
    pub vid_pid: String,
    pub last_event: String,
    pub event_count: u64,
    pub last_seen: Instant,
    pub last_seen_clock: String,
}

impl InputDeviceActivity {
    pub fn headline(&self) -> &str {
        if !self.bus_reported_name.is_empty()
            && !self.bus_reported_name.eq_ignore_ascii_case(&self.friendly_name)
        {
            &self.bus_reported_name
        } else {
            &self.friendly_name
        }
    }

    pub fn hardware_badge(&self) -> String {
        let mut parts = Vec::new();
        if !self.bus_reported_name.is_empty() {
            parts.push(self.bus_reported_name.as_str());
        } else if !self.parent_name.is_empty() && self.parent_name != "Direct / System" {
            parts.push(self.parent_name.as_str());
        }
        if !self.vid_pid.is_empty() {
            parts.push(self.vid_pid.as_str());
        }
        parts.join(" • ")
    }

    pub fn to_dto(&self, wake_devices: &[WakeDevice], now: Instant) -> InputDeviceDto {
        let matched_wake_names: Vec<String> = wake_devices
            .iter()
            .filter(|w| input_matches_wake(self, w))
            .map(|w| w.name.clone())
            .collect();

        let matched_armed_names: Vec<String> = wake_devices
            .iter()
            .filter(|w| w.is_armed && input_matches_wake(self, w))
            .map(|w| w.name.clone())
            .collect();

        InputDeviceDto {
            handle: self.device_handle.to_string(),
            headline: self.headline().to_string(),
            friendly_name: self.friendly_name.clone(),
            bus_reported_name: self.bus_reported_name.clone(),
            parent_name: self.parent_name.clone(),
            device_type: self.device_type.clone(),
            vid_pid: self.vid_pid.clone(),
            instance_id: self.instance_id.clone(),
            raw_device_name: self.raw_device_name.clone(),
            last_event: self.last_event.clone(),
            event_count: self.event_count,
            last_seen_clock: self.last_seen_clock.clone(),
            age_ms: now.saturating_duration_since(self.last_seen).as_millis() as u64,
            matched_wake_names,
            matched_armed_names,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDeviceDto {
    pub handle: String,
    pub headline: String,
    pub friendly_name: String,
    pub bus_reported_name: String,
    pub parent_name: String,
    pub device_type: String,
    pub vid_pid: String,
    pub instance_id: String,
    pub raw_device_name: String,
    pub last_event: String,
    pub event_count: u64,
    pub last_seen_clock: String,
    pub age_ms: u64,
    pub matched_wake_names: Vec<String>,
    pub matched_armed_names: Vec<String>,
}

/// Splits `"HID-compliant mouse (002)"` into `("HID-compliant mouse", Some("002"))`.
pub fn split_instance_suffix(name: &str) -> (String, Option<String>) {
    if let Some(open) = name.rfind(" (") {
        if name.ends_with(')') {
            let inside = &name[open + 2..name.len() - 1];
            if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
                return (name[..open].to_string(), Some(inside.to_string()));
            }
        }
    }
    (name.to_string(), None)
}

/// Checks if a `powercfg` wake device name matches an input device's friendly or parent name.
pub fn names_match(wake_name: &str, device_name: &str) -> bool {
    let wake = wake_name.trim();
    let dev = device_name.trim();
    if wake.is_empty() || dev.is_empty() {
        return false;
    }

    if wake.eq_ignore_ascii_case(dev) {
        return true;
    }

    if wake.len() > dev.len() + 2 {
        let prefix = &wake[..dev.len()];
        let rest = &wake[dev.len()..];
        if prefix.eq_ignore_ascii_case(dev) && rest.starts_with(" (") {
            return true;
        }
    }

    false
}

pub fn input_matches_wake(input: &InputDeviceActivity, wake: &WakeDevice) -> bool {
    names_match(&wake.name, &input.friendly_name)
        || (!input.parent_name.is_empty() && names_match(&wake.name, &input.parent_name))
        || (!input.bus_reported_name.is_empty() && names_match(&wake.name, &input.bus_reported_name))
}

pub fn format_local_clock() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:02}:{:02}:{:02}.{}",
        st.wHour,
        st.wMinute,
        st.wSecond,
        st.wMilliseconds / 100
    )
}
