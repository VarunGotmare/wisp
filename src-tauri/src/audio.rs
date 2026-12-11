//! Audio switcher for the flyout: lists the active output and input devices,
//! sets the default one, and sets the default output's volume and mute.
//!
//! Devices come from `IMMDeviceEnumerator`; the default is set through the
//! undocumented `IPolicyConfig` interface, as SoundSwitch and EarTrumpet do.
//! Every call makes its own COM objects on the calling thread, so the commands
//! run off the main thread (`#[tauri::command(async)]`).

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioState {
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    /// Master volume of the default output in percent; `None` without one.
    pub volume: Option<u32>,
    pub muted: bool,
}

/// True when `id` is one of the devices just enumerated.
pub fn known(id: &str, devices: &[AudioDevice]) -> bool {
    !id.is_empty() && devices.iter().any(|d| d.id == id)
}

#[tauri::command(async)]
pub fn audio_state() -> Result<AudioState, String> {
    sys::state()
}

/// Makes `id` the default output (or input) for every role.
#[tauri::command(async)]
pub fn audio_set_default(id: String, input: bool) -> Result<(), String> {
    sys::set_default(&id, input)
}

/// Sets the default output's master volume, in percent.
#[tauri::command(async)]
pub fn audio_set_volume(value: u32) -> Result<(), String> {
    sys::set_volume(value.min(100))
}

#[tauri::command(async)]
pub fn audio_set_mute(muted: bool) -> Result<(), String> {
    sys::set_mute(muted)
}

pub use sys::{shutdown, watch};

#[cfg(windows)]
#[allow(non_snake_case)]
mod sys {
    use super::{known, AudioDevice, AudioState};
    use std::sync::mpsc::{self, Sender};
    use std::sync::Mutex;
    use windows::core::{implement, interface, IUnknown, IUnknown_Vtbl, BOOL, HRESULT, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
        IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
        MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };

