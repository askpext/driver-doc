//! Opt-in, short-lived LAN companion. Only explicitly shared items cross the boundary.
use rune::{Pixels, TextEdit, Waker};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    net::IpAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::Instant,
};
mod http;
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
mod server;
#[cfg(test)]
mod tests;
pub const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;
pub const CHUNK: usize = 1024 * 1024;
pub const MAX_TEXT: usize = 16 * 1024;
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Message {
    pub id: String,
    pub text: String,
    pub from: String,
    pub at: u64,
}
#[derive(Clone)]
pub struct Receipt {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}
#[derive(Clone, Serialize)]
pub struct NoteShare {
    pub id: String,
    pub title: String,
    pub text: String,
    pub revision: u64,
    pub saved: bool,
}
#[derive(Clone)]
pub struct FileOffer {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub file: Arc<Mutex<File>>,
    pub active: Arc<AtomicBool>,
}
#[derive(Clone)]
pub struct Pair {
    pub ip: IpAddr,
    pub name: String,
    pub id: String,
    pub code: String,
    pub expires: Instant,
}
pub struct Peer {
    pub ip: IpAddr,
    pub name: String,
    pub pair_id: String,
    pub token: String,
}
struct Upload {
    file: Option<File>,
    path: PathBuf,
    name: String,
    size: u64,
    done: u64,
    seen: Instant,
}
#[derive(Clone)]
struct UploadSlot {
    inner: Arc<Mutex<Upload>>,
    active: Arc<AtomicBool>,
    size: u64,
}
pub struct Shared {
    pub revision: u64,
    pub ready: bool,
    pub origin: String,
    pub secret: String,
    pub folder: PathBuf,
    pub pending: Option<Pair>,
    pub peer: Option<Peer>,
    pub files: Vec<FileOffer>,
    pub notes: Vec<NoteShare>,
    pub messages: Vec<Message>,
    pub receipts: Vec<Receipt>,
    uploads: BTreeMap<String, UploadSlot>,
    pub error: Option<String>,
    pub received: u64,
    pub stop: Arc<AtomicBool>,
    pub visible: Arc<AtomicBool>,
}
impl Shared {
    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}
