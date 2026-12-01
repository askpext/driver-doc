use super::*;
use windows::{
    Win32::System::{Variant::VARIANT, Wmi::*},
    core::{BSTR, w},
};
pub struct Display {
    services: IWbemServices,
}
fn get(object: &IWbemClassObject, name: &str) -> Result<VARIANT> {
    let name = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let mut v = VARIANT::default();
    unsafe {
        object.Get(PCWSTR(name.as_ptr()), 0, &mut v, None, None)?;
    }
    Ok(v)
}
fn text(object: &IWbemClassObject, name: &str) -> Result<String> {
    Ok(BSTR::try_from(&get(object, name)?)?.to_string())
}
impl Display {
    pub fn new() -> std::result::Result<Self, String> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
            let services = locator
                .ConnectServer(
                    &BSTR::from("ROOT\\WMI"),
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .map_err(|e| e.to_string())?;
            CoSetProxyBlanket(
                &services,
                10,
                0,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
            .map_err(|e| e.to_string())?;
            Ok(Self { services })
        }
    }
    fn query(&self, query: &str) -> Result<Vec<IWbemClassObject>> {
        unsafe {
            let rows = self.services.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(query),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            let mut objects = Vec::new();
            for _ in 0..8 {
                let mut item = [None];
                let mut count = 0;
                let hr = rows.Next(750, &mut item, &mut count);
                hr.ok()?;
                if count == 0 {
                    break;
                }
                if let Some(item) = item[0].take() {
                    objects.push(item);
                }
            }
            Ok(objects)
        }
    }
    pub fn read(&self) -> std::result::Result<Vec<Brightness>, String> {
        let objects=self.query("SELECT InstanceName, CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE").map_err(|e|e.to_string())?;
        let mut displays = Vec::new();
        for object in objects {
            if let (Ok(id), Ok(value)) = (
                text(&object, "InstanceName"),
                get(&object, "CurrentBrightness").and_then(|v| u32::try_from(&v)),
            ) {
                displays.push(Brightness {
                    id,
                    percent: value.min(100) as u8,
                });
            }
        }
        Ok(displays)
    }
    pub fn set(&self, id: &str, percent: u8) -> std::result::Result<(), String> {
        let objects = self
            .query(
                "SELECT InstanceName, __PATH FROM WmiMonitorBrightnessMethods WHERE Active = TRUE",
            )
            .map_err(|e| e.to_string())?;
        let path = objects
            .iter()
            .find(|o| text(o, "InstanceName").as_deref() == Ok(id))
            .and_then(|o| text(o, "__PATH").ok())
            .ok_or("This brightness device is no longer available.")?;
        unsafe {
            let mut class = None;
            self.services
                .GetObject(
                    &BSTR::from("WmiMonitorBrightnessMethods"),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    Some(&mut class),
                    None,
                )
                .map_err(|e| e.to_string())?;
            let mut signature = None;
            class
                .ok_or("Brightness class is unavailable.")?
                .GetMethod(
                    w!("WmiSetBrightness"),
                    0,
                    &mut signature,
                    std::ptr::null_mut(),
                )
                .map_err(|e| e.to_string())?;
            let input = signature
                .ok_or("Brightness method is unavailable.")?
                .SpawnInstance(0)
                .map_err(|e| e.to_string())?;
            input
                .Put(w!("Timeout"), 0, &VARIANT::from(0u32), 0)
                .map_err(|e| e.to_string())?;
            input
                .Put(
                    w!("Brightness"),
                    0,
                    &VARIANT::from(percent.clamp(1, 100)),
                    0,
                )
                .map_err(|e| e.to_string())?;
            let mut output = None;
            self.services
                .ExecMethod(
                    &BSTR::from(path),
                    &BSTR::from("WmiSetBrightness"),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    &input,
                    Some(&mut output),
                    None,
                )
                .map_err(|e| e.to_string())?;
            let code = output
                .as_ref()
                .and_then(|o| get(o, "ReturnValue").ok())
                .and_then(|v| u32::try_from(&v).ok())
                .ok_or("Brightness provider did not report a result.")?;
            if code == 0 {
                Ok(())
            } else {
                Err(format!(
                    "Brightness change was refused by the display (code {code})."
                ))
            }
        }
    }
}
