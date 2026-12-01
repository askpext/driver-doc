use super::*;
use std::{
    collections::VecDeque,
    io::{self, Cursor, Read},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "driver-doc-downloads-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&p).unwrap();
        Self(std::fs::canonicalize(p).unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn job(folder: &Path) -> Job {
    Job {
        id: "abc-123".into(),
        url: "http://127.0.0.1/file.bin".into(),
        host: "127.0.0.1".into(),
        name: "file.bin".into(),
        folder: folder.to_path_buf(),
        status: Status::Connecting,
        done: 0,
        total: None,
        validator: None,
        restart_only: false,
        saved: None,
        error: None,
        speed: None,
        eta: None,
    }
}
fn response(status: u32, data: &[u8], range: Option<&str>, etag: &str) -> Response {
    Response {
        headers: Headers {
            status,
            length: Some(data.len() as u64),
            range: range.map(str::to_owned),
            validator: Some(etag.into()),
            name: None,
            encoding: None,
            no_ranges: false,
        },
        body: Box::new(Cursor::new(data.to_vec())),
    }
}
struct Mock {
    responses: VecDeque<Response>,
    ranges: Vec<Option<(u64, String)>>,
}
impl Transport for Mock {
    fn get(&mut self, _: &Url, range: Option<(u64, &str)>) -> Result<Response, String> {
        self.ranges.push(range.map(|(n, s)| (n, s.to_owned())));
        self.responses
            .pop_front()
            .ok_or("No fixture response".into())
    }
}
#[test]
fn filenames_stay_within_a_single_windows_component() {
    assert_eq!(sanitize_name("../../CON.exe"), "download.bin");
    assert_eq!(sanitize_name("a:b?.txt"), "a_b_.txt");
    assert_eq!(
        disposition("attachment; filename*=UTF-8''hello%20world.zip"),
        Some("hello world.zip".into())
    );
    assert!(engine::content_range("bytes 5-9/10") == Some((5, 9, 10)));
    assert!(engine::content_range("bytes 4-10/10").is_none());
}
#[cfg(windows)]
#[test]
fn resume_validates_ranges_and_never_overwrites_an_existing_destination() {
    let f = Fixture::new();
    let mut j = job(&f.0);
    j.validator = Some("\"v1\"".into());
    j.total = Some(10);
    std::fs::write(j.part(), b"01234").unwrap();
    std::fs::write(f.0.join("file.bin"), b"existing").unwrap();
    let mut transport = Mock {
        responses: VecDeque::from([response(206, b"56789", Some("bytes 5-9/10"), "\"v1\"")]),
        ranges: vec![],
    };
    let result = engine::download(j, Arc::new(AtomicU8::new(0)), &mut transport, |_| {});
    assert_eq!(result.status, Status::Complete, "{:?}", result.error);
    assert_eq!(transport.ranges, vec![Some((5, "\"v1\"".into()))]);
    assert_eq!(std::fs::read(f.0.join("file.bin")).unwrap(), b"existing");
    assert_eq!(std::fs::read(result.saved.unwrap()).unwrap(), b"0123456789");
}
#[cfg(windows)]
#[test]
fn ignored_range_restarts_and_changed_validator_cannot_append() {
    let f = Fixture::new();
    let mut j = job(&f.0);
    j.validator = Some("\"old\"".into());
    j.total = Some(10);
    std::fs::write(j.part(), b"OLD PREFIX").unwrap();
    let mut transport = Mock {
        responses: VecDeque::from([response(200, b"new", None, "\"new\"")]),
        ranges: vec![],
    };
    let result = engine::download(
        j.clone(),
        Arc::new(AtomicU8::new(0)),
        &mut transport,
        |_| {},
    );
    assert_eq!(result.status, Status::Complete);
    assert_eq!(std::fs::read(result.saved.unwrap()).unwrap(), b"new");
    std::fs::write(j.part(), b"old12").unwrap();
    let mut transport = Mock {
        responses: VecDeque::from([response(206, b"56789", Some("bytes 5-9/10"), "\"new\"")]),
        ranges: vec![],
    };
    let result = engine::download(j, Arc::new(AtomicU8::new(0)), &mut transport, |_| {});
    assert_eq!(result.status, Status::Failed);
    assert!(result.restart_only);
    assert_eq!(std::fs::read(result.part()).unwrap(), b"old12");
}
struct StopReader {
    bytes: Cursor<Vec<u8>>,
    control: Arc<AtomicU8>,
    stop: u8,
}
impl Read for StopReader {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let limit = b.len().min(4096);
        let n = self.bytes.read(&mut b[..limit])?;
        if n > 0 {
            self.control.store(self.stop, Ordering::Relaxed);
        }
        Ok(n)
    }
}
#[cfg(windows)]
#[test]
fn pause_keeps_prefix_cancel_removes_only_its_owned_partial_and_truncation_is_not_committed() {
    let f = Fixture::new();
    let original = job(&f.0);
    let flag = Arc::new(AtomicU8::new(0));
    let mut r = response(200, &vec![5; 8192], None, "\"same\"");
    r.body = Box::new(StopReader {
        bytes: Cursor::new(vec![5; 8192]),
        control: flag.clone(),
        stop: 1,
    });
    let mut transport = Mock {
        responses: VecDeque::from([r]),
        ranges: vec![],
    };
    let paused = engine::download(original.clone(), flag, &mut transport, |_| {});
    assert_eq!(paused.status, Status::Paused);
    assert_eq!(paused.done, 4096);
    assert!(!f.0.join("file.bin").exists());
    let flag = Arc::new(AtomicU8::new(2));
    let mut transport = Mock {
        responses: VecDeque::new(),
        ranges: vec![],
    };
    let cancelled = engine::download(paused, flag, &mut transport, |_| {});
    assert_eq!(cancelled.status, Status::Cancelled);
    assert!(!cancelled.part().exists());
    let mut r = response(200, b"short", None, "\"same\"");
    r.headers.length = Some(100);
    let mut transport = Mock {
        responses: VecDeque::from([r]),
        ranges: vec![],
    };
    let result = engine::download(original, Arc::new(AtomicU8::new(0)), &mut transport, |_| {});
    assert_eq!(result.status, Status::Failed);
    assert!(result.saved.is_none());
    assert!(!f.0.join("file.bin").exists());
}
#[cfg(windows)]
#[test]
fn encrypted_queue_restores_paused_using_actual_partial_size() {
    let f = Fixture::new();
    let mut j = job(&f.0);
    j.status = Status::Downloading;
    j.validator = Some("\"v1\"".into());
    j.done = 1234;
    std::fs::write(j.part(), b"actual bytes").unwrap();
    let path = f.0.join("state.dpapi");
    save(&path, &[j]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("127.0.0.1"));
    let restored = load(&path).unwrap();
    assert_eq!(restored[0].status, Status::Paused);
    assert_eq!(restored[0].done, 12);
}
#[cfg(windows)]
#[test]
fn native_http_download_and_resume_interoperate_with_a_loopback_server() {
    use std::io::Write;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 16 * 1024);
            if stream.read(&mut byte).unwrap() == 0 {
                break;
            }
            request.push(byte[0]);
        }
        let request = String::from_utf8(request).unwrap();
        assert!(request.to_lowercase().contains("range: bytes=5-"));
        assert!(
            request.contains("If-Range: \"native\"")
                || request.to_lowercase().contains("if-range: \"native\"")
        );
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 5\r\nContent-Range: bytes 5-9/10\r\nETag: \"native\"\r\nConnection: close\r\n\r\n56789").unwrap();
    });
    let f = Fixture::new();
    let mut j = job(&f.0);
    j.url = format!("http://{address}/file.bin");
    j.validator = Some("\"native\"".into());
    j.total = Some(10);
    std::fs::write(j.part(), b"01234").unwrap();
    let result = engine::download(j, Arc::new(AtomicU8::new(0)), &mut native::Http, |_| {});
    assert_eq!(result.status, Status::Complete, "{:?}", result.error);
    assert_eq!(std::fs::read(result.saved.unwrap()).unwrap(), b"0123456789");
    server.join().unwrap();
}
#[cfg(windows)]
#[test]
fn coordinator_limits_concurrency_and_queued_cancel_never_creates_a_file() {
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let release = Arc::new(AtomicBool::new(false));
    let stop = release.clone();
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    let server = std::thread::spawn(move || {
        let mut threads = vec![];
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().unwrap();
            let stop = stop.clone();
            let count = count.clone();
            threads.push(std::thread::spawn(move||{socket.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();let mut bytes=Vec::new();let mut b=[0];while !bytes.ends_with(b"\r\n\r\n"){if socket.read(&mut b).unwrap()==0{return;}bytes.push(b[0]);assert!(bytes.len()<16384);}count.fetch_add(1,Ordering::Relaxed);let deadline=Instant::now()+std::time::Duration::from_secs(10);while !stop.load(Ordering::Relaxed)&&Instant::now()<deadline{std::thread::sleep(std::time::Duration::from_millis(10));}let _=socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nETag: \"q\"\r\nConnection: close\r\n\r\ndata");}));
        }
        for thread in threads {
            thread.join().unwrap();
        }
    });
    let f = Fixture::new();
    let path = f.0.join("queue.dpapi");
    let store = path.clone();
    let folder = f.0.clone();
    let (tx, rx) = mpsc::sync_channel(16);
    let (updates, results) = mpsc::sync_channel(2);
    let worker = std::thread::spawn(move || {
        run_queue(
            rx,
            updates,
            Arc::new(|| {}),
            Some(store),
            folder,
            Arc::new(AtomicBool::new(true)),
        )
    });
    for name in ["a.bin", "b.bin", "c.bin"] {
        tx.send(Command::Add {
            url: format!("http://{address}/{name}"),
            folder: f.0.clone(),
        })
        .unwrap();
    }
    let wait = |predicate: &dyn Fn(&[Job]) -> bool| -> Vec<Job> {
        let deadline = Instant::now() + std::time::Duration::from_secs(12);
        loop {
            assert!(Instant::now() < deadline, "queue update timed out");
            if let Ok(update) = results.recv_timeout(std::time::Duration::from_millis(100)) {
                if predicate(&update.jobs) {
                    break update.jobs;
                }
            }
        }
    };
    let jobs = wait(&|jobs| jobs.len() == 3);
    assert_eq!(jobs.iter().filter(|j| j.status.active()).count(), 2);
    assert_eq!(
        jobs.iter().filter(|j| j.status == Status::Queued).count(),
        1
    );
    let queued = jobs.iter().find(|j| j.status == Status::Queued).unwrap();
    let part = queued.part();
    tx.send(Command::Cancel(queued.id.clone())).unwrap();
    wait(&|jobs| jobs.iter().any(|j| j.status == Status::Cancelled));
    assert!(!part.exists());
    release.store(true, Ordering::Relaxed);
    let jobs = wait(&|jobs| jobs.iter().filter(|j| j.status == Status::Complete).count() == 2);
    assert_eq!(connections.load(Ordering::Relaxed), 2);
    assert!(
        jobs.iter()
            .filter_map(|j| j.saved.as_ref())
            .all(|p| p.exists())
    );
    tx.send(Command::Clear).unwrap();
    wait(&|jobs| jobs.is_empty());
    assert!(f.0.join("a.bin").exists());
    assert!(f.0.join("b.bin").exists());
    tx.send(Command::Quit).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    assert!(load(&path).unwrap().is_empty());
}
#[cfg(windows)]
#[test]
fn url_parser_and_zone_marking_reject_bad_input_and_preserve_windows_download_identity() {
    assert!(native::parse("file:///C:/secret.txt").is_err());
    assert!(native::parse("https://user:password@example.com/file").is_err());
    assert!(native::parse("https://example.com/\r\nInjected").is_err());
    let url = native::parse("https://example.com/a%20file.zip?q=1#fragment").unwrap();
    assert_eq!(url.target, "/a%20file.zip?q=1");
    assert_eq!(url.port, 443);
    let f = Fixture::new();
    let j = job(&f.0);
    let mut transport = Mock {
        responses: VecDeque::from([response(200, b"ok", None, "\"mark\"")]),
        ranges: vec![],
    };
    let result = engine::download(j, Arc::new(AtomicU8::new(0)), &mut transport, |_| {});
    assert_eq!(result.status, Status::Complete);
    let file = result.saved.unwrap();
    let mut zone = file.as_os_str().to_os_string();
    zone.push(":Zone.Identifier");
    assert!(
        std::fs::read_to_string(PathBuf::from(zone))
            .unwrap()
            .contains("ZoneId=3")
    );
    use std::os::windows::fs::MetadataExt;
    assert_eq!(std::fs::metadata(file).unwrap().file_attributes() & 2, 0);
}
