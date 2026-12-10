//! The Windows backend: DDC/CI through dxva2 for external monitors, WMI for the
//! built-in laptop panel. Friendly names come from the display configuration
//! (EDID). Must stay on the worker thread that created it.

use super::{Backend, Kind, MonitorInfo};
use crate::win::ComGuard;
use std::time::Duration;
use windows::core::{w, BOOL, BSTR, HRESULT, PCWSTR};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitor, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, QueryDisplayConfig, SetMonitorBrightness, SetVCPFeature,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, PHYSICAL_MONITOR,
    QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS, HANDLE, LPARAM, LUID, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_INFINITE,
};

/// VESA MCCS "Luminance".
const VCP_BRIGHTNESS: u8 = 0x10;
/// DDC/CI fails now and then; a few quick retries make it dependable.
const TRIES: u32 = 3;
const RETRY_PAUSE: Duration = Duration::from_millis(40);

/// A monitor from the display configuration.
pub(super) struct Target {
    /// `\\.\DISPLAY1`, to match the monitor handle.
    gdi_name: String,
    name: String,
    /// Stable device path of the monitor.
    pub(super) path: String,
    pub(super) internal: bool,
    /// Adapter and target id, to address it with `DisplayConfig*DeviceInfo`.
    pub(super) adapter: LUID,
    pub(super) target_id: u32,
}

struct Ddc {
    id: String,
    handle: HANDLE,
    /// `GetMonitorBrightness` works; otherwise raw VCP 0x10 does.
    high_level: bool,
}

pub struct Windows {
    ddc: Vec<Ddc>,
    wmi: Option<IWbemServices>,
    /// Last: COM objects must be released before COM is shut down.
    _com: ComGuard,
}

impl Windows {
    pub fn new() -> Self {
        let com = ComGuard::new();
        let wmi = connect_wmi()
            .map_err(|e| log::warn!("brightness: WMI unavailable: {e}"))
            .ok();
        Self {
            _com: com,
            ddc: Vec::new(),
            wmi,
        }
    }

    fn release(&mut self) {
        for m in self.ddc.drain(..) {
            // SAFETY: handles came from GetPhysicalMonitorsFromHMONITOR.
            unsafe {
                let _ = DestroyPhysicalMonitor(m.handle);
            }
        }
    }

    fn external(&mut self, targets: &[Target]) -> Vec<MonitorInfo> {
        let mut out = Vec::new();
        for hmonitor in monitor_handles() {
            let Some(device) = gdi_name(hmonitor) else {
                continue;
            };
            let target = targets.iter().find(|t| t.gdi_name == device);
            // The laptop panel is driven over WMI.
            if target.is_some_and(|t| t.internal) {
                continue;
            }
            for (i, (handle, description)) in physical_monitors(hmonitor).into_iter().enumerate() {
                let name = target
                    .map(|t| t.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or(description);
                let key = target.map_or(device.as_str(), |t| &t.path);
                let id = format!("ddc:{key}#{i}");
                let reading = read_ddc(handle);
                let (min, value, max, high_level) = reading.unwrap_or((0, 0, 100, false));
                out.push(MonitorInfo {
                    id: id.clone(),
                    name,
                    kind: Kind::External,
                    value,
                    min,
                    max,
                    supported: reading.is_some(),
                });
                self.ddc.push(Ddc {
                    id,
                    handle,
                    high_level,
                });
            }
        }
        out
    }

    fn internal(&self, targets: &[Target]) -> Vec<MonitorInfo> {
        // The EDID name of a laptop panel is only a model code.
        let name = "Built-in display";
        let found = self
            .wmi
            .as_ref()
            .and_then(|s| {
                wmi_levels(s)
                    .map_err(|e| log::warn!("brightness WMI: {e}"))
                    .ok()
            })
            .unwrap_or_default();
        let any_internal = targets.iter().any(|t| t.internal);
        let mut out: Vec<_> = found
            .iter()
            .enumerate()
            .map(|(i, (instance, value))| MonitorInfo {
                id: format!("wmi:{instance}"),
                name: if found.len() > 1 {
                    format!("{name} {}", i + 1)
                } else {
                    name.to_owned()
                },
                kind: Kind::Internal,
                value: *value,
                min: 0,
                max: 100,
                supported: true,
            })
            .collect();
        if out.is_empty() && any_internal {
            out.push(MonitorInfo {
                id: "wmi:none".into(),
                name: name.to_owned(),
                kind: Kind::Internal,
                value: 0,
                min: 0,
                max: 100,
                supported: false,
            });
        }
        out
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.release();
    }
}

impl Backend for Windows {
    fn enumerate(&mut self) -> Vec<MonitorInfo> {
        self.release();
        let targets = display_targets();
        let mut monitors = self.internal(&targets);
        monitors.extend(self.external(&targets));
        monitors
    }

