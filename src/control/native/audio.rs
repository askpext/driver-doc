use super::*;
use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Media::Audio::Endpoints::IAudioEndpointVolume,
};
pub struct AudioBackend {
    enumerator: IMMDeviceEnumerator,
    policy: Option<Policy>,
    mixer: super::mixer::Mixer,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn device_id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok(text?)
    }
}
fn device_name(device: &IMMDevice) -> String {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|p| p.GetValue(&PKEY_Device_FriendlyName))
            .map(|p| p.to_string())
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Audio output".into())
    }
}
impl AudioBackend {
    pub fn new() -> std::result::Result<Self, String> {
        let enumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| e.to_string())?;
        Ok(Self {
            enumerator,
            policy: Policy::new().ok(),
            mixer: Default::default(),
        })
    }
    pub fn read(&self) -> std::result::Result<Audio, String> {
        unsafe {
            let default = self
                .enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let endpoint: IAudioEndpointVolume = default
                .Activate(CLSCTX_INPROC_SERVER, None)
                .map_err(|e| e.to_string())?;
            let volume = endpoint
                .GetMasterVolumeLevelScalar()
                .map_err(|e| e.to_string())?;
            let muted = endpoint.GetMute().map_err(|e| e.to_string())?.as_bool();
            let devices = self
                .enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| e.to_string())?;
            let mut outputs = Vec::new();
            for i in 0..devices.GetCount().unwrap_or(0).min(64) {
                if let Ok(device) = devices.Item(i) {
                    if let Ok(id) = device_id(&device) {
                        outputs.push(Output {
                            id,
                            name: device_name(&device),
                        });
                    }
                }
            }
            Ok(Audio {
                id: device_id(&default).map_err(|e| e.to_string())?,
                name: device_name(&default),
                volume: (volume.clamp(0.0, 1.0) * 100.0).round() as u8,
                muted,
                outputs,
                switch_available: self.policy.is_some(),
            })
        }
    }
    fn endpoint(&self, id: &str) -> std::result::Result<IAudioEndpointVolume, String> {
        let id = wide(id);
        unsafe {
            let device = self
                .enumerator
                .GetDevice(PCWSTR(id.as_ptr()))
                .map_err(|e| e.to_string())?;
            if device.GetState().map_err(|e| e.to_string())? != DEVICE_STATE_ACTIVE {
                return Err("The selected output is no longer connected.".into());
            }
            device
                .Activate(CLSCTX_INPROC_SERVER, None)
                .map_err(|e| e.to_string())
        }
    }
    pub fn volume(&self, id: &str, value: u8) -> std::result::Result<(), String> {
        unsafe {
            self.endpoint(id)?
                .SetMasterVolumeLevelScalar(value.min(100) as f32 / 100.0, std::ptr::null())
        }
        .map_err(|e| e.to_string())
    }
    pub fn mute(&self, id: &str, value: bool) -> std::result::Result<(), String> {
        unsafe { self.endpoint(id)?.SetMute(value, std::ptr::null()) }.map_err(|e| e.to_string())
    }
    pub fn output(&self, id: &str) -> std::result::Result<(), String> {
        let _ = self.endpoint(id)?;
        let policy = self
            .policy
            .as_ref()
            .ok_or("Output switching is unavailable on this Windows build.")?;
        policy.set(id, eMultimedia.0)?;
        policy.set(id, eConsole.0).map_err(|e| {
            format!("Media output changed, but the console default could not be changed: {e}")
        })
    }
    pub fn clear_mixer(&mut self) {
        self.mixer = Default::default();
    }
    pub fn read_mixer(&mut self) -> std::result::Result<(Vec<AppAudio>, bool), String> {
        self.mixer.read(&self.enumerator)
    }
    pub fn levels(&mut self) -> Vec<(String, Option<f32>)> {
        self.mixer.levels()
    }
    pub fn app_volume(
        &mut self,
        targets: &[String],
        percent: u8,
    ) -> std::result::Result<(), String> {
        self.mixer.apply(targets, Some(percent), None)
    }
    pub fn app_mute(&mut self, targets: &[String], muted: bool) -> std::result::Result<(), String> {
        self.mixer.apply(targets, None, Some(muted))
    }
}
// Windows exposes no documented desktop setter for the default endpoint. Keep
// this compatibility ABI isolated and optional. IPolicyConfig's declaration is
// independently published by AudioDeviceCmdlets (SOURCE/IPolicyConfig.cs).
#[repr(C)]
struct PolicyVtable {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    preceding: [usize; 10],
    set_default: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, i32) -> i32,
}
struct Policy(*mut std::ffi::c_void);
impl Policy {
    fn new() -> std::result::Result<Self, String> {
        use windows_sys::{Win32::System::Com::CoCreateInstance, core::GUID};
        let clsid = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
        let iid = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
        let mut pointer = std::ptr::null_mut();
        let hr = unsafe { CoCreateInstance(&clsid, std::ptr::null_mut(), 1, &iid, &mut pointer) };
        HRESULT(hr).ok().map_err(|e| e.to_string())?;
        if pointer.is_null() {
            return Err("Windows did not expose an output policy interface.".into());
        }
        Ok(Self(pointer))
    }
    fn table(&self) -> &PolicyVtable {
        unsafe { &**(self.0 as *const *const PolicyVtable) }
    }
    fn set(&self, id: &str, role: i32) -> std::result::Result<(), String> {
        let id = wide(id);
        let hr = unsafe { (self.table().set_default)(self.0, id.as_ptr(), role) };
        HRESULT(hr).ok().map_err(|e| e.to_string())
    }
}
impl Drop for Policy {
    fn drop(&mut self) {
        unsafe {
            (self.table().release)(self.0);
        }
    }
}
