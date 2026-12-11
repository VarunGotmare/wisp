//! HDR on/off per monitor, through the display configuration.
//!
//! Windows 11 24H2 and later answer `GET_ADVANCED_COLOR_INFO_2` and take
//! `SET_HDR_STATE`; older builds only know the advanced-colour pair. Monitors
//! are addressed by the brightness ids (see `sys`), so the flyout can put the
//! toggle on the matching row. Plain user32 calls: any thread will do.

use super::sys::{display_targets, Target};
use serde::Serialize;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_TYPE,
};

/// `DISPLAYCONFIG_DEVICE_INFO_TYPE` values (the 24H2 ones are newer than the
/// `windows` crate).
const GET_ADVANCED_COLOR_INFO: i32 = 9;
const SET_ADVANCED_COLOR_STATE: i32 = 10;
const GET_ADVANCED_COLOR_INFO_2: i32 = 15;
const SET_HDR_STATE: i32 = 16;

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` and `..._2`: the header, a bit field,
/// then colour encoding, bits per channel and (only in `_2`) the colour mode.
#[repr(C)]
struct ColorInfo {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits_per_channel: u32,
    active_mode: u32,
}

/// `DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE` and `DISPLAYCONFIG_SET_HDR_STATE`.
#[repr(C)]
struct SetState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}

/// HDR for one brightness monitor that supports it.
#[derive(Debug, Clone, Serialize)]
pub struct HdrInfo {
    /// The brightness monitor id (`MonitorInfo::id`).
    pub id: String,
    pub enabled: bool,
}

fn header(kind: i32, size: usize, t: &Target) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size as u32,
        adapterId: t.adapter,
        id: t.target_id,
    }
}

/// `(supported, enabled, new API)`, or `None` when the display does not say.
fn state(t: &Target) -> Option<(bool, bool, bool)> {
    let mut info = ColorInfo {
        header: header(GET_ADVANCED_COLOR_INFO_2, size_of::<ColorInfo>(), t),
        flags: 0,
        encoding: 0,
        bits_per_channel: 0,
        active_mode: 0,
    };
    // SAFETY: a correctly sized packet that starts with its header.
    if unsafe { DisplayConfigGetDeviceInfo((&mut info as *mut ColorInfo).cast()) } == 0 {
        // highDynamicRangeSupported, highDynamicRangeUserEnabled.
        return Some((info.flags & 1 << 4 != 0, info.flags & 1 << 5 != 0, true));
    }
    // The older packet has no colour mode.
    info.header = header(GET_ADVANCED_COLOR_INFO, size_of::<ColorInfo>() - 4, t);
    // SAFETY: as above; the size leaves out the last field.
    if unsafe { DisplayConfigGetDeviceInfo((&mut info as *mut ColorInfo).cast()) } == 0 {
        // advancedColorSupported, advancedColorEnabled, advancedColorForceDisabled.
        let supported = info.flags & 1 != 0 && info.flags & 1 << 3 == 0;
        return Some((supported, info.flags & 1 << 1 != 0, false));
    }
    None
}

/// The display a brightness monitor id is on: `ddc:<device path>#n` for an
/// external monitor, `wmi:...` for the built-in panel.
fn target_for<'a>(id: &str, targets: &'a [Target]) -> Option<&'a Target> {
    if id.starts_with("wmi:") {
        return targets.iter().find(|t| t.internal);
    }
    let key = id.strip_prefix("ddc:")?.rsplit_once('#')?.0;
    targets.iter().find(|t| t.path == key)
}

/// HDR state for each of `ids` whose display supports it.
pub fn list(ids: &[String]) -> Vec<HdrInfo> {
    let targets = display_targets();
    ids.iter()
        .filter_map(|id| {
            let (supported, enabled, _) = state(target_for(id, &targets)?)?;
            supported.then(|| HdrInfo {
                id: id.clone(),
                enabled,
            })
        })
        .collect()
}

/// Turns HDR on or off for the display that brightness monitor `id` is on.
pub fn set(id: &str, on: bool) -> Result<(), String> {
    let targets = display_targets();
    let t = target_for(id, &targets).ok_or("Monitor is gone")?;
    let (supported, _, new_api) = state(t).ok_or("Display does not report HDR")?;
    if !supported {
        return Err("This display does not support HDR".into());
    }
    let kind = if new_api { SET_HDR_STATE } else { SET_ADVANCED_COLOR_STATE };
    let packet = SetState {
        header: header(kind, size_of::<SetState>(), t),
        value: on as u32,
    };
    // SAFETY: a correctly sized packet that starts with its header.
    match unsafe { DisplayConfigSetDeviceInfo((&packet as *const SetState).cast()) } {
        0 => Ok(()),
        e => Err(format!("Could not switch HDR (error {e})")),
    }
}
