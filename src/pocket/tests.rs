use super::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
struct Fixture {
    root: PathBuf,
    pocket: Pocket,
    notes: crate::notes::Notes,
    address: SocketAddr,
    auth: String,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "driverdoc-pocket-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            token().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let folder = root.join("receive");
        fs::create_dir(&folder).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let mut pocket = Pocket::preview(View::default());
        let mut old = pocket.session.take().unwrap();
        let shared = old.shared.clone();
        let (control, rx) = mpsc::sync_channel(16);
        let (edits, receiver) = mpsc::sync_channel(4);
        let state = shared.clone();
        let thread = std::thread::spawn(move || {
            server::serve(listener, folder, state, rx, edits, Arc::new(|| {}))
        });
        old.control = control;
        old.edits = receiver;
        old.thread = Some(thread);
        pocket.session = Some(old);
        let mut notes = crate::notes::Notes::default();
        notes.initialize_at(root.join("notes"), Arc::new(|| {}));
        let mut f = Self {
            root,
            pocket,
            notes,
            address,
            auth: String::new(),
        };
        f.wait(|f| f.pocket.view.ready && f.notes.loaded);
        f
    }
    fn wait(&mut self, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            self.notes.poll();
            self.pocket.poll(&mut self.notes);
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "Pocket operation timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn request(
        &self,
        method: &str,
        path: &str,
        body: Value,
        extra: &[(&str, &str)],
    ) -> (u16, Vec<u8>, String) {
        request(self.address, &self.auth, method, path, body, extra)
    }
    fn pair(&mut self) {
        let key = self
            .pocket
            .session
            .as_ref()
            .unwrap()
            .shared
            .lock()
            .unwrap()
            .secret
            .clone();
        let (status, body, _) = self.request(
            "POST",
            "/api/pair",
            json!({"key":key,"name":"Test phone"}),
            &[],
        );
        assert_eq!(status, 200);
        let value: Value = serde_json::from_slice(&body).unwrap();
        let id = value["pair"].as_str().unwrap();
        assert_eq!(value["code"].as_str().unwrap().len(), 6);
        assert_eq!(
            self.request(
                "GET",
                "/api/pair/status",
                Value::Null,
                &[("X-Pocket-Pair", id)]
            )
            .0,
            202
        );
        self.pocket.approve(true);
        let (status, body, headers) = self.request(
            "GET",
            "/api/pair/status",
            Value::Null,
            &[("X-Pocket-Pair", id)],
        );
        assert_eq!(status, 200);
        assert!(headers.contains("HttpOnly; SameSite=Strict"));
        self.auth = serde_json::from_slice::<Value>(&body).unwrap()["token"]
            .as_str()
            .unwrap()
            .into();
    }
    fn upload(&self, name: &str, data: &[u8]) -> String {
        let (status, body, _) = self.request(
            "POST",
            "/api/upload",
            json!({"name":name,"size":data.len()}),
            &[],
        );
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        let id = serde_json::from_slice::<Value>(&body).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let (status, _, _) = raw(
            self.address,
            &self.auth,
            "PUT",
            &format!("/api/upload/{id}"),
            data,
            &[("X-Pocket-Offset", "0")],
        );
        assert_eq!(status, 200);
        let (status, body, _) =
            self.request("POST", &format!("/api/upload/{id}/finish"), json!({}), &[]);
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice::<Value>(&body).unwrap()["name"]
            .as_str()
            .unwrap()
            .into()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.pocket.stop();
        let notes = std::mem::take(&mut self.notes);
        drop(notes);
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        assert!(self.root.starts_with(temp));
        assert!(
            self.root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("driverdoc-pocket-test-")
        );
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn request(
    addr: SocketAddr,
    auth: &str,
    method: &str,
    path: &str,
    body: Value,
    extra: &[(&str, &str)],
) -> (u16, Vec<u8>, String) {
    let bytes = if body.is_null() {
        vec![]
    } else {
        serde_json::to_vec(&body).unwrap()
    };
    raw(addr, auth, method, path, &bytes, extra)
}
fn raw(
    addr: SocketAddr,
    auth: &str,
    method: &str,
    path: &str,
    body: &[u8],
    extra: &[(&str, &str)],
) -> (u16, Vec<u8>, String) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(7)))
        .unwrap();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if !auth.is_empty() {
        head.push_str(&format!("X-Pocket-Token: {auth}\r\n"));
    }
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let end = bytes.windows(4).position(|s| s == b"\r\n\r\n").unwrap() + 4;
    let headers = String::from_utf8(bytes[..end].to_vec()).unwrap();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    let length = headers
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert_eq!(length, bytes.len() - end);
    (status, bytes[end..].to_vec(), headers)
}
#[test]
fn pairing_requires_pc_approval_origin_and_scoped_authentication() {
    let mut f = Fixture::new();
    assert_eq!(f.request("GET", "/api/state", Value::Null, &[]).0, 401);
    assert_eq!(
        f.request("POST", "/api/pair", json!({"key":"bad"}), &[]).0,
        401
    );
    f.pair();
    let (status, body, headers) = f.request("GET", "/api/state", Value::Null, &[]);
    assert_eq!(status, 200);
    assert!(headers.contains("Cache-Control: no-store"));
    assert!(headers.contains("frame-ancestors 'none'"));
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["files"], json!([]));
    assert!(
        !String::from_utf8(body)
            .unwrap()
            .contains(&f.root.to_string_lossy().to_string())
    );
    assert_eq!(
        f.request("GET", "/api/file/../../outside", Value::Null, &[])
            .0,
        404
    );
    let mut stream = TcpStream::connect(f.address).unwrap();
    write!(stream,"POST /api/text HTTP/1.1\r\nHost: {}\r\nOrigin: http://evil.example\r\nContent-Length: 0\r\n\r\n",f.address).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 403"));
    assert_eq!(
        f.request(
            "POST",
            "/api/text",
            json!({"text":"<script>literal</script>"}),
            &[]
        )
        .0,
        200
    );
    f.pocket.compose = TextEdit::new("A PC link");
    f.pocket.send_text();
    let (_, body, _) = f.request("GET", "/api/state", Value::Null, &[]);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["messages"].as_array().unwrap().len(), 2);
}
#[test]
fn chunked_file_uploads_keep_existing_files_and_cleanup_incomplete_transfers() {
    let mut f = Fixture::new();
    f.pair();
    fs::write(f.root.join("receive/data.txt"), b"existing").unwrap();
    let name = f.upload("../../data.txt", b"hello");
    assert_eq!(name, "data (1).txt");
    let saved = f.root.join("receive").join(&name);
    assert_eq!(fs::read(&saved).unwrap(), b"hello");
    assert_eq!(
        fs::read(f.root.join("receive/data.txt")).unwrap(),
        b"existing"
    );
    #[cfg(windows)]
    {
        let mut ads = saved.as_os_str().to_os_string();
        ads.push(":Zone.Identifier");
        assert!(
            fs::read_to_string(PathBuf::from(ads))
                .unwrap()
                .contains("ZoneId=3")
        );
    }
    let (_, body, _) = f.request(
        "POST",
        "/api/upload",
        json!({"name":"unfinished.bin","size":10}),
        &[],
    );
    let id = serde_json::from_slice::<Value>(&body).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        f.request("POST", &format!("/api/upload/{id}/finish"), json!({}), &[])
            .0,
        409
    );
    assert_eq!(
        raw(
            f.address,
            &f.auth,
            "PUT",
            &format!("/api/upload/{id}"),
            b"abc",
            &[("X-Pocket-Offset", "2")]
        )
        .0,
        409
    );
    let partial = f.root.join("receive").join(format!(".pocket-{id}.part"));
    assert!(partial.exists());
    f.pocket.stop();
    assert!(!partial.exists());
    assert!(saved.exists());
    assert!(TcpStream::connect(f.address).is_err());
}

