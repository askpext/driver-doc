//! Audio sessions are identified by endpoint + session-instance ID, never by PID for writes.
use super::*;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
#[implement(IAudioSessionNotification)]
struct Notifications {
    incoming: Arc<Mutex<Vec<AgileReference<IAudioSessionControl>>>>,
    lost: Arc<std::sync::atomic::AtomicBool>,
}
#[allow(non_snake_case)]
impl IAudioSessionNotification_Impl for Notifications_Impl {
    fn OnSessionCreated(&self, session: Ref<IAudioSessionControl>) -> Result<()> {
        let Some(session) = session.as_ref() else {
            return Ok(());
        };
        let mut queue = self.incoming.lock().unwrap_or_else(|e| e.into_inner());
        if queue.len() < 128 {
            if let Ok(reference) = AgileReference::new(session) {
                queue.push(reference);
                return Ok(());
            }
        }
        self.lost.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}
struct Feed {
    id: String,
    manager: IAudioSessionManager2,
    notification: IAudioSessionNotification,
    incoming: Arc<Mutex<Vec<AgileReference<IAudioSessionControl>>>>,
    lost: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        let _ = unsafe {
            self.manager
                .UnregisterSessionNotification(&self.notification)
        };
    }
}
struct Session {
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
    group: String,
    name: String,
    path: Option<String>,
}
#[derive(Default)]
pub struct Mixer {
    feed: Option<Feed>,
    sessions: HashMap<String, Session>,
    icons: HashMap<String, Arc<[u8]>>,
    groups: Vec<(String, Vec<String>)>,
}
fn allocated_text(value: PWSTR) -> std::result::Result<String, String> {
    unsafe {
        let text = value.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(value.0.cast()));
        text
    }
}
fn process(pid: u32) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    };
    // SAFETY: read-only process query; the owned handle is always closed before returning.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut path = vec![0u16; 32768];
        let mut size = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&path[..size as usize]))
    }
}
fn friendly(path: &str) -> String {
    let name = std::path::Path::new(path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    match name.to_ascii_lowercase().as_str() {
        "msedge" => "Microsoft Edge".into(),
        "chrome" => "Google Chrome".into(),
        "comet" => "Comet".into(),
        "firefox" => "Firefox".into(),
        "spotify" => "Spotify".into(),
        "discord" => "Discord".into(),
        _ => name.into_owned(),
    }
}
impl Mixer {
    fn connect(&mut self, enumerator: &IMMDeviceEnumerator) -> std::result::Result<(), String> {
        unsafe {
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let id = allocated_text(device.GetId().map_err(|e| e.to_string())?)?;
            if self.feed.as_ref().is_some_and(|f| f.id == id) {
                return Ok(());
            }
            self.feed = None;
            self.sessions.clear();
            self.groups.clear();
            self.icons.clear();
            let manager: IAudioSessionManager2 = device
                .Activate(CLSCTX_INPROC_SERVER, None)
                .map_err(|e| e.to_string())?;
            let incoming = Arc::new(Mutex::new(Vec::new()));
            let lost = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let notification: IAudioSessionNotification = Notifications {
                incoming: incoming.clone(),
                lost: lost.clone(),
            }
            .into();
            manager
                .RegisterSessionNotification(&notification)
                .map_err(|e| e.to_string())?;
            self.feed = Some(Feed {
                id,
                manager,
                notification,
                incoming,
                lost,
            });
            Ok(())
        }
    }
    fn add(&mut self, control: IAudioSessionControl, endpoint: &str) {
        unsafe {
            let Ok(control) = control.cast::<IAudioSessionControl2>() else {
                return;
            };
            let Some(instance) = control
                .GetSessionInstanceIdentifier()
                .ok()
                .and_then(|p| allocated_text(p).ok())
            else {
                return;
            };
            if instance.len() > 8192 {
                return;
            }
            let id = format!("{endpoint}|{instance}");
            if self.sessions.contains_key(&id) {
                return;
            }
            let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                return;
            };
            let meter = control.cast::<IAudioMeterInformation>().ok();
            let system = control.IsSystemSoundsSession().0 == 0;
            let path = if system {
                None
            } else {
                control.GetProcessId().ok().and_then(process)
            };
            let (group, name) = if system {
                (format!("{endpoint}|system"), "System sounds".into())
            } else if let Some(path) = &path {
                (
                    format!("{endpoint}|{}", path.to_lowercase()),
                    friendly(path),
                )
            } else {
                let name = control
                    .GetDisplayName()
                    .ok()
                    .and_then(|p| allocated_text(p).ok())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| "Audio app".into());
                (id.clone(), name.chars().take(128).collect())
            };
            self.sessions.insert(
                id,
                Session {
                    control,
                    volume,
                    meter,
                    group,
                    name,
                    path,
                },
            );
        }
    }
    pub fn read(
        &mut self,
        enumerator: &IMMDeviceEnumerator,
    ) -> std::result::Result<(Vec<AppAudio>, bool), String> {
        self.connect(enumerator)?;
        self.sessions.retain(|_, s| unsafe {
            s.control
                .GetState()
                .is_ok_and(|state| state != AudioSessionStateExpired)
        });
        let feed = self.feed.as_ref().unwrap();
        let endpoint = feed.id.clone();
        let enumerated =
            unsafe { feed.manager.GetSessionEnumerator() }.map_err(|e| e.to_string())?;
        let count = unsafe { enumerated.GetCount() }.map_err(|e| e.to_string())?;
        let mut limited =
            count > 128 || feed.lost.swap(false, std::sync::atomic::Ordering::Relaxed);
        let incoming =
            std::mem::take(&mut *feed.incoming.lock().unwrap_or_else(|e| e.into_inner()));
        for i in 0..count.min(128) {
            if self.sessions.len() >= 128 {
                limited = true;
                break;
            }
            if let Ok(control) = unsafe { enumerated.GetSession(i) } {
                self.add(control, &endpoint);
            }
        }
        for reference in incoming {
            if self.sessions.len() >= 128 {
                limited = true;
                break;
            }
            if let Ok(control) = reference.resolve() {
                self.add(control, &endpoint);
            } else {
                limited = true;
            }
        }
        let mut groups: BTreeMap<String, Vec<(String, u8, bool, Option<f32>)>> = BTreeMap::new();
        for (id, s) in &self.sessions {
            unsafe {
                if !s
                    .control
                    .GetState()
                    .is_ok_and(|state| state == AudioSessionStateActive)
                {
                    continue;
                }
                let (Ok(volume), Ok(muted)) = (s.volume.GetMasterVolume(), s.volume.GetMute())
                else {
                    continue;
                };
                if !volume.is_finite() {
                    continue;
                }
                let peak = s
                    .meter
                    .as_ref()
                    .and_then(|m| m.GetPeakValue().ok())
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(0.0, 1.0));
                groups.entry(s.group.clone()).or_default().push((
                    id.clone(),
                    (volume.clamp(0.0, 1.0) * 100.0).round() as u8,
                    muted.as_bool(),
                    peak,
                ));
            }
        }
        limited |= groups.len() > 32;
        let mut apps = Vec::new();
        for (group, members) in groups.into_iter().take(32) {
            let session = &self.sessions[&members[0].0];
            if let Some(path) = &session.path {
                if self.icons.len() < 32 && !self.icons.contains_key(path) {
                    if let Some(icon) = crate::apps::extract_audio_icon(path) {
                        self.icons.insert(path.clone(), Arc::from(icon));
                    }
                }
            }
            let volume =
                (members.iter().map(|m| m.1 as u32).sum::<u32>() / members.len() as u32) as u8;
            apps.push(AppAudio {
                id: group,
                name: session.name.clone(),
                targets: members.iter().map(|m| m.0.clone()).collect(),
                volume,
                muted: members.iter().all(|m| m.2),
                mixed: members
                    .iter()
                    .any(|m| m.1 != members[0].1 || m.2 != members[0].2),
                peak: members.iter().filter_map(|m| m.3).reduce(f32::max),
                icon: session
                    .path
                    .as_ref()
                    .and_then(|p| self.icons.get(p))
                    .cloned(),
            });
        }
        apps.sort_by_key(|a| a.name.to_lowercase());
        self.groups = apps
            .iter()
            .map(|a| (a.id.clone(), a.targets.clone()))
            .collect();
        let paths = self
            .sessions
            .values()
            .filter_map(|s| s.path.as_ref())
            .collect::<std::collections::HashSet<_>>();
        self.icons.retain(|path, _| paths.contains(path));
        Ok((apps, limited))
    }
    pub fn levels(&mut self) -> Vec<(String, Option<f32>)> {
        self.groups
            .iter()
            .map(|(id, targets)| {
                let peak = targets
                    .iter()
                    .filter_map(|target| self.sessions.get(target))
                    .filter_map(|s| unsafe { s.meter.as_ref()?.GetPeakValue().ok() })
                    .filter(|p| p.is_finite())
                    .map(|p| (p.clamp(0.0, 1.0) * 64.0).round() / 64.0)
                    .reduce(f32::max);
                (id.clone(), peak)
            })
            .collect()
    }
    pub fn apply(
        &mut self,
        targets: &[String],
        volume: Option<u8>,
        muted: Option<bool>,
    ) -> std::result::Result<(), String> {
        if targets.is_empty() || targets.len() > 128 {
            return Err("The audio session is no longer available.".into());
        }
        for id in targets {
            let s = self
                .sessions
                .get(id)
                .ok_or("This audio session ended. Try again when the app plays sound.")?;
            if unsafe { s.control.GetState() }.map_err(|e| e.to_string())?
                == AudioSessionStateExpired
            {
                return Err("This audio session ended. Refresh the mixer.".into());
            }
        }
        let mut failures = 0;
        for id in targets {
            let s = &self.sessions[id];
            let result = unsafe {
                if let Some(v) = volume {
                    s.volume
                        .SetMasterVolume(v.min(100) as f32 / 100.0, std::ptr::null())
                } else if let Some(m) = muted {
                    s.volume.SetMute(m, std::ptr::null())
                } else {
                    Ok(())
                }
            };
            if result.is_err() {
                failures += 1;
            }
        }
        if failures > 0 {
            Err(format!(
                "Windows rejected {failures} audio session changes. The mixer now shows the actual values."
            ))
        } else {
            Ok(())
        }
    }
}