    fn write(&mut self, id: &str, value: u32) -> Result<(), String> {
        if let Some(instance) = id.strip_prefix("wmi:") {
            let services = self.wmi.as_ref().ok_or("WMI is not available")?;
            return wmi_set(services, instance, value).map_err(|e| e.to_string());
        }
        let m = self
            .ddc
            .iter()
            .find(|m| m.id == id)
            .ok_or("Monitor is gone")?;
        retry(|| {
            // SAFETY: a live physical monitor handle.
            let ok = unsafe {
                if m.high_level {
                    SetMonitorBrightness(m.handle, value)
                } else {
                    SetVCPFeature(m.handle, VCP_BRIGHTNESS, value)
                }
            };
            ok != 0
        })
        .then_some(())
        .ok_or_else(|| "The monitor did not accept the change (DDC/CI)".to_owned())
    }

    fn read(&mut self, id: &str) -> Option<u32> {
        if let Some(instance) = id.strip_prefix("wmi:") {
            let found = wmi_levels(self.wmi.as_ref()?).ok()?;
            return found.into_iter().find(|(i, _)| i == instance).map(|f| f.1);
        }
        let m = self.ddc.iter().find(|m| m.id == id)?;
        read_ddc(m.handle).map(|(_, value, _, _)| value)
    }
}

fn retry(mut attempt: impl FnMut() -> bool) -> bool {
    for i in 0..TRIES {
        if attempt() {
            return true;
        }
        if i + 1 < TRIES {
            std::thread::sleep(RETRY_PAUSE);
        }
    }
    false
}

/// `(min, current, max, high_level)`, or `None` if the monitor has no DDC/CI
/// brightness.
fn read_ddc(handle: HANDLE) -> Option<(u32, u32, u32, bool)> {
    let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
    // SAFETY: a live physical monitor handle and valid out pointers.
    let high = retry(|| unsafe { GetMonitorBrightness(handle, &mut min, &mut cur, &mut max) != 0 });
    if high && max > min {
        return Some((min, cur, max, true));
    }
    let (mut cur, mut max) = (0u32, 0u32);
    // SAFETY: as above.
    let raw = retry(|| unsafe {
        GetVCPFeatureAndVCPFeatureReply(handle, VCP_BRIGHTNESS, None, &mut cur, Some(&mut max)) != 0
    });
    (raw && max > 0).then_some((0, cur, max, false))
}

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end]).trim().to_owned()
}

fn monitor_handles() -> Vec<HMONITOR> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        // SAFETY: `list` is the `Vec` passed below, alive for the whole call.
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut list = Vec::new();
    // SAFETY: the callback only pushes onto `list`.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list
}

fn gdi_name(monitor: HMONITOR) -> Option<String> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is sized as declared.
    unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as *mut _) }
        .as_bool()
        .then(|| text(&info.szDevice))
}

fn physical_monitors(monitor: HMONITOR) -> Vec<(HANDLE, String)> {
    let mut count = 0u32;
    // SAFETY: plain out parameter.
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) }.is_err()
        || count == 0
    {
        return Vec::new();
    }
    let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
    // SAFETY: the slice has `count` entries.
    if unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, &mut monitors) }.is_err() {
        return Vec::new();
    }
    monitors
        .iter()
        .map(|m| {
            // The struct is packed: copy fields out before borrowing them.
            let (handle, description) = (m.hPhysicalMonitor, m.szPhysicalMonitorDescription);
            (handle, text(&description))
        })
        .collect()
}

/// Friendly names, device paths and internal/external, per active display.
pub(super) fn display_targets() -> Vec<Target> {
    let (mut paths_n, mut modes_n) = (0u32, 0u32);
    // SAFETY: plain out parameters.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_n, &mut modes_n) }
        != ERROR_SUCCESS
    {
        return Vec::new();
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_n as usize];
    let mut modes = vec![Default::default(); modes_n as usize];
    // SAFETY: both arrays have the sizes just reported.
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths_n,
            paths.as_mut_ptr(),
            &mut modes_n,
            modes.as_mut_ptr(),
            None,
        )
    } != ERROR_SUCCESS
    {
        return Vec::new();
    }
    paths.truncate(paths_n as usize);

    paths
        .iter()
        .filter_map(|path| {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of_val(&source) as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = size_of_val(&target) as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            // SAFETY: each packet is a correctly sized, initialised struct that
            // starts with its header.
            let ok = unsafe {
                DisplayConfigGetDeviceInfo(&mut source.header) == 0
                    && DisplayConfigGetDeviceInfo(&mut target.header) == 0
            };
            let tech = path.targetInfo.outputTechnology;
            ok.then(|| Target {
                gdi_name: text(&source.viewGdiDeviceName),
                name: text(&target.monitorFriendlyDeviceName),
                path: text(&target.monitorDevicePath),
                internal: tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                    || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                    || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
                adapter: path.targetInfo.adapterId,
                target_id: path.targetInfo.id,
            })
        })
        .collect()
}

