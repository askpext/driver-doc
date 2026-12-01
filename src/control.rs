//! Control Center state; all OS reads and writes live on one lazy worker.
#[cfg(test)]
mod tests;
use rune::Waker;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};
use std::time::Duration;
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[derive(Clone, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug)]
pub struct Audio {
    pub id: String,
    pub name: String,
    pub volume: u8,
    pub muted: bool,
    pub outputs: Vec<Output>,
    pub switch_available: bool,
}
#[derive(Clone, Debug)]
pub struct AppAudio {
    pub id: String,
    pub name: String,
    pub targets: Vec<String>,
    pub volume: u8,
    pub muted: bool,
    pub mixed: bool,
    pub peak: Option<f32>,
    pub icon: Option<Arc<[u8]>>,
}
#[derive(Clone, Debug)]
pub struct Brightness {
    pub id: String,
    pub percent: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioKind {
    Wifi,
    Bluetooth,
}
impl RadioKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Radio {
    pub id: String,
    pub name: String,
    pub kind: RadioKind,
    pub on: bool,
    pub writable: bool,
}
#[derive(Clone, Debug)]
pub struct Battery {
    pub present: bool,
    pub percent: Option<u8>,
    pub plugged: bool,
    pub charging: bool,
    pub minutes: Option<u32>,
    pub saver: bool,
}
#[derive(Clone, Debug)]
pub struct Media {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub source: String,
    pub playing: bool,
    pub can_play: bool,
    pub can_previous: bool,
    pub can_next: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub audio: Option<Audio>,
    pub audio_error: Option<String>,
    pub brightness: Vec<Brightness>,
    pub brightness_error: Option<String>,
    pub radios: Vec<Radio>,
    pub radio_error: Option<String>,
    pub ssid: Option<String>,
    pub battery: Option<Battery>,
    pub media: Option<Media>,
    pub media_error: Option<String>,
    pub mixer: Vec<AppAudio>,
    pub mixer_error: Option<String>,
    pub mixer_limited: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    Toggle,
    Previous,
    Next,
}
#[derive(Clone, Debug)]
pub enum Action {
    Volume { device: String, percent: u8 },
    Mute { device: String, muted: bool },
    Output(String),
    Brightness { display: String, percent: u8 },
    Radio { id: String, on: bool },
    Media { id: String, command: MediaCommand },
    AppVolume { targets: Vec<String>, percent: u8 },
    AppMute { targets: Vec<String>, muted: bool },
}
enum Command {
    Wake,
    Refresh,
    Apply(u64, Action),
    Quit,
    Mixer(bool),
}
enum Event {
    Update(Snapshot, Option<(u64, Result<(), String>)>),
    Failed(String),
    Levels(Vec<(String, Option<f32>)>),
}
pub struct ControlState {
    pub active: bool,
    pub snapshot: Option<Snapshot>,
    pub notice: Option<String>,
    pub output_picker: bool,
    pub preview_volume: Option<u8>,
    pub preview_brightness: Option<u8>,
    pub pending: Option<u64>,
    pub mixer_open: bool,
    pub preview_app: Option<(String, u8)>,
    pub app_icons: std::collections::HashMap<String, rune::Pixels>,
    icon_cache: Option<rune::ImageCache>,
    command: Option<SyncSender<Command>>,
    receiver: Option<Receiver<Event>>,
    visible: Arc<AtomicBool>,
    serial: u64,
}
impl Default for ControlState {
    fn default() -> Self {
        Self {
            active: false,
            snapshot: None,
            notice: None,
            output_picker: false,
            preview_volume: None,
            preview_brightness: None,
            pending: None,
            mixer_open: false,
            preview_app: None,
            app_icons: Default::default(),
            icon_cache: None,
            command: None,
            receiver: None,
            visible: Arc::new(AtomicBool::new(false)),
            serial: 0,
        }
    }
}
impl Drop for ControlState {
    fn drop(&mut self) {
        self.visible.store(false, Ordering::Relaxed);
        if let Some(tx) = &self.command {
            let _ = tx.try_send(Command::Quit);
        }
    }
}
impl ControlState {
    pub fn activate(&mut self, waker: Waker) {
        self.active = true;
        self.visible.store(true, Ordering::Relaxed);
        if self.icon_cache.is_none() {
            self.icon_cache = Some(rune::ImageCache::new(waker.clone()));
        }
        if let Some(tx) = &self.command {
            let _ = tx.try_send(Command::Wake);
            return;
        }
        let (tx, rx) = mpsc::sync_channel(16);
        let (events, receiver) = mpsc::sync_channel(4);
        self.command = Some(tx);
        self.receiver = Some(receiver);
        let visible = self.visible.clone();
        std::thread::spawn(move || run(rx, events, visible, waker));
    }
    pub fn pause(&mut self) {
        self.active = false;
        self.visible.store(false, Ordering::Relaxed);
        self.output_picker = false;
        self.preview_volume = None;
        self.preview_brightness = None;
        self.mixer_open = false;
        self.app_icons.clear();
        self.preview_app = None;
        if let Some(tx) = &self.command {
            let _ = tx.try_send(Command::Wake);
        }
    }
    pub fn refresh(&mut self) {
        if let Some(tx) = &self.command {
            let _ = tx.try_send(Command::Refresh);
        }
    }
    pub fn set_mixer(&mut self, open: bool) {
        if let Some(tx) = &self.command {
            if tx.try_send(Command::Mixer(open)).is_err() {
                self.notice = Some("The audio worker is busy. Try again.".into());
                return;
            }
        }
        self.mixer_open = open;
        self.output_picker = false;
        self.preview_app = None;
    }
    pub fn app_volume(&self, id: &str) -> Option<u8> {
        self.preview_app
            .as_ref()
            .filter(|(key, _)| key == id)
            .map(|(_, v)| *v)
            .or_else(|| {
                self.snapshot
                    .as_ref()?
                    .mixer
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| a.volume)
            })
    }
    pub fn commit_app(&mut self, id: &str, value: u8) {
        if let Some(app) = self
            .snapshot
            .as_ref()
            .and_then(|s| s.mixer.iter().find(|a| a.id == id))
        {
            self.apply(Action::AppVolume {
                targets: app.targets.clone(),
                percent: value.min(100),
            });
            if self.pending.is_none() {
                self.preview_app = None;
            }
        }
    }
    pub fn apply(&mut self, action: Action) {
        if !self.active || self.pending.is_some() {
            return;
        }
        let Some(tx) = &self.command else {
            return;
        };
        self.serial = self.serial.wrapping_add(1);
        match tx.try_send(Command::Apply(self.serial, action)) {
            Ok(()) => {
                self.pending = Some(self.serial);
                self.notice = None;
            }
            Err(_) => self.notice = Some("The control worker is busy. Try again.".into()),
        }
    }
    pub fn volume(&self) -> Option<u8> {
        self.preview_volume
            .or_else(|| self.snapshot.as_ref()?.audio.as_ref().map(|a| a.volume))
    }
    pub fn brightness(&self) -> Option<u8> {
        self.preview_brightness.or_else(|| {
            self.snapshot
                .as_ref()?
                .brightness
                .first()
                .map(|b| b.percent)
        })
    }
    pub fn commit_volume(&mut self, value: u8) {
        if let Some(audio) = self.snapshot.as_ref().and_then(|s| s.audio.as_ref()) {
            self.apply(Action::Volume {
                device: audio.id.clone(),
                percent: value.min(100),
            });
        }
    }
    pub fn commit_brightness(&mut self, value: u8) {
        if let Some(display) = self.snapshot.as_ref().and_then(|s| s.brightness.first()) {
            self.apply(Action::Brightness {
                display: display.id.clone(),
                percent: value.clamp(1, 100),
            });
        }
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(e)) => e,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.receiver = None;
                    self.command = None;
                    self.pending = None;
                    self.notice.get_or_insert_with(|| {
                        "Control Center stopped. Open it again to reconnect.".into()
                    });
                    return true;
                }
                _ => return changed,
            };
            changed = true;
            match event {
                Event::Update(snapshot, result) => {
                    self.snapshot = Some(snapshot);
                    if let Some((serial, result)) = result {
                        if self.pending == Some(serial) {
                            self.pending = None;
                            self.preview_volume = None;
                            self.preview_brightness = None;
                            self.preview_app = None;
                        }
                        if let Err(e) = result {
                            self.notice = Some(e);
                        }
                    }
                }
                Event::Failed(e) => {
                    self.notice = Some(e);
                    self.pending = None;
                }
                Event::Levels(levels) => {
                    if self.active && self.mixer_open {
                        if let Some(snapshot) = &mut self.snapshot {
                            for (id, peak) in levels {
                                if let Some(a) = snapshot.mixer.iter_mut().find(|a| a.id == id) {
                                    a.peak = peak;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(snapshot) = &self.snapshot {
                self.app_icons
                    .retain(|id, _| snapshot.mixer.iter().any(|a| &a.id == id));
                if let Some(cache) = &self.icon_cache {
                    if self.mixer_open && self.active {
                        for app in &snapshot.mixer {
                            if let Some(rgba) = &app.icon {
                                self.app_icons.entry(app.id.clone()).or_insert_with(|| {
                                    let p = rune::Pixels::new();
                                    cache.rgba_into(&p, 48, 48, rgba.clone());
                                    p
                                });
                            }
                        }
                    }
                }
                if self
                    .preview_app
                    .as_ref()
                    .is_some_and(|(id, _)| !snapshot.mixer.iter().any(|a| &a.id == id))
                {
                    self.preview_app = None;
                }
            }
        }
    }
}
fn run(
    commands: Receiver<Command>,
    events: SyncSender<Event>,
    visible: Arc<AtomicBool>,
    waker: Waker,
) {
    #[cfg(windows)]
    let backend = match native::Backend::new() {
        Ok(b) => b,
        Err(e) => {
            let _ = events.send(Event::Failed(e));
            waker();
            return;
        }
    };
    #[cfg(windows)]
    run_backend(commands, events, visible, waker, backend);
    #[cfg(not(windows))]
    {
        let _ = (commands, visible);
        let _ = events.send(Event::Failed("Control Center requires Windows.".into()));
        waker();
    }
}
trait WorkerBackend {
    fn read(&mut self) -> Snapshot;
    fn apply(&mut self, action: Action) -> Result<(), String>;
    fn refresh(&mut self);
    fn mixer(&mut self, _open: bool) {}
    fn levels(&mut self) -> Vec<(String, Option<f32>)> {
        vec![]
    }
}
#[cfg(windows)]
impl WorkerBackend for native::Backend {
    fn read(&mut self) -> Snapshot {
        native::Backend::read(self)
    }
    fn apply(&mut self, action: Action) -> Result<(), String> {
        native::Backend::apply(self, action)
    }
    fn refresh(&mut self) {
        native::Backend::refresh(self);
    }
    fn mixer(&mut self, open: bool) {
        native::Backend::mixer(self, open);
    }
    fn levels(&mut self) -> Vec<(String, Option<f32>)> {
        native::Backend::levels(self)
    }
}
fn run_backend(
    commands: Receiver<Command>,
    events: SyncSender<Event>,
    visible: Arc<AtomicBool>,
    waker: Waker,
    mut backend: impl WorkerBackend,
) {
    let mut read_now = true;
    let mut mixer = false;
    let mut full_read = std::time::Instant::now();
    let mut last_levels = Vec::new();
    loop {
        if read_now && visible.load(Ordering::Relaxed) {
            let snapshot = backend.read();
            if events.send(Event::Update(snapshot, None)).is_err() {
                return;
            }
            waker();
            full_read = std::time::Instant::now();
        }
        let command = if visible.load(Ordering::Relaxed) {
            match commands.recv_timeout(if mixer {
                Duration::from_millis(125)
            } else {
                Duration::from_secs(2)
            }) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        } else {
            match commands.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        };
        read_now = full_read.elapsed() >= Duration::from_secs(2);
        match command {
            Some(Command::Quit) => return,
            Some(Command::Apply(serial, action)) => {
                let result = backend.apply(action);
                let snapshot = backend.read();
                if events
                    .send(Event::Update(snapshot, Some((serial, result))))
                    .is_err()
                {
                    return;
                }
                waker();
                full_read = std::time::Instant::now();
                read_now = false;
            }
            Some(Command::Refresh) => {
                backend.refresh();
                backend.mixer(mixer);
                read_now = true;
            }
            Some(Command::Mixer(open)) => {
                mixer = open && visible.load(Ordering::Relaxed);
                backend.mixer(mixer);
                last_levels.clear();
                read_now = true;
            }
            Some(Command::Wake) => {
                if !visible.load(Ordering::Relaxed) {
                    mixer = false;
                    backend.mixer(false);
                }
                read_now = true;
            }
            None if mixer && visible.load(Ordering::Relaxed) => {
                let levels = backend.levels();
                if levels != last_levels {
                    if events.try_send(Event::Levels(levels.clone())).is_ok() {
                        last_levels = levels;
                        waker();
                    }
                }
            }
            _ => {}
        }
    }
}
