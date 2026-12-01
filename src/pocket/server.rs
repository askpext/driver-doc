use super::http::{Body, Request, Response};
use super::*;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{Seek, SeekFrom, Write},
    net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket},
    time::Duration,
};
const PAGE: &str = include_str!("../../assets/pocket/index.html");
const SCRIPT: &str = include_str!("../../assets/pocket/phone.js");
const STYLE: &str = include_str!("../../assets/pocket/phone.css");
impl Drop for Upload {
    fn drop(&mut self) {
        self.file.take();
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn default_ip() -> Result<Ipv4Addr, String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    socket.connect("192.0.2.1:9").map_err(|e| e.to_string())?;
    match socket.local_addr().map_err(|e| e.to_string())?.ip() {
        IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Ok(ip),
        _ => {
            Err("Connect to Wi-Fi, or enter this computer's local IPv4 address in Options.".into())
        }
    }
}
fn folder(value: &str) -> Result<PathBuf, String> {
    let root = if value.is_empty() {
        let path = crate::downloads::default_folder().join("Pocket");
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        path
    } else {
        let path = PathBuf::from(value);
        if !path.is_absolute() || !path.is_dir() {
            return Err("Choose an existing absolute destination folder.".into());
        }
        path
    };
    fs::canonicalize(root).map_err(|e| e.to_string())
}
pub(super) fn run(
    address: String,
    destination: String,
    shared: Arc<Mutex<Shared>>,
    control: Receiver<Control>,
    edits: SyncSender<EditRequest>,
    waker: Waker,
) {
    let prepared = (|| -> Result<(TcpListener, PathBuf), String> {
        let ip = if address.is_empty() {
            default_ip()?
        } else {
            let ip = address
                .parse::<Ipv4Addr>()
                .map_err(|_| "Use this computer's local IPv4 address.")?;
            if !ip.is_private() && !ip.is_link_local() {
                return Err("Pocket binds only a private local IPv4 address.".into());
            }
            ip
        };
        let listener =
            TcpListener::bind((ip, 0)).map_err(|e| format!("Could not open Pocket: {e}"))?;
        let folder = folder(&destination)?;
        Ok((listener, folder))
    })();
    match prepared {
        Ok((listener, folder)) => serve(listener, folder, shared, control, edits, waker),
        Err(error) => {
            if let Ok(mut g) = shared.lock() {
                g.error = Some(error);
                g.stop.store(true, Ordering::Relaxed);
                g.touch();
            }
            waker();
        }
    }
}
pub(super) fn serve(
    listener: TcpListener,
    folder: PathBuf,
    shared: Arc<Mutex<Shared>>,
    control: Receiver<Control>,
    edits: SyncSender<EditRequest>,
    waker: Waker,
) {
    let initialized = (|| -> Result<Arc<AtomicBool>, String> {
        let origin = format!(
            "http://{}",
            listener.local_addr().map_err(|e| e.to_string())?
        );
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let secret = token()?;
        let mut g = shared.lock().map_err(|_| "Pocket state unavailable")?;
        g.origin = origin;
        g.secret = secret;
        g.folder = folder;
        g.ready = true;
        g.touch();
        Ok(g.stop.clone())
    })();
    let stop = match initialized {
        Ok(s) => s,
        Err(e) => {
            if let Ok(mut g) = shared.lock() {
                g.error = Some(e);
                g.stop.store(true, Ordering::Relaxed);
                g.touch();
            }
            waker();
            return;
        }
    };
    waker();
    let (queue, connections) = mpsc::sync_channel::<TcpStream>(2);
    let connections = Arc::new(Mutex::new(connections));
    let mut workers = Vec::new();
    for _ in 0..2 {
        let connections = connections.clone();
        let state = shared.clone();
        let edits = edits.clone();
        let request_waker = waker.clone();
        let stop = stop.clone();
        workers.push(std::thread::spawn(move || {
            loop {
                let incoming = match connections.lock() {
                    Ok(rx) => rx.recv_timeout(Duration::from_millis(100)),
                    Err(_) => return,
                };
                match incoming {
                    Ok(mut stream) => {
                        let response = match http::read(&mut stream, &stop) {
                            Ok(request) => route(request, &state, &edits, &request_waker),
                            Err(_) => {
                                Response::error(400, "The request was incomplete or unsupported.")
                            }
                        };
                        let _ = http::write(&mut stream, response, &stop);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                    }
                    Err(_) => return,
                }
            }
        }));
    }
    let started = Instant::now();
    let mut last_wake = Instant::now();
    let mut last_revision = 0;
    let mut last_cleanup = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if started.elapsed().as_secs() >= 3600 {
            if let Ok(mut g) = shared.lock() {
                g.error = Some("The one-hour Pocket session ended.".into());
                g.touch();
            }
            stop.store(true, Ordering::Relaxed);
            break;
        }
        for command in control.try_iter() {
            match command {
                Control::ShareFile(path) => {
                    let offer = offer_file(path);
                    if let Ok(mut g) = shared.lock() {
                        match offer {
                            Ok(file) if g.files.len() < 8 => g.files.push(file),
                            Ok(_) => g.error = Some("Share up to eight files at a time.".into()),
                            Err(e) => g.error = Some(e),
                        }
                        g.touch();
                    }
                }
            }
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                if let Err(mpsc::TrySendError::Full(mut stream)) = queue.try_send(stream) {
                    let _ = http::write(
                        &mut stream,
                        Response::error(
                            503,
                            "Pocket is handling another transfer. Try again shortly.",
                        ),
                        &stop,
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(60))
            }
            Err(e) => {
                if let Ok(mut g) = shared.lock() {
                    g.error = Some(format!("Pocket stopped: {e}"));
                    g.touch();
                }
                stop.store(true, Ordering::Relaxed);
            }
        }
        if last_cleanup.elapsed().as_secs() >= 5 {
            if let Ok(mut g) = shared.lock() {
                let before = g.uploads.len();
                g.uploads.retain(|_, u| {
                    let keep = u
                        .inner
                        .try_lock()
                        .map_or(true, |u| u.seen.elapsed().as_secs() < 600);
                    if !keep {
                        u.active.store(false, Ordering::Relaxed);
                    }
                    keep
                });
                if before != g.uploads.len() {
                    g.touch();
                }
                if g.pending
                    .as_ref()
                    .is_some_and(|p| p.expires <= Instant::now())
                {
                    g.pending = None;
                    g.touch();
                }
            }
            last_cleanup = Instant::now();
        }
        if last_wake.elapsed().as_millis() >= 250 {
            if let Ok(g) = shared.lock() {
                if g.revision != last_revision && g.visible.load(Ordering::Relaxed) {
                    last_revision = g.revision;
                    waker();
                }
            }
            last_wake = Instant::now();
        }
    }
    drop(listener);
    drop(queue);
    for thread in workers {
        let _ = thread.join();
    }
    if let Ok(mut g) = shared.lock() {
        for f in &g.files {
            f.active.store(false, Ordering::Relaxed);
        }
        g.files.clear();
        g.notes.clear();
        g.messages.clear();
        g.uploads.clear();
        g.peer = None;
        g.pending = None;
        g.secret.clear();
        g.ready = false;
        g.touch();
    }
    waker();
}
fn offer_file(path: PathBuf) -> Result<FileOffer, String> {
    if !path.is_absolute() {
        return Err("Choose an absolute file path, or share a selected file from Files.".into());
    }
    let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if native::offline_or_link(&meta) {
        return Err(
            "Share a local, downloaded file; links and offline cloud files are skipped.".into(),
        );
    }
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err("Share regular local files up to 2 GiB.".into());
    }
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1);
    }
    let file = open
        .open(&path)
        .map_err(|e| format!("Could not share this file: {e}"))?;
    let actual = file.metadata().map_err(|e| e.to_string())?;
    if !actual.is_file() || actual.len() > MAX_FILE {
        return Err("The file changed before sharing.".into());
    }
    Ok(FileOffer {
        id: token()?,
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        size: actual.len(),
        file: Arc::new(Mutex::new(file)),
        active: Arc::new(AtomicBool::new(true)),
    })
}
fn json_body(r: &Request, limit: usize) -> Result<Value, Response> {
    if r.body.len() > limit {
        return Err(Response::error(413, "Request is too large."));
    }
    if r.headers
        .get("content-type")
        .is_none_or(|s| !s.starts_with("application/json"))
    {
        return Err(Response::error(400, "Expected JSON."));
    }
    serde_json::from_slice(&r.body).map_err(|_| Response::error(400, "Invalid JSON."))
}
fn auth(r: &Request, g: &Shared, download: bool) -> bool {
    let Some(peer) = &g.peer else {
        return false;
    };
    if peer.ip != r.peer {
        return false;
    }
    if let Some(key) = r.headers.get("x-pocket-token") {
        if secret_eq(key, &peer.token) {
            return true;
        }
    }
    download
        && r.headers.get("cookie").is_some_and(|cookies| {
            cookies
                .split(';')
                .filter_map(|c| c.trim().split_once('='))
                .any(|(k, v)| k == "pocket" && secret_eq(v, &peer.token))
        })
}
pub(super) fn route(
    r: Request,
    shared: &Arc<Mutex<Shared>>,
    edits: &SyncSender<EditRequest>,
    waker: &Waker,
) -> Response {
    let mut g = match shared.lock() {
        Ok(g) => g,
        Err(_) => return Response::error(503, "Pocket unavailable."),
    };
    if g.stop.load(Ordering::Relaxed) {
        return Response::error(410, "Pocket is off.");
    }
    if r.headers
        .get("host")
        .is_none_or(|h| Some(h.as_str()) != g.origin.strip_prefix("http://"))
    {
        return Response::error(403, "Use the Pocket address shown on the PC.");
    }
    if r.headers.get("origin").is_some_and(|o| o != &g.origin)
        || r.method != "GET" && r.headers.get("origin") != Some(&g.origin)
    {
        return Response::error(403, "This origin is not allowed.");
    }
    if r.method == "GET" {
        match r.path.as_str() {
            "/" => return Response::bytes(200, "text/html; charset=utf-8", PAGE),
            "/phone.js" => return Response::bytes(200, "text/javascript; charset=utf-8", SCRIPT),
            "/phone.css" => return Response::bytes(200, "text/css; charset=utf-8", STYLE),
            _ => {}
        }
    }
    if r.path == "/api/pair" && r.method == "POST" {
        let value = match json_body(&r, 2048) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let key = value.get("key").and_then(Value::as_str).unwrap_or("");
        if !secret_eq(key, &g.secret) || key.len() != 64 {
            return Response::error(401, "Scan the current QR code on your PC.");
        }
        if g.peer.is_some() {
            return Response::error(
                409,
                "A phone is already paired. Stop Pocket on the PC to start a new session.",
            );
        }
        if let Some(p) = &g.pending {
            if p.expires > Instant::now() {
                return Response::error(429, "A pairing request is already waiting on the PC.");
            }
        }
        let id = match token() {
            Ok(v) => v,
            Err(e) => return Response::error(503, &e),
        };
        let digits = match token() {
            Ok(v) => u32::from_str_radix(&v[..8], 16).unwrap_or(0) % 1_000_000,
            Err(e) => return Response::error(503, &e),
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Phone")
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect::<String>();
        let code = format!("{digits:06}");
        g.pending = Some(Pair {
            ip: r.peer,
            name,
            id: id.clone(),
            code: code.clone(),
            expires: Instant::now() + Duration::from_secs(120),
        });
        g.touch();
        return Response::json(200, json!({"pair":id,"code":code}));
    }
    if r.path == "/api/pair/status" && r.method == "GET" {
        let id = r
            .headers
            .get("x-pocket-pair")
            .map(String::as_str)
            .unwrap_or("");
        if let Some(p) = &g.peer {
            if p.ip == r.peer && secret_eq(&p.pair_id, id) {
                let mut response = Response::json(200, json!({"token":p.token}));
                response.headers.push((
                    "Set-Cookie".into(),
                    format!(
                        "pocket={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=3600",
                        p.token
                    ),
                ));
                return response;
            }
        }
        if g.pending
            .as_ref()
            .is_some_and(|p| p.ip == r.peer && p.expires > Instant::now() && secret_eq(&p.id, id))
        {
            return Response::json(202, json!({"waiting":true}));
        }
        return Response::error(410, "Pairing expired or was declined. Scan again.");
    }
    let download = r.method == "GET" && r.path.starts_with("/api/file/");
    if !auth(&r, &g, download) {
        return Response::error(401, "Pair with this PC first.");
    }
    if r.path == "/api/state" && r.method == "GET" {
        return Response::json(
            200,
            json!({"files":g.files.iter().map(|f|json!({"id":f.id,"name":f.name,"size":f.size})).collect::<Vec<_>>(),"notes":g.notes.iter().map(|n|json!({"id":n.id,"title":n.title,"revision":n.revision,"saved":n.saved})).collect::<Vec<_>>(),"messages":g.messages,"receiveFolder":g.folder.file_name().unwrap_or_default().to_string_lossy(),"chunk":CHUNK,"maxFile":MAX_FILE}),
        );
    }
    if download {
        let id = r.path.trim_start_matches("/api/file/");
        let Some(offer) = g.files.iter().find(|f| f.id == id).cloned() else {
            return Response::error(404, "This file is no longer shared.");
        };
        let range = match r.headers.get("range") {
            None => Some((0, offer.size)),
            Some(value) => parse_range(value, offer.size),
        };
        let Some((start, length)) = range else {
            return Response::error(416, "Unsupported file range.");
        };
        let partial = r.headers.contains_key("range");
        let mut response = Response {
            status: if partial { 206 } else { 200 },
            mime: "application/octet-stream",
            headers: vec![
                (
                    "Content-Disposition".into(),
                    format!(
                        "attachment; filename=\"download.bin\"; filename*=UTF-8''{}",
                        encoded(&offer.name)
                    ),
                ),
                ("Accept-Ranges".into(), "bytes".into()),
            ],
            body: Body::File {
                offer: offer.clone(),
                start,
                length,
            },
        };
        if partial {
            response.headers.push((
                "Content-Range".into(),
                format!("bytes {}-{}/{}", start, start + length - 1, offer.size),
            ));
        }
        return response;
    }
    if let Some(id) = r.path.strip_prefix("/api/note/") {
        let Some(note) = g.notes.iter().find(|n| n.id == id).cloned() else {
            return Response::error(404, "This note is no longer shared.");
        };
        if r.method == "GET" {
            return Response::json(200, json!({"note":note}));
        }
        if r.method == "PUT" {
            let value = match json_body(&r, crate::notes::MAX_TEXT * 6 + 4096) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let Some(text) = value
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= crate::notes::MAX_TEXT)
            else {
                return Response::error(413, "Note text exceeds 128 KiB.");
            };
            let Some(base) = value.get("revision").and_then(Value::as_u64) else {
                return Response::error(400, "Missing note revision.");
            };
            if base != note.revision || !note.saved {
                return Response::error(
                    409,
                    "Note changed on the PC or is still saving. Keep your draft and reload.",
                );
            }
            let (tx, rx) = mpsc::sync_channel(1);
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = g.stop.clone();
            drop(g);
            if edits
                .try_send(EditRequest {
                    id: id.into(),
                    base,
                    text: text.into(),
                    reply: tx,
                    cancel: cancel.clone(),
                })
                .is_err()
            {
                return Response::error(503, "PC is busy. Keep your draft and try again.");
            }
            waker();
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                if stop.load(Ordering::Relaxed) || Instant::now() > deadline {
                    cancel.store(true, Ordering::Relaxed);
                    return Response::error(
                        503,
                        "Save was not confirmed. Keep your draft and check the PC.",
                    );
                }
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(reply) => {
                        return Response::json(
                            reply.status,
                            serde_json::to_value(reply).unwrap_or_default(),
                        );
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => return Response::error(503, "PC did not confirm the note save."),
                }
            }
        }
    }
    if r.path == "/api/text" && r.method == "POST" {
        let value = match json_body(&r, MAX_TEXT * 6 + 1024) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let Some(text) = value
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty() && s.len() <= MAX_TEXT)
        else {
            return Response::error(413, "Send text up to 16 KiB.");
        };
        let id = match token() {
            Ok(id) => id,
            Err(e) => return Response::error(503, &e),
        };
        drop(g);
        if let Ok(mut g) = shared.lock() {
            push_message(
                &mut g,
                Message {
                    id,
                    text: text.into(),
                    from: "Phone".into(),
                    at: crate::notes::now(),
                },
            );
        }
        return Response::json(200, json!({"ok":true}));
    }
    if r.path == "/api/upload" && r.method == "POST" {
        let value = match json_body(&r, 2048) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let Some(size) = value
            .get("size")
            .and_then(Value::as_u64)
            .filter(|s| *s <= MAX_FILE)
        else {
            return Response::error(413, "Files can be up to 2 GiB.");
        };
        let reserved: u64 = g.uploads.values().map(|u| u.size).sum();
        if g.uploads.len() >= 2
            || g.receipts.len() + g.uploads.len() >= 20
            || g.received + reserved + size > 8 * MAX_FILE
        {
            return Response::error(
                429,
                "This session's transfer limit is full. Finish current transfers or start a new session.",
            );
        }
        let name = safe_name(
            value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Pocket file.bin"),
        );
        let id = match token() {
            Ok(id) => id,
            Err(e) => return Response::error(503, &e),
        };
        let path = g.folder.join(format!(".pocket-{id}.part"));
        let upload = UploadSlot {
            size,
            active: Arc::new(AtomicBool::new(true)),
            inner: Arc::new(Mutex::new(Upload {
                file: None,
                path: path.clone(),
                name,
                size,
                done: 0,
                seen: Instant::now(),
            })),
        };
        g.uploads.insert(id.clone(), upload.clone());
        g.touch();
        drop(g);
        let created = (|| -> Result<File, String> {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| e.to_string())?;
            drop(file);
            #[cfg(windows)]
            native::mark(&path)?;
            let mut opts = OpenOptions::new();
            opts.write(true).read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1);
            }
            opts.open(&path).map_err(|e| e.to_string())
        })();
        match created {
            Ok(file) => {
                if let Ok(mut u) = upload.inner.lock() {
                    u.file = Some(file);
                }
                Response::json(200, json!({"id":id,"chunk":CHUNK}))
            }
            Err(e) => {
                if let Ok(mut g) = shared.lock() {
                    g.uploads.remove(&id);
                    g.touch();
                }
                let _ = fs::remove_file(path);
                Response::error(507, &format!("Could not start the transfer: {e}"))
            }
        }
    } else if let Some(rest) = r.path.strip_prefix("/api/upload/") {
        if let Some(id) = rest.strip_suffix("/cancel") {
            if r.method == "POST" {
                if let Some(u) = g.uploads.remove(id) {
                    u.active.store(false, Ordering::Relaxed);
                }
                g.touch();
                return Response::json(200, json!({"ok":true}));
            }
        }
        let (id, finish) = rest
            .strip_suffix("/finish")
            .map(|id| (id, true))
            .unwrap_or((rest, false));
        let Some(upload) = g.uploads.get(id).cloned() else {
            return Response::error(404, "This upload expired. Send the file again.");
        };
        let folder = g.folder.clone();
        let stop = g.stop.clone();
        drop(g);
        let mut u = match upload.inner.lock() {
            Ok(u) => u,
            Err(_) => return Response::error(503, "Upload unavailable."),
        };
        u.seen = Instant::now();
        if !upload.active.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
            return Response::error(410, "Upload stopped.");
        }
        if !finish && r.method == "PUT" {
            let offset = r
                .headers
                .get("x-pocket-offset")
                .and_then(|s| s.parse::<u64>().ok());
            if offset != Some(u.done) {
                return Response::json(
                    409,
                    json!({"error":"Upload offset changed.","offset":u.done}),
                );
            }
            if r.body.is_empty() || u.done + r.body.len() as u64 > u.size {
                return Response::error(400, "Invalid upload chunk.");
            }
            let done = u.done;
            let result = u
                .file
                .as_mut()
                .ok_or_else(|| std::io::Error::other("Upload closed"))
                .and_then(|f| {
                    f.seek(SeekFrom::Start(done))
                        .and_then(|_| f.write_all(&r.body))
                });
            if let Err(e) = result {
                return Response::error(507, &e.to_string());
            }
            u.done += r.body.len() as u64;
            let done = u.done;
            drop(u);
            if let Ok(mut g) = shared.lock() {
                g.touch();
            }
            return Response::json(200, json!({"offset":done}));
        }
        if finish && r.method == "POST" {
            if u.done != u.size {
                return Response::error(409, "The file has not finished uploading.");
            }
            if let Some(file) = u.file.take() {
                if let Err(e) = file.sync_all() {
                    return Response::error(507, &e.to_string());
                }
            }
            if !upload.active.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                return Response::error(410, "Upload stopped.");
            }
            let saved = commit(&u.path, &folder, &u.name);
            match saved {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let size = u.size;
                    u.path = PathBuf::new();
                    drop(u);
                    if let Ok(mut g) = shared.lock() {
                        g.uploads.remove(id);
                        g.received += size;
                        g.receipts.push(Receipt {
                            name: name.clone(),
                            path,
                            bytes: size,
                        });
                        g.touch();
                    }
                    return Response::json(200, json!({"ok":true,"name":name}));
                }
                Err(e) => return Response::error(507, &e),
            }
        }
        Response::error(400, "Unsupported upload action.")
    } else {
        Response::error(404, "Not found.")
    }
}
fn safe_name(name: &str) -> String {
    let name = name.rsplit(['\\', '/']).next().unwrap_or("");
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .scan(0, |n, c| {
            *n += c.len_utf16();
            (*n <= 180).then_some(c)
        })
        .collect();
    let clean = clean.trim_matches([' ', '.']).to_owned();
    if crate::files::valid_name(&clean).is_ok() {
        clean
    } else {
        "Pocket file.bin".into()
    }
}
fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    if size == 0 {
        return None;
    }
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let start = a.parse::<u64>().ok()?;
    let end = if b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    if start <= end && start < size {
        Some((start, end - start + 1))
    } else {
        None
    }
}
fn commit(
    source: &std::path::Path,
    folder: &std::path::Path,
    name: &str,
) -> Result<PathBuf, String> {
    let original = std::path::Path::new(name);
    let stem = original.file_stem().unwrap_or_default().to_string_lossy();
    let ext = original
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for index in 0..1000 {
        let target = folder.join(if index == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({index}){ext}")
        });
        #[cfg(windows)]
        let result = native::rename(source, &target);
        #[cfg(not(windows))]
        let result = fs::hard_link(source, &target).and_then(|_| fs::remove_file(source));
        match result {
            Ok(()) => return Ok(target),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    || matches!(e.raw_os_error(), Some(80 | 183)) =>
            {
                continue;
            }
            Err(e) => return Err(format!("Could not finish the transfer: {e}")),
        }
    }
    Err("Too many files with this name.".into())
}