#[test]
fn multi_chunk_upload_preserves_every_byte_and_bounds_simultaneous_receivers() {
    let mut f = Fixture::new();
    f.pair();
    let data: Vec<u8> = (0..CHUNK * 2 + 777).map(|i| (i % 251) as u8).collect();
    let (status, body, _) = f.request(
        "POST",
        "/api/upload",
        json!({"name":"footage.bin","size":data.len()}),
        &[],
    );
    assert_eq!(status, 200);
    let id = serde_json::from_slice::<Value>(&body).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        f.request(
            "POST",
            "/api/upload",
            json!({"name":"second.bin","size":0}),
            &[]
        )
        .0,
        200
    );
    assert_eq!(
        f.request(
            "POST",
            "/api/upload",
            json!({"name":"third.bin","size":0}),
            &[]
        )
        .0,
        429
    );
    for (index, chunk) in data.chunks(CHUNK).enumerate() {
        let offset = (index * CHUNK).to_string();
        let (status, body, _) = raw(
            f.address,
            &f.auth,
            "PUT",
            &format!("/api/upload/{id}"),
            chunk,
            &[("X-Pocket-Offset", &offset)],
        );
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap()["offset"].as_u64(),
            Some((index * CHUNK + chunk.len()) as u64)
        );
    }
    assert_eq!(
        f.request("POST", &format!("/api/upload/{id}/finish"), json!({}), &[])
            .0,
        200
    );
    assert_eq!(fs::read(f.root.join("receive/footage.bin")).unwrap(), data);
}
#[test]
fn explicit_file_offers_support_ranges_and_revocation_without_directory_access() {
    let mut f = Fixture::new();
    f.pair();
    let path = f.root.join("shared.txt");
    fs::write(&path, b"0123456789").unwrap();
    f.pocket.share_file(path);
    f.wait(|f| f.pocket.view.files.len() == 1);
    let id = f.pocket.view.files[0].0.clone();
    let (status, body, headers) = f.request(
        "GET",
        &format!("/api/file/{id}"),
        Value::Null,
        &[("Range", "bytes=3-6")],
    );
    assert_eq!(status, 206);
    assert_eq!(body, b"3456");
    assert!(headers.contains("Content-Range: bytes 3-6/10"));
    assert!(headers.contains("attachment;"));
    assert_eq!(
        f.request(
            "GET",
            &format!("/api/file/{id}"),
            Value::Null,
            &[("Range", "bytes=999-")]
        )
        .0,
        416
    );
    f.pocket.unshare_file(&id);
    assert_eq!(
        f.request("GET", &format!("/api/file/{id}"), Value::Null, &[])
            .0,
        404
    );
}
#[test]
fn shared_note_updates_wait_for_real_disk_save_and_conflicts_preserve_pc_content() {
    let mut f = Fixture::new();
    f.pair();
    f.notes.create("blank");
    f.notes.editor = TextEdit::new("# Shared note\n\nFirst version");
    f.notes.changed();
    f.notes.save();
    f.wait(|f| f.notes.dirty.is_empty());
    let note = f.notes.current().unwrap().clone();
    f.pocket.share_note(&note, true);
    let address = f.address;
    let auth = f.auth.clone();
    let path = format!("/api/note/{}", note.id);
    let worker = std::thread::spawn(move || {
        request(
            address,
            &auth,
            "PUT",
            &path,
            json!({"revision":note.revision,"text":"# Shared note\n\nEdited on phone"}),
            &[],
        )
    });
    f.wait(|_| worker.is_finished());
    let (status, body, _) = worker.join().unwrap();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(f.notes.current().unwrap().text.contains("Edited on phone"));
    let saved = f
        .root
        .join("notes")
        .join(format!("{}.md", f.notes.current().unwrap().id));
    assert!(
        fs::read_to_string(saved)
            .unwrap()
            .contains("Edited on phone")
    );
    assert_eq!(
        f.request(
            "PUT",
            &format!("/api/note/{}", f.notes.current().unwrap().id),
            json!({"revision":1,"text":"wrong stale body"}),
            &[]
        )
        .0,
        409
    );
    assert!(!f.notes.current().unwrap().text.contains("wrong stale"));
}
#[test]
fn bounded_protocol_rejects_duplicate_lengths_and_oversized_or_encoded_requests() {
    let mut f = Fixture::new();
    f.pair();
    for extra in [
        "Content-Length: 0\r\nContent-Length: 4\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Content-Length: 1048577\r\n",
    ] {
        let mut stream = TcpStream::connect(f.address).unwrap();
        write!(
            stream,
            "POST /api/text HTTP/1.1\r\nHost: {}\r\n{extra}\r\n",
            f.address
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 400"));
    }
    assert_eq!(
        f.request("GET", "/api/file/%2e%2e", Value::Null, &[]).0,
        400
    );
}
#[test]
fn pairing_keys_are_random_and_qr_keeps_credentials_in_fragment() {
    let a = token().unwrap();
    let b = token().unwrap();
    assert_eq!(a.len(), 64);
    assert_ne!(a, b);
    assert!(secret_eq(&a, &a));
    assert!(!secret_eq(&a, &b));
    let url = format!("http://192.168.1.7:12345/#key={a}");
    assert!(!url.split('#').next().unwrap().contains(&a));
    let pixels = qr(&url).unwrap();
    assert!(pixels.size().0 > 100);
}

#[test]
fn declining_pairing_rotates_the_invitation_and_cancel_removes_only_its_owned_partial() {
    let mut f = Fixture::new();
    let old = f
        .pocket
        .session
        .as_ref()
        .unwrap()
        .shared
        .lock()
        .unwrap()
        .secret
        .clone();
    assert_eq!(
        f.request("POST", "/api/pair", json!({"key":old,"name":"Phone"}), &[])
            .0,
        200
    );
    f.pocket.approve(false);
    assert_eq!(
        f.request("POST", "/api/pair", json!({"key":old,"name":"Phone"}), &[])
            .0,
        401
    );
    f.pair();
    let (_, bytes, _) = f.request(
        "POST",
        "/api/upload",
        json!({"name":"cancel.txt","size":5}),
        &[],
    );
    let id = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let partial = f.root.join("receive").join(format!(".pocket-{id}.part"));
    assert!(partial.exists());
    assert_eq!(
        f.request("POST", &format!("/api/upload/{id}/cancel"), json!({}), &[])
            .0,
        200
    );
    assert!(!partial.exists());
    assert_eq!(
        raw(
            f.address,
            &f.auth,
            "PUT",
            &format!("/api/upload/{id}"),
            b"abc",
            &[("X-Pocket-Offset", "0")]
        )
        .0,
        404
    );
}

#[test]
#[ignore = "Temporary loopback browser fixture; run explicitly and stop with artifacts/pocket-browser.stop"]
fn browser_fixture() {
    let mut f = Fixture::new();
    f.notes.create("blank");
    f.notes.editor = TextEdit::new("# Pocket browser note\n\nThis is an isolated test note.");
    f.notes.changed();
    f.notes.save();
    f.wait(|f| f.notes.dirty.is_empty());
    let note = f.notes.current().unwrap().clone();
    f.pocket.share_note(&note, true);
    let file = f.root.join("Pocket sample.txt");
    fs::write(&file, b"A harmless Pocket browser fixture.\n").unwrap();
    f.pocket.share_file(file);
    f.wait(|f| f.pocket.view.files.len() == 1);
    let artifacts = std::env::current_dir().unwrap().join("artifacts");
    let stop = artifacts.join("pocket-browser.stop");
    let _ = fs::remove_file(&stop);
    fs::write(
        artifacts.join("pocket-browser.json"),
        serde_json::to_vec(&json!({"url":f.pocket.view.url})).unwrap(),
    )
    .unwrap();
    let start = Instant::now();
    while start.elapsed().as_secs() < 600 && !stop.exists() {
        f.notes.poll();
        f.pocket.poll(&mut f.notes);
        if f.pocket.view.pending.is_some() {
            f.pocket.approve(true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f.pocket.stop();
    let _ = fs::remove_file(artifacts.join("pocket-browser.json"));
    let _ = fs::remove_file(stop);
}