fn connect_wmi() -> windows::core::Result<IWbemServices> {
    // SAFETY: standard WMI connection sequence on an initialised COM thread.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        CoSetProxyBlanket(
            &services,
            10, // RPC_C_AUTHN_WINNT
            0,  // RPC_C_AUTHZ_NONE
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(services)
    }
}

/// Every instance of a class in `root\wmi`.
fn wmi_instances(
    services: &IWbemServices,
    class: &str,
) -> windows::core::Result<Vec<IWbemClassObject>> {
    // SAFETY: COM calls on interfaces we own.
    unsafe {
        let rows = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(format!("SELECT * FROM {class}")),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut out = Vec::new();
        loop {
            let mut row = [None];
            let mut returned = 0;
            rows.Next(WBEM_INFINITE, &mut row, &mut returned).ok()?;
            match row[0].take() {
                Some(object) if returned > 0 => out.push(object),
                _ => break,
            }
        }
        Ok(out)
    }
}

fn property(object: &IWbemClassObject, name: PCWSTR) -> windows::core::Result<VARIANT> {
    let mut value = VARIANT::default();
    // SAFETY: `value` is a valid out VARIANT.
    unsafe { object.Get(name, 0, &mut value, None, None)? };
    Ok(value)
}

/// `(instance name, brightness percent)` for each laptop panel.
fn wmi_levels(services: &IWbemServices) -> windows::core::Result<Vec<(String, u32)>> {
    wmi_instances(services, "WmiMonitorBrightness")?
        .iter()
        .map(|o| {
            let name = BSTR::try_from(&property(o, w!("InstanceName"))?)?.to_string();
            let level = u32::try_from(&property(o, w!("CurrentBrightness"))?)?;
            Ok((name, level))
        })
        .collect()
}

fn wmi_set(services: &IWbemServices, instance: &str, value: u32) -> windows::core::Result<()> {
    let target = wmi_instances(services, "WmiMonitorBrightnessMethods")?
        .into_iter()
        .find(|o| {
            property(o, w!("InstanceName"))
                .ok()
                .and_then(|v| BSTR::try_from(&v).ok())
                .is_some_and(|n| n == instance)
        })
        .ok_or_else(|| windows::core::Error::from(HRESULT::from_win32(ERROR_NOT_FOUND.0)))?;
    let path = BSTR::try_from(&property(&target, w!("__PATH"))?)?;
    // SAFETY: COM calls on interfaces we own; the parameters object is spawned
    // from the method's own signature.
    unsafe {
        let mut class = None;
        services.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_FLAG_RETURN_WBEM_COMPLETE,
            None,
            Some(&mut class),
            None,
        )?;
        let class: IWbemClassObject = class.ok_or_else(windows::core::Error::empty)?;
        let mut signature = None;
        class.GetMethod(
            w!("WmiSetBrightness"),
            0,
            &mut signature,
            std::ptr::null_mut(),
        )?;
        let params = signature
            .ok_or_else(windows::core::Error::empty)?
            .SpawnInstance(0)?;
        params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        params.Put(
            w!("Brightness"),
            0,
            &VARIANT::from(value.min(100) as i32),
            0,
        )?;
        services.ExecMethod(
            &path,
            &BSTR::from("WmiSetBrightness"),
            Default::default(),
            None,
            &params,
            None,
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs real monitors: `cargo test lists_this_machines -- --ignored --nocapture`.
    /// Nudges each monitor by one step and puts it back.
    #[test]
    #[ignore]
    fn lists_this_machines_monitors() {
        let mut backend = Windows::new();
        let monitors = backend.enumerate();
        for m in &monitors {
            println!("{m:?}");
            if !m.supported {
                continue;
            }
            let nudged = if m.value < m.max {
                m.value + 1
            } else {
                m.value - 1
            };
            backend.write(&m.id, nudged).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(backend.read(&m.id), Some(nudged), "{}", m.name);
            backend.write(&m.id, m.value).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(backend.read(&m.id), Some(m.value), "{}", m.name);
        }
        assert!(!monitors.is_empty());
    }
}
