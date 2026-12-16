use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::models::{LastWakeInfo, LastWakeSource, WakeDevice};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_administrator() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);

        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn restart_as_administrator() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };

    let verb = to_wide("runas");
    let file = to_wide_os(exe.as_os_str());

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    (result as isize) > 32
}

pub fn get_wake_devices() -> Result<Vec<WakeDevice>, String> {
    let armed_out = run_powercfg(&["/devicequery", "wake_armed"])?;
    let programmable_out = run_powercfg(&["/devicequery", "wake_programmable"])?;

    let armed_names = parse_device_list(&armed_out.stdout);
    let programmable_names = parse_device_list(&programmable_out.stdout);

    let armed_set: HashSet<String> = armed_names
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();

    let mut seen: HashSet<String> = HashSet::new();
    let mut devices: Vec<WakeDevice> = Vec::new();

    for name in armed_names.into_iter().chain(programmable_names) {
        let key = name.to_ascii_lowercase();
        if seen.insert(key.clone()) {
            let is_armed = armed_set.contains(&key);
            devices.push(WakeDevice::new(name, is_armed));
        }
    }

    devices.sort_by(|a, b| {
        b.is_armed
            .cmp(&a.is_armed)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    Ok(devices)
}

pub fn get_last_wake() -> LastWakeInfo {
    match run_powercfg(&["/lastwake"]) {
        Ok(out) => {
            let raw = if out.stdout.trim().is_empty() {
                out.stderr.trim().to_string()
            } else {
                out.stdout.trim().to_string()
            };
            parse_last_wake(&raw)
        }
        Err(e) => LastWakeInfo {
            raw_output: e.clone(),
            sources: Vec::new(),
            summary: format!("Could not query last wake: {e}"),
        },
    }
}

pub fn set_wake_enabled(device_name: &str, enable: bool) -> Result<(), String> {
    let flag = if enable {
        "/deviceenablewake"
    } else {
        "/devicedisablewake"
    };
    let out = run_powercfg(&[flag, device_name])?;
    if out.exit_code == 0 {
        Ok(())
    } else {
        let msg = if out.stderr.trim().is_empty() {
            out.stdout.trim().to_string()
        } else {
            out.stderr.trim().to_string()
        };
        Err(if msg.is_empty() {
            format!("powercfg exited with code {}", out.exit_code)
        } else {
            msg
        })
    }
}

struct CmdOutput {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

fn run_powercfg(args: &[&str]) -> Result<CmdOutput, String> {
    let output = Command::new("powercfg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to run powercfg.exe: {e}"))?;

    Ok(CmdOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn parse_device_list(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case("NONE"))
        .map(ToString::to_string)
        .collect()
}

fn parse_last_wake(raw: &str) -> LastWakeInfo {
    let mut sources: Vec<LastWakeSource> = Vec::new();
    let mut current: Option<LastWakeSource> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.starts_with("Wake Source [") {
            if let Some(src) = current.take() {
                sources.push(src);
            }
            current = Some(LastWakeSource::default());
            continue;
        }

        if let Some(ref mut src) = current {
            if let Some(val) = strip_prefix_ci(line, "Type:") {
                src.source_type = val.to_string();
            } else if let Some(val) = strip_prefix_ci(line, "Friendly Name:") {
                src.friendly_name = val.to_string();
            } else if let Some(val) = strip_prefix_ci(line, "Description:") {
                src.description = val.to_string();
            } else if let Some(val) = strip_prefix_ci(line, "Manufacturer:") {
                src.manufacturer = val.to_string();
            } else if let Some(val) = strip_prefix_ci(line, "Owner:") {
                src.owner = val.to_string();
            } else if !line.is_empty()
                && !line.contains(':')
                && src.friendly_name.is_empty()
                && src.description.is_empty()
            {
                src.description = line.to_string();
            }
        }
    }

    if let Some(src) = current {
        sources.push(src);
    }

    let summary = if sources.is_empty() {
        "No hardware wake source reported (power button, lid, or fresh boot).".to_string()
    } else {
        let names: Vec<String> = sources.iter().map(|s| s.display_name()).collect();
        format!("Last woken by: {}", names.join(", "))
    };

    LastWakeInfo {
        raw_output: raw.to_string(),
        sources,
        summary,
    }
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    if line.len() >= prefix.len() && line[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(line[prefix.len()..].trim())
    } else {
        None
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn to_wide_os(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}
