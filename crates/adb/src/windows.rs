//! Read-only Windows PnP diagnostics. A broken interface is never an ADB endpoint.
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*, Foundation::ERROR_NO_MORE_ITEMS,
};

struct DeviceSet(HDEVINFO);
impl Drop for DeviceSet {
    fn drop(&mut self) {
        // SAFETY: this handle is owned by DeviceSet after a successful open.
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

pub fn driver_issues() -> io::Result<Vec<String>> {
    // SAFETY: the USB enumerator is a static UTF-16 string. Exclude ROOT entries. All output buffers below are stack
    // allocations with explicit byte lengths, valid until each call returns.
    unsafe {
        let raw = SetupDiGetClassDevsW(
            null(),
            windows_sys::w!("USB"),
            null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if raw == -1 {
            return Err(io::Error::last_os_error());
        }
        let set = DeviceSet(raw);
        let mut issues = Vec::new();
        for index in 0..u32::MAX {
            let mut info = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(set.0, index, &mut info) == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) {
                    break;
                }
                return Err(error);
            }
            let (mut flags, mut code) = (0, 0);
            if CM_Get_DevNode_Status(&mut flags, &mut code, info.DevInst, 0) != CR_SUCCESS
                || flags & DN_HAS_PROBLEM == 0
            {
                continue;
            }
            let mut name = [0u16; 512];
            if SetupDiGetDeviceRegistryPropertyW(
                set.0,
                &info,
                SPDRP_DEVICEDESC,
                null_mut(),
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
                null_mut(),
            ) == 0
            {
                continue;
            }
            let label = String::from_utf16_lossy(
                &name[..name.iter().position(|v| *v == 0).unwrap_or(name.len())],
            );
            let lower = label.to_ascii_lowercase();
            if lower.contains("adb") || lower.contains("android") {
                let reason = match code {
                    10 => "接口无法启动",
                    28 => "驱动尚未安装",
                    43 => "设备报告故障",
                    _ => "设备状态异常",
                };
                issues.push(format!("{label} · Code {code} · {reason}。请检查数据线、USB 端口及厂商驱动，然后重新检测。"));
            }
        }
        Ok(issues)
    }
}