enum Control {
    ShareFile(PathBuf),
}
struct EditRequest {
    id: String,
    base: u64,
    text: String,
    reply: SyncSender<EditReply>,
    cancel: Arc<AtomicBool>,
}
#[derive(Clone, Serialize)]
struct EditReply {
    status: u16,
    note: Option<NoteShare>,
    error: Option<String>,
}
struct PendingEdit {
    id: String,
    revision: u64,
    reply: SyncSender<EditReply>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
struct Session {
    shared: Arc<Mutex<Shared>>,
    control: SyncSender<Control>,
    edits: Receiver<EditRequest>,
    thread: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
#[derive(Clone, Default)]
pub struct View {
    pub ready: bool,
    pub origin: String,
    pub url: String,
    pub folder: PathBuf,
    pub pending: Option<Pair>,
    pub peer: Option<String>,
    pub files: Vec<(String, String, u64)>,
    pub notes: Vec<(String, String, bool)>,
    pub messages: Vec<Message>,
    pub receipts: Vec<Receipt>,
    pub progress: Vec<(String, u64, u64)>,
    pub error: Option<String>,
}
pub struct Pocket {
    pub import_text: Option<String>,
    pub address: TextEdit,
    pub destination: TextEdit,
    pub compose: TextEdit,
    pub file_path: TextEdit,
    pub options: bool,
    pub note_picker: bool,
    pub starting: bool,
    pub view: View,
    pub notice: Option<String>,
    pub qr: Option<Pixels>,
    session: Option<Session>,
    pending_edits: Vec<PendingEdit>,
    seen: u64,
    qr_url: String,
}
impl Default for Pocket {
    fn default() -> Self {
        Self {
            import_text: None,
            address: TextEdit::new(""),
            destination: TextEdit::new(""),
            compose: TextEdit::new(""),
            file_path: TextEdit::new(""),
            options: false,
            note_picker: false,
            starting: false,
            view: View::default(),
            notice: None,
            qr: None,
            session: None,
            pending_edits: vec![],
            seen: 0,
            qr_url: String::new(),
        }
    }
}
impl Pocket {
    #[cfg(test)]
    pub(crate) fn preview(view: View) -> Self {
        let mut p = Self::default();
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(Shared {
            revision: 1,
            ready: view.ready,
            origin: view.origin.clone(),
            secret: String::new(),
            folder: view.folder.clone(),
            pending: view.pending.clone(),
            peer: None,
            files: vec![],
            notes: vec![],
            messages: vec![],
            receipts: vec![],
            uploads: BTreeMap::new(),
            error: None,
            received: 0,
            stop: stop.clone(),
            visible: Arc::new(AtomicBool::new(false)),
        }));
        let (control, _) = mpsc::sync_channel(16);
        let (_, edits) = mpsc::sync_channel(4);
        p.session = Some(Session {
            shared,
            control,
            edits,
            thread: None,
            stop,
        });
        if view.ready {
            p.qr = qr(&view.url).ok();
        }
        p.view = view;
        p
    }
    pub fn running(&self) -> bool {
        self.session.is_some()
    }
    pub fn show(&self) {
        if let Some(s) = &self.session {
            if let Ok(g) = s.shared.lock() {
                g.visible.store(true, Ordering::Relaxed);
            }
        }
    }
    pub fn hide(&self) {
        if let Some(s) = &self.session {
            if let Ok(g) = s.shared.lock() {
                g.visible.store(false, Ordering::Relaxed);
            }
        }
    }
    pub fn start(&mut self, waker: Waker) {
        if self.running() {
            return;
        }
        self.notice = None;
        self.starting = true;
        self.seen = 0;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(Shared {
            revision: 1,
            ready: false,
            origin: String::new(),
            secret: String::new(),
            folder: PathBuf::new(),
            pending: None,
            peer: None,
            files: vec![],
            notes: vec![],
            messages: vec![],
            receipts: vec![],
            uploads: BTreeMap::new(),
            error: None,
            received: 0,
            stop: stop.clone(),
            visible: Arc::new(AtomicBool::new(true)),
        }));
        let (tx, rx) = mpsc::sync_channel(16);
        let (edits, receiver) = mpsc::sync_channel(4);
        let state = shared.clone();
        let address = self.address.text.trim().to_owned();
        let folder = self.destination.text.trim().trim_matches('"').to_owned();
        let thread =
            std::thread::spawn(move || server::run(address, folder, state, rx, edits, waker));
        self.session = Some(Session {
            shared,
            control: tx,
            edits: receiver,
            thread: Some(thread),
            stop,
        });
    }
    pub fn stop(&mut self) {
        self.import_text = None;
        self.session.take();
        self.pending_edits.clear();
        self.view = View::default();
        self.qr = None;
        self.qr_url.clear();
        self.starting = false;
        self.note_picker = false;
    }
    pub fn approve(&mut self, allow: bool) {
        if let Some(s) = &self.session {
            if let Ok(mut g) = s.shared.lock() {
                if let Some(p) = g.pending.take() {
                    if allow && p.expires > Instant::now() {
                        match token() {
                            Ok(key) => {
                                g.peer = Some(Peer {
                                    ip: p.ip,
                                    name: p.name,
                                    pair_id: p.id,
                                    token: key,
                                })
                            }
                            Err(e) => g.error = Some(e),
                        }
                    }
                    if !allow {
                        match token() {
                            Ok(secret) => g.secret = secret,
                            Err(e) => g.error = Some(e),
                        }
                    }
                }
                g.touch();
            }
        }
    }
    pub fn share_file(&mut self, path: PathBuf) {
        if let Some(s) = &self.session {
            if s.control.try_send(Control::ShareFile(path)).is_err() {
                self.notice = Some("Pocket is busy. Try sharing again.".into());
            }
        } else {
            self.notice = Some("Enable Pocket first.".into());
        }
    }
    pub fn send_text(&mut self) {
        let text = self.compose.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if text.len() > MAX_TEXT {
            self.notice = Some("Keep each text message under 16 KiB.".into());
            return;
        }
        if let Some(s) = &self.session {
            if let Ok(mut g) = s.shared.lock() {
                match token() {
                    Ok(id) => {
                        push_message(
                            &mut g,
                            Message {
                                id,
                                text,
                                from: "PC".into(),
                                at: crate::notes::now(),
                            },
                        );
                        self.compose = TextEdit::new("");
                    }
                    Err(e) => self.notice = Some(e),
                }
            }
        }
    }
    pub fn share_note(&mut self, n: &crate::notes::Note, saved: bool) {
        if n.trashed {
            return;
        }
        if let Some(s) = &self.session {
            if let Ok(mut g) = s.shared.lock() {
                if g.notes.iter().any(|m| m.id == n.id) {
                    return;
                }
                if g.notes.len() >= 8 {
                    self.notice = Some("Share up to eight notes at a time.".into());
                    return;
                }
                g.notes.push(NoteShare {
                    id: n.id.clone(),
                    title: n.title(),
                    text: n.text.clone(),
                    revision: n.revision,
                    saved,
                });
                g.touch();
            }
        }
    }
    pub fn unshare_file(&mut self, id: &str) {
        if let Some(s) = &self.session {
            if let Ok(mut g) = s.shared.lock() {
                for f in g.files.iter().filter(|f| f.id == id) {
                    f.active.store(false, Ordering::Relaxed);
                }
                g.files.retain(|f| f.id != id);
                g.touch();
            }
        }
    }
    pub fn unshare_note(&mut self, id: &str) {
        if let Some(s) = &self.session {
            if let Ok(mut g) = s.shared.lock() {
                g.notes.retain(|n| n.id != id);
                g.touch();
            }
        }
    }
    pub fn poll(&mut self, notes: &mut crate::notes::Notes) -> bool {
        if notes.loaded {
            if let Some(text) = self.import_text.take() {
                self.notice = Some(match notes.import_text(text) {
                    Ok(()) => "Added to Notes; saving locally.".into(),
                    Err(e) => e,
                });
            }
        }
        let Some(s) = &self.session else {
            return false;
        };
        let mut changed = false;
        for request in s.edits.try_iter() {
            if request.cancel.load(Ordering::Relaxed) {
                continue;
            }
            let shared = s
                .shared
                .lock()
                .ok()
                .is_some_and(|g| g.notes.iter().any(|n| n.id == request.id));
            let result = if shared {
                notes.apply_remote(&request.id, request.base, request.text)
            } else {
                Err("This note is no longer shared.".into())
            };
            match result {
                Ok(revision) => self.pending_edits.push(PendingEdit {
                    id: request.id,
                    revision,
                    reply: request.reply,
                    cancel: request.cancel,
                    started: Instant::now(),
                }),
                Err(e) => {
                    let _ = request.reply.try_send(EditReply {
                        status: 409,
                        note: None,
                        error: Some(e),
                    });
                }
            }
            changed = true;
        }
        if let Ok(mut g) = s.shared.lock() {
            let mut edited = false;
            let before = g.notes.len();
            g.notes.retain(|n| {
                notes
                    .notes
                    .iter()
                    .any(|real| real.id == n.id && !real.trashed)
            });
            edited |= before != g.notes.len();
            for n in &mut g.notes {
                if let Some(real) = notes.notes.iter().find(|real| real.id == n.id) {
                    let saved = !notes.dirty.contains(&real.id) && !notes.failed.contains(&real.id);
                    if n.revision != real.revision || n.saved != saved {
                        *n = NoteShare {
                            id: real.id.clone(),
                            title: real.title(),
                            text: real.text.clone(),
                            revision: real.revision,
                            saved,
                        };
                        edited = true;
                    }
                }
            }
            if edited {
                g.touch();
            }
            self.pending_edits.retain(|p| {
                if p.cancel.load(Ordering::Relaxed) {
                    return false;
                }
                let note = g.notes.iter().find(|n| n.id == p.id);
                let reply = if notes.failed.contains(&p.id) {
                    Some(EditReply {
                        status: 507,
                        note: None,
                        error: Some(
                            "PC could not save the note. Keep your phone draft and check the PC."
                                .into(),
                        ),
                    })
                } else if let Some(n) = note.filter(|n| n.revision >= p.revision && n.saved) {
                    Some(EditReply {
                        status: 200,
                        note: Some(n.clone()),
                        error: None,
                    })
                } else if note.is_none() || p.started.elapsed().as_secs() > 12 {
                    Some(EditReply {
                        status: 409,
                        note: None,
                        error: Some(
                            "Save was not confirmed. Keep your draft and reload before retrying."
                                .into(),
                        ),
                    })
                } else {
                    None
                };
                if let Some(reply) = reply {
                    let _ = p.reply.try_send(reply);
                    false
                } else {
                    true
                }
            });
            if g.revision != self.seen {
                self.seen = g.revision;
                self.starting = !g.ready && !s.stop.load(Ordering::Relaxed);
                self.view = View {
                    ready: g.ready,
                    origin: g.origin.clone(),
                    url: format!("{}/#key={}", g.origin, g.secret),
                    folder: g.folder.clone(),
                    pending: g.pending.clone(),
                    peer: g.peer.as_ref().map(|p| p.name.clone()),
                    files: g
                        .files
                        .iter()
                        .map(|f| (f.id.clone(), f.name.clone(), f.size))
                        .collect(),
                    notes: g
                        .notes
                        .iter()
                        .map(|n| (n.id.clone(), n.title.clone(), n.saved))
                        .collect(),
                    messages: g.messages.clone(),
                    receipts: g.receipts.clone(),
                    progress: g
                        .uploads
                        .values()
                        .filter_map(|u| {
                            u.inner
                                .try_lock()
                                .ok()
                                .map(|u| (u.name.clone(), u.done, u.size))
                        })
                        .collect(),
                    error: g.error.clone(),
                };
                changed = true;
            }
        }
        if self.view.ready && self.view.peer.is_none() && self.qr_url != self.view.url {
            self.qr = qr(&self.view.url).ok();
            self.qr_url = self.view.url.clone();
        }
        if s.stop.load(Ordering::Relaxed) {
            let error = self
                .view
                .error
                .clone()
                .unwrap_or_else(|| "Pocket session ended. Enable it again to pair.".into());
            self.stop();
            self.notice = Some(error);
            return true;
        }
        changed
    }
}
fn token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| "Windows could not create a pairing key.".to_owned())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn secret_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |v, (a, b)| v | (a ^ b)) == 0
}
fn push_message(g: &mut Shared, m: Message) {
    g.messages.push(m);
    if g.messages.len() > 16 {
        g.messages.remove(0);
    }
    g.touch();
}
fn qr(url: &str) -> Result<Pixels, String> {
    let qr = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| "Pairing link is too long".to_owned())?;
    let side = (qr.size() + 8) * 5;
    let mut rgba = vec![255; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            if qr.get_module(x / 5 - 4, y / 5 - 4) {
                let at = ((y * side + x) * 4) as usize;
                rgba[at..at + 3].fill(0);
            }
        }
    }
    let pixels = Pixels::new();
    pixels.set(side as u32, side as u32, rgba);
    Ok(pixels)
}
