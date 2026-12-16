use std::collections::HashMap;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tao::event_loop::EventLoopProxy;

use crate::device_resolver;
use crate::models::{
    InputDeviceActivity, InputDeviceDto, LastWakeInfo, WakeDevice, WakeDeviceDto,
    format_local_clock, input_matches_wake, names_match,
};
use crate::powercfg;
use crate::raw_input::RawInputController;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug)]
pub enum UserEvent {
    IpcMessage(String),
    FlushRawInput,
    DevicesLoaded(Result<Vec<WakeDevice>, String>),
    LastWakeLoaded(LastWakeInfo),
    BatchWakeApplied {
        enable: bool,
        total: usize,
        succeeded: usize,
        errors: Vec<String>,
        devices: Result<Vec<WakeDevice>, String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum FrontendCommand {
    Ready,
    Refresh,
    SetWake {
        names: Vec<String>,
        enable: bool,
        reason: String,
    },
    ToggleRadar {
        listening: bool,
    },
    ClearRadar,
    Elevate,
    SetThemeMode {
        mode: ThemeMode,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    pub is_admin: bool,
    pub is_loading: bool,
    pub is_listening: bool,
    pub theme_mode: ThemeMode,
    pub effective_theme: &'static str,
    pub devices: Vec<WakeDeviceDto>,
    pub inputs: Vec<InputDeviceDto>,
    pub last_wake: Option<LastWakeInfo>,
    pub status_message: String,
    pub status_is_error: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarUpdatePayload {
    pub is_listening: bool,
    pub inputs: Vec<InputDeviceDto>,
    pub pulsed_devices: Vec<PulsedDeviceDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PulsedDeviceDto {
    pub name: String,
    pub matched_hardware: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastPayload {
    pub message: String,
    pub kind: &'static str,
}

pub struct AppController {
    pub is_admin: bool,
    pub is_loading: bool,
    pub system_is_dark: bool,
    pub theme_mode: ThemeMode,

    pub wake_devices: Vec<WakeDevice>,
    pub last_wake: Option<LastWakeInfo>,

    pub input_devices: Vec<InputDeviceActivity>,
    input_index_by_handle: HashMap<isize, usize>,
    pub raw_input: RawInputController,

    pub status_message: String,
    pub status_is_error: bool,

    proxy: EventLoopProxy<UserEvent>,
}

impl AppController {
    pub fn new(proxy: EventLoopProxy<UserEvent>, system_is_dark: bool) -> Self {
        let is_admin = powercfg::is_administrator();
        let notify_proxy = proxy.clone();
        let raw_input = RawInputController::spawn(
            Arc::new(move || {
                let _ = notify_proxy.send_event(UserEvent::FlushRawInput);
            }),
            true,
        );

        let mut ctrl = Self {
            is_admin,
            is_loading: true,
            system_is_dark,
            theme_mode: ThemeMode::System,
            wake_devices: Vec::new(),
            last_wake: None,
            input_devices: Vec::new(),
            input_index_by_handle: HashMap::new(),
            raw_input,
            status_message: "Scanning Windows wake-capable devices...".to_string(),
            status_is_error: false,
            proxy,
        };

        ctrl.spawn_refresh_all();
        ctrl
    }

    pub fn effective_is_dark(&self) -> bool {
        match self.theme_mode {
            ThemeMode::System => self.system_is_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    pub fn effective_theme_str(&self) -> &'static str {
        if self.effective_is_dark() {
            "dark"
        } else {
            "light"
        }
    }

    pub fn spawn_refresh_all(&mut self) {
        self.is_loading = true;
        let tx1 = self.proxy.clone();
        thread::spawn(move || {
            let res = powercfg::get_wake_devices();
            let _ = tx1.send_event(UserEvent::DevicesLoaded(res));
        });

        let tx2 = self.proxy.clone();
        thread::spawn(move || {
            let info = powercfg::get_last_wake();
            let _ = tx2.send_event(UserEvent::LastWakeLoaded(info));
        });
    }

    pub fn start_wake_change(&mut self, names: Vec<String>, enable: bool) {
        if names.is_empty() {
            return;
        }

        for d in &mut self.wake_devices {
            if names.iter().any(|n| n.eq_ignore_ascii_case(&d.name)) {
                d.is_busy = true;
            }
        }

        self.is_loading = true;
        let verb = if enable { "Enabling" } else { "Disabling" };
        self.status_message = if names.len() == 1 {
            format!("{verb} wake for {}...", names[0])
        } else {
            format!("{verb} wake for {} devices...", names.len())
        };
        self.status_is_error = false;

        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let total = names.len();
            let mut succeeded = 0usize;
            let mut errors = Vec::new();

            for name in &names {
                match powercfg::set_wake_enabled(name, enable) {
                    Ok(()) => succeeded += 1,
                    Err(e) => errors.push(format!("{name}: {e}")),
                }
            }

            let refreshed = powercfg::get_wake_devices();
            let _ = proxy.send_event(UserEvent::BatchWakeApplied {
                enable,
                total,
                succeeded,
                errors,
                devices: refreshed,
            });
        });
    }

    pub fn on_devices_loaded(&mut self, res: Result<Vec<WakeDevice>, String>) {
        self.is_loading = false;
        match res {
            Ok(devices) => {
                self.merge_refreshed_devices(devices);
                let armed = self.wake_devices.iter().filter(|d| d.is_armed).count();
                self.status_message = format!(
                    "Loaded {} wake-capable devices ({armed} armed).",
                    self.wake_devices.len()
                );
                self.status_is_error = false;
            }
            Err(e) => {
                self.status_message = format!("Failed to query powercfg: {e}");
                self.status_is_error = true;
            }
        }
    }

    pub fn on_last_wake_loaded(&mut self, info: LastWakeInfo) {
        self.last_wake = Some(info);
        self.tag_last_wake_culprits();
    }

    pub fn on_batch_applied(
        &mut self,
        enable: bool,
        total: usize,
        succeeded: usize,
        errors: Vec<String>,
        devices: Result<Vec<WakeDevice>, String>,
    ) -> ToastPayload {
        self.is_loading = false;
        if let Ok(list) = devices {
            self.merge_refreshed_devices(list);
        } else {
            for d in &mut self.wake_devices {
                d.is_busy = false;
            }
        }

        let past = if enable { "Enabled" } else { "Disabled" };
        if errors.is_empty() {
            let msg = format!("{past} wake permission for {succeeded} device(s).");
            self.status_message = msg.clone();
            self.status_is_error = false;
            ToastPayload {
                message: msg,
                kind: "success",
            }
        } else {
            let msg = format!(
                "{past} {succeeded}/{total} device(s). {}",
                errors.join(" • ")
            );
            self.status_message = msg.clone();
            self.status_is_error = true;
            ToastPayload {
                message: msg,
                kind: "error",
            }
        }
    }

    pub fn flush_raw_inputs(&mut self) -> Option<RadarUpdatePayload> {
        let events = self.raw_input.drain_events();
        let is_listening = self.raw_input.is_listening();

        if events.is_empty() {
            return Some(RadarUpdatePayload {
                is_listening,
                inputs: self.build_input_dtos(Instant::now()),
                pulsed_devices: Vec::new(),
            });
        }

        struct Batch {
            raw_name: String,
            device_type: &'static str,
            last_event: String,
            count: u64,
            last_seen: Instant,
        }

        let mut batches: HashMap<isize, Batch> = HashMap::new();
        for ev in events {
            batches
                .entry(ev.device_handle)
                .and_modify(|b| {
                    b.last_event = ev.event_description.clone();
                    b.count += 1;
                    b.last_seen = ev.timestamp;
                })
                .or_insert_with(|| Batch {
                    raw_name: ev.raw_device_name,
                    device_type: ev.device_type,
                    last_event: ev.event_description,
                    count: 1,
                    last_seen: ev.timestamp,
                });
        }

        let clock = format_local_clock();
        let mut most_recent_handle: Option<(isize, Instant)> = None;
        let mut pulsed_map: HashMap<String, Option<String>> = HashMap::new();

        for (handle, batch) in batches {
            let idx = if let Some(&existing) = self.input_index_by_handle.get(&handle) {
                existing
            } else {
                let resolved = device_resolver::resolve_from_raw_name(&batch.raw_name);
                let activity = InputDeviceActivity {
                    device_handle: handle,
                    raw_device_name: batch.raw_name,
                    instance_id: resolved.instance_id,
                    friendly_name: resolved.friendly_name,
                    bus_reported_name: resolved.bus_reported_name,
                    parent_name: resolved.parent_name,
                    device_type: batch.device_type.to_string(),
                    vid_pid: resolved.vid_pid,
                    last_event: String::new(),
                    event_count: 0,
                    last_seen: batch.last_seen,
                    last_seen_clock: clock.clone(),
                };
                self.input_devices.push(activity);
                let new_idx = self.input_devices.len() - 1;
                self.input_index_by_handle.insert(handle, new_idx);
                new_idx
            };

            let activity = &mut self.input_devices[idx];
            activity.last_event = batch.last_event;
            activity.event_count += batch.count;
            activity.last_seen = batch.last_seen;
            activity.last_seen_clock = clock.clone();

            let hw_badge = activity.hardware_badge();

            for wake in &mut self.wake_devices {
                if input_matches_wake(activity, wake) {
                    wake.last_active = Some(batch.last_seen);
                    if !hw_badge.is_empty() && wake.matched_hardware.is_none() {
                        wake.matched_hardware = Some(hw_badge.clone());
                    }
                    pulsed_map.insert(wake.name.clone(), wake.matched_hardware.clone());
                }
            }

            if most_recent_handle.is_none_or(|(_, t)| batch.last_seen > t) {
                most_recent_handle = Some((handle, batch.last_seen));
            }
        }

        if let Some((top_handle, _)) = most_recent_handle {
            if let Some(&idx) = self.input_index_by_handle.get(&top_handle) {
                if idx > 0 {
                    let item = self.input_devices.remove(idx);
                    self.input_devices.insert(0, item);
                    self.rebuild_input_index();
                }
            }
        }

        let now = Instant::now();
        let pulsed_devices = pulsed_map
            .into_iter()
            .map(|(name, matched_hardware)| PulsedDeviceDto {
                name,
                matched_hardware,
            })
            .collect();

        Some(RadarUpdatePayload {
            is_listening,
            inputs: self.build_input_dtos(now),
            pulsed_devices,
        })
    }

    pub fn clear_radar(&mut self) {
        self.input_devices.clear();
        self.input_index_by_handle.clear();
        for w in &mut self.wake_devices {
            w.last_active = None;
        }
        self.status_message = "Cleared live input radar.".to_string();
        self.status_is_error = false;
    }

    pub fn snapshot(&self) -> AppStatePayload {
        let now = Instant::now();
        AppStatePayload {
            is_admin: self.is_admin,
            is_loading: self.is_loading,
            is_listening: self.raw_input.is_listening(),
            theme_mode: self.theme_mode,
            effective_theme: self.effective_theme_str(),
            devices: self.wake_devices.iter().map(|d| d.to_dto(now)).collect(),
            inputs: self.build_input_dtos(now),
            last_wake: self.last_wake.clone(),
            status_message: self.status_message.clone(),
            status_is_error: self.status_is_error,
        }
    }

    pub fn apply_window_theme(&self, hwnd: isize) {
        theme::apply_window_backdrop(hwnd, self.effective_is_dark());
    }

    fn build_input_dtos(&self, now: Instant) -> Vec<InputDeviceDto> {
        self.input_devices
            .iter()
            .map(|i| i.to_dto(&self.wake_devices, now))
            .collect()
    }

    fn merge_refreshed_devices(&mut self, mut fresh: Vec<WakeDevice>) {
        let mut prev_meta: HashMap<String, (Option<Instant>, Option<String>)> = HashMap::new();
        for old in &self.wake_devices {
            prev_meta.insert(
                old.name.to_ascii_lowercase(),
                (old.last_active, old.matched_hardware.clone()),
            );
        }

        for d in &mut fresh {
            if let Some((last_active, hw)) = prev_meta.get(&d.name.to_ascii_lowercase()) {
                d.last_active = *last_active;
                d.matched_hardware = hw.clone();
            }
        }

        self.wake_devices = fresh;
        self.tag_last_wake_culprits();
    }

    fn tag_last_wake_culprits(&mut self) {
        for d in &mut self.wake_devices {
            d.is_last_wake_culprit = false;
        }

        let Some(ref info) = self.last_wake else {
            return;
        };

        for src in &info.sources {
            for d in &mut self.wake_devices {
                if (!src.friendly_name.is_empty() && names_match(&d.name, &src.friendly_name))
                    || (!src.description.is_empty() && names_match(&d.name, &src.description))
                {
                    d.is_last_wake_culprit = true;
                }
            }
        }

        self.wake_devices.sort_by(|a, b| {
            b.is_last_wake_culprit
                .cmp(&a.is_last_wake_culprit)
                .then_with(|| b.is_armed.cmp(&a.is_armed))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
    }

    fn rebuild_input_index(&mut self) {
        self.input_index_by_handle.clear();
        for (i, item) in self.input_devices.iter().enumerate() {
            self.input_index_by_handle.insert(item.device_handle, i);
        }
    }
}
