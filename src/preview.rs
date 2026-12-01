//! On-demand previews: one worker, one document/page, latest request wins.
use rune::{ImageCache, Pixels, TextEdit, Waker};
use std::{
    cell::RefCell,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(test)]
mod tests;
pub const MAX_SIDE: u32 = 1600;
pub const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_PDF_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 512 * 1024;
const MAX_LINES: usize = 20_000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Pdf,
    Text,
    Unsupported,
}
pub fn kind(path: &Path) -> Kind {
    let extension = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "ico" | "heic"
        | "heif" | "avif" => Kind::Image,
        "pdf" => Kind::Pdf,
        "" | "txt" | "md" | "log" | "json" | "jsonl" | "rs" | "toml" | "yaml" | "yml" | "ini"
        | "conf" | "config" | "xml" | "csv" | "ts" | "tsx" | "js" | "jsx" | "css" | "html"
        | "htm" | "svg" | "py" | "c" | "h" | "cpp" | "cs" | "java" | "go" | "sh" | "ps1"
        | "bat" | "sql" | "env" | "gitignore" => Kind::Text,
        _ => Kind::Unsupported,
    }
}
#[derive(Debug)]
pub enum Content {
    Text {
        lines: Vec<String>,
        truncated: bool,
        encoding: &'static str,
    },
    Bitmap {
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        rgba: Vec<u8>,
        pages: u32,
        page: u32,
    },
}
enum Action {
    Open(PathBuf),
    Page(u32),
    Close,
}
struct Request {
    generation: u64,
    action: Action,
}
struct Event {
    generation: u64,
    result: Result<Content, String>,
}
pub struct Preview {
    pub path: Option<PathBuf>,
    pub kind: Kind,
    pub loading: bool,
    pub error: Option<String>,
    pub lines: Arc<Vec<String>>,
    pub truncated: bool,
    pub encoding: &'static str,
    pub query: TextEdit,
    pub pixels: Option<Pixels>,
    pub width: u32,
    pub height: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub page: u32,
    pub pages: u32,
    pub zoom: Option<u16>,
    generation: Arc<AtomicU64>,
    inbox: Arc<Mutex<Option<Request>>>,
    sender: Option<SyncSender<()>>,
    receiver: Option<Receiver<Event>>,
    cache: Option<ImageCache>,
    search: RefCell<Option<(String, Rc<Vec<usize>>)>>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            path: None,
            kind: Kind::Unsupported,
            loading: false,
            error: None,
            lines: Arc::new(vec![]),
            truncated: false,
            encoding: "",
            query: TextEdit::new(""),
            pixels: None,
            width: 0,
            height: 0,
            source_width: 0,
            source_height: 0,
            page: 0,
            pages: 0,
            zoom: None,
            generation: Arc::new(AtomicU64::new(0)),
            inbox: Default::default(),
            sender: None,
            receiver: None,
            cache: None,
            search: Default::default(),
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}
impl Preview {
    fn ensure(&mut self, waker: Waker) {
        if self.sender.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let (events, receiver) = mpsc::sync_channel(2);
        self.sender = Some(tx);
        self.receiver = Some(receiver);
        let inbox = self.inbox.clone();
        let generation = self.generation.clone();
        std::thread::spawn(move || run(rx, events, inbox, generation, waker));
    }
    fn request(&mut self, action: Action) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        *self.inbox.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Request { generation, action });
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(());
        }
    }
    pub fn open(&mut self, path: PathBuf, waker: Waker) {
        self.close();
        self.ensure(waker);
        self.kind = kind(&path);
        self.path = Some(path.clone());
        self.loading = true;
        self.request(Action::Open(path));
    }
    pub fn close(&mut self) {
        self.path = None;
        self.loading = false;
        self.error = None;
        self.lines = Arc::new(vec![]);
        self.pixels = None;
        self.cache = None;
        self.query = TextEdit::new("");
        self.truncated = false;
        self.encoding = "";
        *self.search.borrow_mut() = None;
        self.page = 0;
        self.pages = 0;
        self.zoom = None;
        self.width = 0;
        self.height = 0;
        self.source_width = 0;
        self.source_height = 0;
        self.request(Action::Close);
    }
    pub fn turn(&mut self, next: bool) {
        if self.kind != Kind::Pdf || self.pages == 0 {
            return;
        }
        let page = if next {
            self.page.saturating_add(1).min(self.pages - 1)
        } else {
            self.page.saturating_sub(1)
        };
        if page == self.page {
            return;
        }
        self.page = page;
        self.loading = true;
        self.error = None;
        self.pixels = None;
        self.request(Action::Page(page));
    }
    pub fn zoom(&mut self, increase: bool) {
        self.zoom = Some(match (self.zoom, increase) {
            (None, true) => 100,
            (None, false) => 50,
            (Some(n), true) => n.saturating_add(25).min(300),
            (Some(n), false) => n.saturating_sub(25).max(25),
        });
    }
    pub fn visible_lines(&self) -> Rc<Vec<usize>> {
        let query = self.query.text.trim().to_lowercase();
        let mut cache = self.search.borrow_mut();
        if let Some((old, indices)) = cache.as_ref() {
            if old == &query {
                return indices.clone();
            }
        }
        let indices: Rc<Vec<usize>> = Rc::new(
            self.lines
                .iter()
                .enumerate()
                .filter(|(_, line)| query.is_empty() || line.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect(),
        );
        *cache = Some((query, indices.clone()));
        indices
    }
    pub fn poll(&mut self, waker: Option<Waker>) -> bool {
        let mut changed = false;
        loop {
            let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(event)) => event,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.receiver = None;
                    self.sender = None;
                    if self.path.is_some() {
                        self.loading = false;
                        self.error =
                            Some("Preview stopped. Close and reopen it to try again.".into());
                    }
                    return true;
                }
                _ => return changed,
            };
            if event.generation != self.generation.load(Ordering::Relaxed) || self.path.is_none() {
                continue;
            }
            changed = true;
            self.loading = false;
            match event.result {
                Err(error) => {
                    self.error = Some(error);
                    self.pixels = None;
                }
                Ok(Content::Text {
                    lines,
                    truncated,
                    encoding,
                }) => {
                    self.lines = Arc::new(lines);
                    self.truncated = truncated;
                    self.encoding = encoding;
                    *self.search.borrow_mut() = None;
                }
                Ok(Content::Bitmap {
                    width,
                    height,
                    source_width,
                    source_height,
                    rgba,
                    pages,
                    page,
                }) => {
                    if width == 0
                        || height == 0
                        || width > MAX_SIDE
                        || height > MAX_SIDE
                        || rgba.len() != width as usize * height as usize * 4
                    {
                        self.error = Some("The renderer returned an invalid preview.".into());
                        continue;
                    }
                    self.width = width;
                    self.height = height;
                    self.source_width = source_width;
                    self.source_height = source_height;
                    self.pages = pages;
                    self.page = page;
                    if self.cache.is_none() {
                        if let Some(waker) = waker.clone() {
                            self.cache = Some(ImageCache::new(waker));
                        }
                    }
                    if let Some(cache) = &self.cache {
                        let pixels = Pixels::new();
                        cache.rgba_into(&pixels, width, height, rgba);
                        self.pixels = Some(pixels);
                    }
                }
            }
        }
    }
}
fn check_file(path: &Path) -> Result<std::fs::Metadata, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Could not read this file: {e}"))?;
    if !meta.is_file() {
        return Err("Choose a file to preview.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let flags = meta.file_attributes();
        if flags & (0x1000 | 0x40000 | 0x400000) != 0 {
            return Err("Make this cloud file available offline before previewing it.".into());
        }
    }
    Ok(meta)
}
fn read_text(path: &Path) -> Result<Content, String> {
    check_file(path)?;
    let mut bytes = vec![];
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take((MAX_TEXT_BYTES + 4) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let truncated = bytes.len() > MAX_TEXT_BYTES;
    bytes.truncate(MAX_TEXT_BYTES);
    decode_text(&bytes, truncated)
}
fn decode_text(bytes: &[u8], mut truncated: bool) -> Result<Content, String> {
    let (text, encoding) = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        let units = bytes[2..]
            .chunks_exact(2)
            .map(|v| {
                if little {
                    u16::from_le_bytes([v[0], v[1]])
                } else {
                    u16::from_be_bytes([v[0], v[1]])
                }
            })
            .collect::<Vec<_>>();
        (
            String::from_utf16_lossy(&units),
            if little { "UTF-16 LE" } else { "UTF-16 BE" },
        )
    } else {
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        let valid=match std::str::from_utf8(bytes){Ok(t)=>t,Err(e) if truncated && e.error_len().is_none()=>std::str::from_utf8(&bytes[..e.valid_up_to()]).map_err(|_|"Unsupported text encoding.")?,Err(_)=>return Err("This file is binary or uses an unsupported text encoding. UTF-8 and UTF-16 with a BOM are supported.".into())};
        (valid.to_owned(), "UTF-8")
    };
    if text
        .chars()
        .any(|c| c == '\0' || c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}'))
    {
        return Err("This file contains binary data rather than readable text.".into());
    }
    let mut lines = Vec::new();
    for line in text.lines() {
        if lines.len() >= MAX_LINES {
            truncated = true;
            break;
        }
        let mut chars = line.chars();
        let prefix = chars.by_ref().take(4096).collect::<String>();
        if chars.next().is_some() {
            truncated = true;
        }
        lines.push(prefix);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    Ok(Content::Text {
        lines,
        truncated,
        encoding,
    })
}
fn run(
    rx: Receiver<()>,
    events: SyncSender<Event>,
    inbox: Arc<Mutex<Option<Request>>>,
    generation: Arc<AtomicU64>,
    waker: Waker,
) {
    #[cfg(windows)]
    let mut backend = native::Backend::default();
    while rx.recv().is_ok() {
        let Some(request) = inbox.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            continue;
        };
        if let Action::Close = request.action {
            #[cfg(windows)]
            backend.clear();
            continue;
        }
        let result = match request.action {
            Action::Open(path) => {
                #[cfg(windows)]
                backend.clear();
                match kind(&path) {
                    Kind::Text => read_text(&path),
                    Kind::Unsupported => Err("No preview for this file type yet.".into()),
                    _ => {
                        #[cfg(windows)]
                        {
                            backend.open(&path, &generation, request.generation)
                        }
                        #[cfg(not(windows))]
                        {
                            Err("Image and PDF previews require Windows.".into())
                        }
                    }
                }
            }
            Action::Page(page) => {
                #[cfg(windows)]
                {
                    backend.page(page, &generation, request.generation)
                }
                #[cfg(not(windows))]
                {
                    let _ = page;
                    Err("PDF previews require Windows.".into())
                }
            }
            Action::Close => unreachable!(),
        };
        if generation.load(Ordering::Relaxed) != request.generation {
            continue;
        }
        if events
            .send(Event {
                generation: request.generation,
                result,
            })
            .is_err()
        {
            return;
        }
        waker();
    }
}