    /// `PKEY_Device_FriendlyName`.
    const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    /// `CPolicyConfigClient`.
    const POLICY_CONFIG: windows::core::GUID =
        windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    /// Windows 7+ `IPolicyConfig`. Only `SetDefaultEndpoint` is called; the
    /// methods before it are declared to keep the vtable in order.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: BOOL, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut core::ffi::c_void, mix: *mut core::ffi::c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, id: PCWSTR, default: BOOL, default_period: *mut i64, min_period: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, fx: BOOL, key: *const PROPERTYKEY, value: *mut core::ffi::c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, fx: BOOL, key: *const PROPERTYKEY, value: *mut core::ffi::c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: BOOL) -> HRESULT;
    }

    /// COM (multithreaded apartment) for the current thread while it lives.
    struct Com(bool);
    impl Com {
        fn new() -> Self {
            // RPC_E_CHANGED_MODE: the thread already has COM, which is usable.
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn fail(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |e| format!("{what}: {}", e.message())
    }

    fn enumerator() -> Result<IMMDeviceEnumerator, String> {
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(fail("audio devices"))
    }

    fn flow(input: bool) -> EDataFlow {
        if input { eCapture } else { eRender }
    }

    fn id_of(d: &IMMDevice) -> Result<String, String> {
        let p = unsafe { d.GetId() }.map_err(fail("device id"))?;
        let id = unsafe { p.to_string() };
        unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
        id.map_err(|e| format!("device id: {e}"))
    }

    fn name_of(d: &IMMDevice) -> String {
        let read = || -> windows::core::Result<String> {
            let store = unsafe { d.OpenPropertyStore(STGM_READ) }?;
            Ok(unsafe { store.GetValue(&FRIENDLY_NAME) }?.to_string())
        };
        read().ok().filter(|n| !n.is_empty()).unwrap_or_else(|| "Unknown device".into())
    }

    fn list(en: &IMMDeviceEnumerator, input: bool) -> Result<Vec<AudioDevice>, String> {
        // No default device is normal (nothing plugged in).
        let default = unsafe { en.GetDefaultAudioEndpoint(flow(input), eConsole) }
            .ok()
            .and_then(|d| id_of(&d).ok());
        let all = unsafe { en.EnumAudioEndpoints(flow(input), DEVICE_STATE_ACTIVE) }
            .map_err(fail("audio devices"))?;
        let count = unsafe { all.GetCount() }.map_err(fail("audio devices"))?;
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let d = unsafe { all.Item(i) }.map_err(fail("audio device"))?;
            let id = id_of(&d)?;
            out.push(AudioDevice {
                default: default.as_deref() == Some(id.as_str()),
                name: name_of(&d),
                id,
            });
        }
        Ok(out)
    }

    fn volume_of(en: &IMMDeviceEnumerator) -> Result<IAudioEndpointVolume, String> {
        let d = unsafe { en.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(fail("no output device"))?;
        unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.map_err(fail("volume"))
    }

    pub fn state() -> Result<AudioState, String> {
        let _com = Com::new();
        let en = enumerator()?;
        let outputs = list(&en, false)?;
        let inputs = list(&en, true)?;
        let (volume, muted) = match volume_of(&en) {
            Ok(v) => {
                let level = unsafe { v.GetMasterVolumeLevelScalar() }.map_err(fail("volume"))?;
                let muted = unsafe { v.GetMute() }.map_err(fail("mute"))?.as_bool();
                (Some((level * 100.0).round().clamp(0.0, 100.0) as u32), muted)
            }
            Err(_) => (None, false),
        };
        Ok(AudioState { outputs, inputs, volume, muted })
    }

    pub fn set_default(id: &str, input: bool) -> Result<(), String> {
        let _com = Com::new();
        let en = enumerator()?;
        if !known(id, &list(&en, input)?) {
            return Err("That audio device is not connected.".into());
        }
        let policy: IPolicyConfig = unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }
            .map_err(fail("audio policy"))?;
        let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        for role in [eConsole, eMultimedia, eCommunications] {
            unsafe { policy.SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role) }
                .ok()
                .map_err(fail("set default device"))?;
        }
        Ok(())
    }

    pub fn set_volume(percent: u32) -> Result<(), String> {
        let _com = Com::new();
        let v = volume_of(&enumerator()?)?;
        unsafe { v.SetMasterVolumeLevelScalar(percent as f32 / 100.0, std::ptr::null()) }
            .map_err(fail("volume"))
    }

    pub fn set_mute(muted: bool) -> Result<(), String> {
        let _com = Com::new();
        let v = volume_of(&enumerator()?)?;
        unsafe { v.SetMute(muted, std::ptr::null()) }.map_err(fail("mute"))
    }

    #[implement(IMMNotificationClient)]
    struct Notify(Box<dyn Fn() + Send + Sync>);

    impl IMMNotificationClient_Impl for Notify_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
            (self.0)();
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
            (self.0)();
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
            (self.0)();
            Ok(())
        }
        fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> windows::core::Result<()> {
            // One call per role; the list only shows the console default.
            if role == eConsole {
                (self.0)();
            }
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
            Ok(())
        }
    }

    static STOP: Mutex<Option<Sender<()>>> = Mutex::new(None);

    /// Calls `on_change` when a device is added, removed or made default, from
    /// a thread that holds the registration until `shutdown`.
    pub fn watch(on_change: impl Fn() + Send + Sync + 'static) {
        let (tx, rx) = mpsc::channel::<()>();
        *STOP.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let spawned = std::thread::Builder::new().name("wisp-audio".into()).spawn(move || {
            let _com = Com::new();
            let en = match enumerator() {
                Ok(en) => en,
                Err(e) => return log::warn!("audio watch: {e}"),
            };
            let client: IMMNotificationClient = Notify(Box::new(on_change)).into();
            if let Err(e) = unsafe { en.RegisterEndpointNotificationCallback(&client) } {
                return log::warn!("audio watch: {e}");
            }
            let _ = rx.recv();
            if let Err(e) = unsafe { en.UnregisterEndpointNotificationCallback(&client) } {
                log::warn!("audio unwatch: {e}");
            }
        });
        if let Err(e) = spawned {
            log::warn!("audio watch thread: {e}");
        }
    }

    pub fn shutdown() {
        if let Some(tx) = STOP.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(());
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::AudioState;
    const NO: &str = "audio control needs Windows";
    pub fn state() -> Result<AudioState, String> { Err(NO.into()) }
    pub fn set_default(_: &str, _: bool) -> Result<(), String> { Err(NO.into()) }
    pub fn set_volume(_: u32) -> Result<(), String> { Err(NO.into()) }
    pub fn set_mute(_: bool) -> Result<(), String> { Err(NO.into()) }
    pub fn watch(_: impl Fn() + Send + Sync + 'static) {}
    pub fn shutdown() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str) -> AudioDevice {
        AudioDevice { id: id.into(), name: id.into(), default: false }
    }

    #[test]
    fn only_enumerated_ids_are_known() {
        let list = [dev("{0.0.0.00000000}.{a}"), dev("{0.0.0.00000000}.{b}")];
        assert!(known("{0.0.0.00000000}.{a}", &list));
        assert!(!known("{0.0.0.00000000}.{c}", &list));
        assert!(!known("", &list));
        assert!(!known("{0.0.0.00000000}.{a}", &[]));
    }
}
