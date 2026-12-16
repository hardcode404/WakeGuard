use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPROP_TYPE_STRING, DEVPROPTYPE,
};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW,
};

#[derive(Debug, Clone, Default)]
pub struct ResolvedDevice {
    pub instance_id: String,
    pub friendly_name: String,
    pub bus_reported_name: String,
    pub parent_name: String,
    pub vid_pid: String,
}

pub fn resolve_from_raw_name(raw_name: &str) -> ResolvedDevice {
    let instance_id = extract_instance_id(raw_name);
    let vid_pid = extract_vid_pid(raw_name);

    if instance_id.is_empty() {
        return ResolvedDevice {
            instance_id: String::new(),
            friendly_name: raw_name.to_string(),
            bus_reported_name: String::new(),
            parent_name: "Direct / System".to_string(),
            vid_pid,
        };
    }

    let friendly_name =
        read_device_description(&instance_id).unwrap_or_else(|| instance_id.clone());
    let (parent_name, bus_reported_name) = resolve_parent_and_bus_name(&instance_id);

    ResolvedDevice {
        instance_id,
        friendly_name,
        bus_reported_name,
        parent_name: if parent_name.is_empty() {
            "Direct / System".to_string()
        } else {
            parent_name
        },
        vid_pid,
    }
}

fn extract_instance_id(raw_name: &str) -> String {
    let mut trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        trimmed = rest;
    } else if let Some(rest) = trimmed.strip_prefix(r"\\.\") {
        trimmed = rest;
    }

    if let Some(idx) = trimmed.rfind("#{") {
        if idx > 0 {
            trimmed = &trimmed[..idx];
        }
    }

    trimmed.replace('#', "\\")
}

fn extract_vid_pid(raw_name: &str) -> String {
    let upper = raw_name.to_ascii_uppercase();
    if let Some(vid_pos) = upper.find("VID_") {
        let after_vid = &upper[vid_pos + 4..];
        if after_vid.len() >= 13 && after_vid[4..].starts_with("&PID_") {
            let vid = &after_vid[..4];
            let pid = &after_vid[9..13];
            if vid.chars().all(|c| c.is_ascii_hexdigit())
                && pid.chars().all(|c| c.is_ascii_hexdigit())
            {
                return format!("VID:{vid} PID:{pid}");
            }
        }
    }
    String::new()
}

fn read_device_description(instance_id: &str) -> Option<String> {
    let subkey = format!(r"SYSTEM\CurrentControlSet\Enum\{instance_id}");
    let subkey_w = to_wide(&subkey);

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return None;
        }

        let result = read_reg_sz(hkey, "FriendlyName")
            .or_else(|| read_reg_sz(hkey, "DeviceDesc"))
            .map(|s| clean_inf_string(&s));

        RegCloseKey(hkey);
        result.filter(|s| !s.is_empty())
    }
}

unsafe fn read_reg_sz(hkey: HKEY, value_name: &str) -> Option<String> {
    let name_w = to_wide(value_name);
    let mut byte_len: u32 = 0;

    let status = unsafe {
        RegGetValueW(
            hkey,
            std::ptr::null(),
            name_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS || byte_len < 2 {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            hkey,
            std::ptr::null(),
            name_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }

    Some(from_wide_nul(&buf))
}

fn resolve_parent_and_bus_name(instance_id: &str) -> (String, String) {
    let id_w = to_wide(instance_id);
    unsafe {
        let mut dev_inst: u32 = 0;
        if CM_Locate_DevNodeW(&mut dev_inst, id_w.as_ptr() as *mut _, CM_LOCATE_DEVNODE_NORMAL)
            != CR_SUCCESS
        {
            return (String::new(), String::new());
        }

        let mut bus_name = read_bus_reported_desc(dev_inst).unwrap_or_default();

        let mut parent_inst: u32 = 0;
        if CM_Get_Parent(&mut parent_inst, dev_inst, 0) != CR_SUCCESS {
            return (String::new(), bus_name);
        }

        if bus_name.is_empty() {
            if let Some(pb) = read_bus_reported_desc(parent_inst) {
                bus_name = pb;
            }
        }

        let parent_id = match get_device_id(parent_inst) {
            Some(id) if !id.is_empty() => id,
            _ => return (String::new(), bus_name),
        };

        let parent_desc = read_device_description(&parent_id);

        let mut gp_inst: u32 = 0;
        if CM_Get_Parent(&mut gp_inst, parent_inst, 0) == CR_SUCCESS {
            if bus_name.is_empty() {
                if let Some(gb) = read_bus_reported_desc(gp_inst) {
                    if !is_generic_hub(&gb) {
                        bus_name = gb;
                    }
                }
            }

            if let Some(ref pd) = parent_desc {
                if pd.eq_ignore_ascii_case("USB Input Device") {
                    if let Some(gp_id) = get_device_id(gp_inst) {
                        if let Some(gp_desc) = read_device_description(&gp_id) {
                            if !is_generic_hub(&gp_desc) {
                                return (format!("{pd} ({gp_desc})"), bus_name);
                            }
                        }
                    }
                }
            }
        }

        (parent_desc.unwrap_or(parent_id), bus_name)
    }
}

unsafe fn get_device_id(dev_inst: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    if unsafe { CM_Get_Device_IDW(dev_inst, buf.as_mut_ptr(), buf.len() as u32, 0) } == CR_SUCCESS {
        Some(from_wide_nul(&buf))
    } else {
        None
    }
}

unsafe fn read_bus_reported_desc(dev_inst: u32) -> Option<String> {
    let mut prop_type: DEVPROPTYPE = 0;
    let mut byte_len: u32 = 0;

    unsafe {
        CM_Get_DevNode_PropertyW(
            dev_inst,
            &DEVPKEY_Device_BusReportedDeviceDesc,
            &mut prop_type,
            std::ptr::null_mut(),
            &mut byte_len,
            0,
        );
    }

    if byte_len < 2 || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            dev_inst,
            &DEVPKEY_Device_BusReportedDeviceDesc,
            &mut prop_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
            0,
        )
    };
    if cr != CR_SUCCESS {
        return None;
    }

    let s = from_wide_nul(&buf).trim().to_string();
    if s.is_empty() || is_generic_hub(&s) {
        None
    } else {
        Some(s)
    }
}

fn is_generic_hub(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("root hub")
        || lower.contains("generic usb hub")
        || lower.contains("usb composite device")
}

fn clean_inf_string(value: &str) -> String {
    match value.rfind(';') {
        Some(semi) if semi + 1 < value.len() => value[semi + 1..].trim().to_string(),
        _ => value.trim().to_string(),
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_nul(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}
