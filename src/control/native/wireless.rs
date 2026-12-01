use super::*;
use windows::{
    Devices::Radios::{Radio as NativeRadio, RadioAccessStatus, RadioKind as Kind, RadioState},
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*},
};
#[derive(Default)]
pub struct Wireless {
    radios: Vec<(String, RadioKind, NativeRadio, bool)>,
    pub error: Option<String>,
}
impl Wireless {
    pub fn refresh(&mut self) {
        self.radios.clear();
        self.error = None;
        match NativeRadio::GetRadiosAsync().and_then(|r| r.join()) {
            Ok(radios) => {
                for (i, radio) in radios.into_iter().take(16).enumerate() {
                    let kind = match radio.Kind() {
                        Ok(Kind::WiFi) => RadioKind::Wifi,
                        Ok(Kind::Bluetooth) => RadioKind::Bluetooth,
                        _ => continue,
                    };
                    let id = format!(
                        "{kind:?}-{i}-{}",
                        radio.Name().map(|s| s.to_string()).unwrap_or_default()
                    );
                    self.radios.push((id, kind, radio, true));
                }
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    pub fn read(&self) -> Vec<Radio> {
        self.radios
            .iter()
            .map(|(id, kind, radio, allowed)| {
                let state = radio.State().ok();
                Radio {
                    id: id.clone(),
                    kind: *kind,
                    name: radio
                        .Name()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|_| kind.name().into()),
                    on: state == Some(RadioState::On),
                    writable: *allowed && matches!(state, Some(RadioState::On | RadioState::Off)),
                }
            })
            .collect()
    }
    pub fn set(&mut self, id: &str, on: bool) -> std::result::Result<(), String> {
        let (_, _, radio, allowed) = self
            .radios
            .iter_mut()
            .find(|(key, ..)| key == id)
            .ok_or("Radio is no longer available. Refresh Control Center.")?;
        let state = radio.State().map_err(|e| e.to_string())?;
        if state == RadioState::Disabled || !*allowed {
            return Err("Windows or the hardware switch is controlling this radio.".into());
        }
        let access = radio
            .SetStateAsync(if on { RadioState::On } else { RadioState::Off })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|e| e.to_string())?;
        if access == RadioAccessStatus::Allowed {
            Ok(())
        } else {
            *allowed = false;
            Err(
                "Windows did not allow this radio change. Its current state has been refreshed."
                    .into(),
            )
        }
    }
}
pub fn ssid() -> Option<String> {
    struct Wlan(HANDLE);
    impl Drop for Wlan {
        fn drop(&mut self) {
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }
    struct Buffer(*mut std::ffi::c_void);
    impl Drop for Buffer {
        fn drop(&mut self) {
            unsafe {
                WlanFreeMemory(self.0);
            }
        }
    }
    unsafe {
        let mut version = 0;
        let mut handle = HANDLE::default();
        if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
            return None;
        }
        let handle = Wlan(handle);
        let mut list = std::ptr::null_mut();
        if WlanEnumInterfaces(handle.0, None, &mut list) != 0 || list.is_null() {
            return None;
        }
        let _list = Buffer(list.cast());
        let items = std::slice::from_raw_parts(
            (*list).InterfaceInfo.as_ptr(),
            (*list).dwNumberOfItems.min(16) as usize,
        );
        for interface in items {
            let mut size = 0;
            let mut pointer = std::ptr::null_mut();
            if WlanQueryInterface(
                handle.0,
                &interface.InterfaceGuid,
                wlan_intf_opcode_current_connection,
                None,
                &mut size,
                &mut pointer,
                None,
            ) != 0
                || pointer.is_null()
            {
                continue;
            }
            let _data = Buffer(pointer);
            if size < std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>() as u32 {
                continue;
            }
            let connection = &*pointer.cast::<WLAN_CONNECTION_ATTRIBUTES>();
            let ssid = &connection.wlanAssociationAttributes.dot11Ssid;
            if ssid.uSSIDLength > 0 && ssid.uSSIDLength <= 32 {
                return Some(
                    String::from_utf8_lossy(&ssid.ucSSID[..ssid.uSSIDLength as usize]).into_owned(),
                );
            }
        }
        None
    }
}
