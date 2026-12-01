//! All COM/WinRT objects stay on the Control Center worker's MTA.
use super::{
    Action, AppAudio, Audio, Battery, Brightness, Media, MediaCommand, Output, Radio, RadioKind,
    Snapshot,
};
use windows::{
    Win32::{
        Media::Audio::*,
        System::{
            Com::*,
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
    },
    core::*,
};
mod audio;
mod display;
mod media;
mod mixer;
mod wireless;
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}
pub struct Backend {
    audio: Option<audio::AudioBackend>,
    audio_error: Option<String>,
    display: Option<display::Display>,
    display_error: Option<String>,
    media: Option<media::Player>,
    media_error: Option<String>,
    wireless: wireless::Wireless,
    mixer_open: bool,
    _apartment: Apartment,
}
impl Backend {
    pub fn new() -> std::result::Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        let mut backend = Self {
            audio: None,
            audio_error: None,
            display: None,
            display_error: None,
            media: None,
            media_error: None,
            wireless: wireless::Wireless::default(),
            mixer_open: false,
            _apartment: Apartment,
        };
        backend.refresh();
        Ok(backend)
    }
    pub fn refresh(&mut self) {
        match audio::AudioBackend::new() {
            Ok(a) => {
                self.audio = Some(a);
                self.audio_error = None;
            }
            Err(e) => {
                self.audio = None;
                self.audio_error = Some(e);
            }
        }
        match display::Display::new() {
            Ok(d) => {
                self.display = Some(d);
                self.display_error = None;
            }
            Err(e) => {
                self.display = None;
                self.display_error = Some(e);
            }
        }
        match media::Player::new() {
            Ok(p) => {
                self.media = Some(p);
                self.media_error = None;
            }
            Err(e) => {
                self.media = None;
                self.media_error = Some(e);
            }
        }
        self.wireless.refresh();
    }
    pub fn read(&mut self) -> Snapshot {
        let mut snapshot = Snapshot {
            audio_error: self.audio_error.clone(),
            brightness_error: self.display_error.clone(),
            media_error: self.media_error.clone(),
            ..Snapshot::default()
        };
        if let Some(audio) = &mut self.audio {
            match audio.read() {
                Ok(a) => snapshot.audio = Some(a),
                Err(e) => snapshot.audio_error = Some(e),
            }
            if self.mixer_open {
                match audio.read_mixer() {
                    Ok((apps, limited)) => {
                        snapshot.mixer = apps;
                        snapshot.mixer_limited = limited;
                    }
                    Err(e) => snapshot.mixer_error = Some(e),
                }
            }
        }
        if let Some(display) = &self.display {
            match display.read() {
                Ok(b) => snapshot.brightness = b,
                Err(e) => snapshot.brightness_error = Some(e),
            }
        }
        if let Some(media) = &mut self.media {
            match media.read() {
                Ok(m) => snapshot.media = m,
                Err(e) => snapshot.media_error = Some(e),
            }
        }
        snapshot.radios = self.wireless.read();
        snapshot.radio_error = self.wireless.error.clone();
        snapshot.ssid = wireless::ssid();
        snapshot.battery = battery();
        snapshot
    }
    pub fn apply(&mut self, action: Action) -> std::result::Result<(), String> {
        match action {
            Action::Volume { device, percent } => self
                .audio
                .as_ref()
                .ok_or("Audio is unavailable.")?
                .volume(&device, percent),
            Action::Mute { device, muted } => self
                .audio
                .as_ref()
                .ok_or("Audio is unavailable.")?
                .mute(&device, muted),
            Action::Output(id) => self
                .audio
                .as_ref()
                .ok_or("Audio is unavailable.")?
                .output(&id),
            Action::Brightness { display, percent } => self
                .display
                .as_ref()
                .ok_or("This display does not expose brightness control.")?
                .set(&display, percent),
            Action::Radio { id, on } => self.wireless.set(&id, on),
            Action::Media { id, command } => self
                .media
                .as_ref()
                .ok_or("No active media session.")?
                .apply(&id, command),
            Action::AppVolume { targets, percent } => self
                .audio
                .as_mut()
                .ok_or("Audio is unavailable.")?
                .app_volume(&targets, percent),
            Action::AppMute { targets, muted } => self
                .audio
                .as_mut()
                .ok_or("Audio is unavailable.")?
                .app_mute(&targets, muted),
        }
    }
    pub fn mixer(&mut self, open: bool) {
        self.mixer_open = open;
        if !open {
            if let Some(a) = &mut self.audio {
                a.clear_mixer();
            }
        }
    }
    pub fn levels(&mut self) -> Vec<(String, Option<f32>)> {
        if self.mixer_open {
            self.audio.as_mut().map(|a| a.levels()).unwrap_or_default()
        } else {
            vec![]
        }
    }
}
fn battery() -> Option<Battery> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    if status.BatteryFlag == 255 {
        return None;
    }
    Some(Battery {
        present: status.BatteryFlag & 128 == 0,
        percent: (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent),
        plugged: status.ACLineStatus == 1,
        charging: status.BatteryFlag & 8 != 0,
        minutes: (status.BatteryLifeTime != u32::MAX).then_some(status.BatteryLifeTime / 60),
        saver: status.SystemStatusFlag == 1,
    })
}
