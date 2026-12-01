//! Bounded, opt-in clipboard history. Only explicitly pinned items touch disk.
use rune::{ImageCache, Pixels, TextEdit, Waker};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(test)]
mod tests;
pub const MAX_ITEMS: usize = 100;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_IMAGE: usize = 8 * 1024 * 1024;
pub const MAX_TEXT: usize = 256 * 1024;
const EXPIRY: u64 = 24 * 60 * 60;
#[derive(Default)]
struct CaptureCursor {
    enabled: bool,
    sequence: u32,
}
impl CaptureCursor {
    fn set(&mut self, enabled: bool, current: u32) {
        self.enabled = enabled;
        self.sequence = current;
    }
    fn needs_read(&self, current: u32) -> bool {
        self.enabled && self.sequence != current
    }
    fn acknowledge(&mut self, current: u32) {
        self.sequence = current;
    }
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}
impl Content {
    pub fn bytes(&self) -> usize {
        match self {
            Self::Text(t) => t.len(),
            Self::Image { rgba, .. } => rgba.len(),
        }
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::Text(t) => !t.trim().is_empty() && t.len() <= MAX_TEXT && !t.contains('\0'),
            Self::Image {
                width,
                height,
                rgba,
            } => {
                *width > 0
                    && *height > 0
                    && *width <= 8192
                    && *height <= 8192
                    && rgba.len() <= MAX_IMAGE
                    && (*width as usize)
                        .checked_mul(*height as usize)
                        .and_then(|n| n.checked_mul(4))
                        == Some(rgba.len())
            }
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Image { .. } => "Image",
            Self::Text(t)
                if t.trim().starts_with("https://") || t.trim().starts_with("http://") =>
            {
                "Link"
            }
            _ => "Text",
        }
    }
    pub fn preview(&self, limit: usize) -> String {
        match self {
            Self::Text(t) => t.chars().take(limit).collect(),
            Self::Image { width, height, .. } => format!("{width} × {height}"),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u64,
    pub captured: u64,
    pub pinned: bool,
    pub content: Content,
}
#[derive(Default)]
struct History {
    entries: Vec<Arc<Entry>>,
    serial: u64,
}
impl History {
    fn prune(&mut self, time: u64) -> bool {
        let old = self.entries.len();
        self.entries
            .retain(|e| e.pinned || time.saturating_sub(e.captured) < EXPIRY);
        old != self.entries.len()
    }
    fn insert(&mut self, content: Content, time: u64) -> bool {
        if !content.valid() {
            return false;
        }
        self.prune(time);
        if let Some(i) = self.entries.iter().position(|e| e.content == content) {
            let mut entry = self.entries.remove(i);
            Arc::make_mut(&mut entry).captured = time;
            self.entries.insert(0, entry);
            return true;
        }
        while self.entries.len() >= MAX_ITEMS
            || self
                .entries
                .iter()
                .map(|e| e.content.bytes())
                .sum::<usize>()
                + content.bytes()
                > MAX_BYTES
        {
            let Some(i) = self.entries.iter().rposition(|e| !e.pinned) else {
                return false;
            };
            self.entries.remove(i);
        }
        self.serial += 1;
        self.entries.insert(
            0,
            Arc::new(Entry {
                id: self.serial,
                captured: time,
                pinned: false,
                content,
            }),
        );
        true
    }
}
fn encode_pins(history: &History) -> Vec<u8> {
    let pins: Vec<_> = history.entries.iter().filter(|e| e.pinned).collect();
    let mut bytes = b"DDCLIP01".to_vec();
    bytes.extend_from_slice(&(pins.len() as u32).to_le_bytes());
    for e in pins {
        bytes.extend_from_slice(&e.captured.to_le_bytes());
        match &e.content {
            Content::Text(t) => {
                bytes.push(0);
                bytes.extend_from_slice(&(t.len() as u32).to_le_bytes());
                bytes.extend_from_slice(t.as_bytes());
            }
            Content::Image {
                width,
                height,
                rgba,
            } => {
                bytes.push(1);
                bytes.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
                bytes.extend_from_slice(&width.to_le_bytes());
                bytes.extend_from_slice(&height.to_le_bytes());
                bytes.extend_from_slice(rgba);
            }
        }
    }
    bytes
}
fn decode_pins(mut bytes: &[u8]) -> Option<History> {
    fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (part, rest) = bytes.split_at_checked(n)?;
        *bytes = rest;
        Some(part)
    }
    fn number(bytes: &mut &[u8]) -> Option<u32> {
        Some(u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?))
    }
    if take(&mut bytes, 8)? != b"DDCLIP01" {
        return None;
    }
    let count = number(&mut bytes)? as usize;
    if count > MAX_ITEMS {
        return None;
    }
    let mut history = History::default();
    let mut total = 0;
    for _ in 0..count {
        let captured = u64::from_le_bytes(take(&mut bytes, 8)?.try_into().ok()?);
        let kind = take(&mut bytes, 1)?[0];
        let size = number(&mut bytes)? as usize;
        if size > MAX_IMAGE {
            return None;
        }
        total += size;
        if total > MAX_BYTES {
            return None;
        }
        let content = match kind {
            0 => Content::Text(String::from_utf8(take(&mut bytes, size)?.to_vec()).ok()?),
            1 => {
                let width = number(&mut bytes)?;
                let height = number(&mut bytes)?;
                Content::Image {
                    width,
                    height,
                    rgba: take(&mut bytes, size)?.to_vec(),
                }
            }
            _ => return None,
        };
        if !content.valid() {
            return None;
        }
        history.serial += 1;
        history.entries.push(Arc::new(Entry {
            id: history.serial,
            captured,
            pinned: true,
            content,
        }));
    }
    if !bytes.is_empty() {
        return None;
    }
    Some(history)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Pinned,
    Text,
    Images,
}
pub enum Command {
    Capture(bool),
    Copy(u64),
    Pin(u64),
    Remove(u64),
    Clear,
    Quit,
}
struct Update {
    entries: Vec<Arc<Entry>>,
    capturing: bool,
    notice: Option<String>,
}
pub struct ClipboardState {
    pub entries: Vec<Arc<Entry>>,
    pub capturing: bool,
    pub query: TextEdit,
    pub filter: Filter,
    pub selected: Option<u64>,
    pub notice: Option<String>,
    pub busy: bool,
    pub confirm_clear: bool,
    pub thumbnails: HashMap<u64, Pixels>,
    sender: Option<SyncSender<Command>>,
    receiver: Option<Receiver<Update>>,
    cache: Option<ImageCache>,
}
impl Default for ClipboardState {
    fn default() -> Self {
        Self {
            entries: vec![],
            capturing: false,
            query: TextEdit::new(""),
            filter: Filter::All,
            selected: None,
            notice: None,
            busy: false,
            confirm_clear: false,
            thumbnails: HashMap::new(),
            sender: None,
            receiver: None,
            cache: None,
        }
    }
}
impl Drop for ClipboardState {
    fn drop(&mut self) {
        if let Some(tx) = &self.sender {
            let _ = tx.try_send(Command::Quit);
        }
    }
}
impl ClipboardState {
    pub fn initialize(&mut self, waker: Waker) {
        if self.sender.is_some() {
            return;
        }
        let (sender, rx) = mpsc::sync_channel(8);
        let (tx, receiver) = mpsc::sync_channel(2);
        self.cache = Some(ImageCache::new(waker.clone()));
        self.sender = Some(sender);
        self.receiver = Some(receiver);
        std::thread::spawn(move || run(rx, tx, waker));
    }
    pub fn send(&mut self, command: Command) {
        if self.busy {
            return;
        }
        if let Some(tx) = &self.sender {
            match tx.try_send(command) {
                Ok(()) => self.busy = true,
                Err(_) => self.notice = Some("Clipboard worker is busy. Try again.".into()),
            }
        }
    }
    pub fn visible(&self) -> Vec<usize> {
        let query = self.query.text.trim().to_lowercase();
        let mut items: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                (match self.filter {
                    Filter::All => true,
                    Filter::Pinned => e.pinned,
                    Filter::Text => matches!(e.content, Content::Text(_)),
                    Filter::Images => matches!(e.content, Content::Image { .. }),
                }) && (query.is_empty()
                    || match &e.content {
                        Content::Text(t) => t.to_lowercase().contains(&query),
                        _ => e.content.preview(100).contains(&query),
                    })
            })
            .map(|(i, _)| i)
            .collect();
        items.sort_by_key(|&i| !self.entries[i].pinned);
        items
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.receiver {
            while let Ok(update) = rx.try_recv() {
                self.entries = update.entries;
                self.capturing = update.capturing;
                self.notice = update.notice;
                self.busy = false;
                changed = true;
            }
        }
        if changed {
            if !self.entries.iter().any(|e| Some(e.id) == self.selected) {
                self.selected = None;
            }
            self.thumbnails
                .retain(|id, _| self.entries.iter().any(|e| e.id == *id));
            if let Some(cache) = &self.cache {
                for e in &self.entries {
                    if let Content::Image {
                        width,
                        height,
                        rgba,
                    } = &e.content
                    {
                        self.thumbnails.entry(e.id).or_insert_with(|| {
                            let pixels = Pixels::new();
                            // Keep UI previews small independently of the full clipboard payload.
                            let scale =
                                (*width as f32 / 320.0).max(*height as f32 / 180.0).max(1.0);
                            let w = (*width as f32 / scale).max(1.0) as u32;
                            let h = (*height as f32 / scale).max(1.0) as u32;
                            let mut thumb = Vec::with_capacity((w * h * 4) as usize);
                            for y in 0..h {
                                for x in 0..w {
                                    let p = (((y as f32 * scale) as u32).min(*height - 1) * *width
                                        + ((x as f32 * scale) as u32).min(*width - 1))
                                        as usize
                                        * 4;
                                    thumb.extend_from_slice(&rgba[p..p + 4]);
                                }
                            }
                            cache.rgba_into(&pixels, w, h, thumb);
                            pixels
                        });
                    }
                }
            }
        }
        changed
    }
}
fn run(rx: Receiver<Command>, tx: SyncSender<Update>, waker: Waker) {
    #[cfg(windows)]
    {
        native::run(rx, tx, waker);
    }
    #[cfg(not(windows))]
    {
        let _ = (rx, tx, waker);
    }
}
