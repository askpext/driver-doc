use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    version: u8,
    port: u16,
    token: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    token: String,
    command: Command,
}

pub struct Server {
    stop: Arc<AtomicBool>,
    address: SocketAddr,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wake the blocking accept, once. Never join a worker on the UI thread.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(30));
    }
}
fn endpoint_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("Local app data is unavailable.")?;
    Ok(PathBuf::from(base)
        .join("DriverDoc")
        .join("agent-endpoint.dpapi"))
}
fn crypt(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        super::secrets::crypt(bytes, protect)
    }
    #[cfg(not(windows))]
    {
        let _ = (bytes, protect);
        Err("Local agent access currently requires Windows.".into())
    }
}
struct Session {
    path: PathBuf,
    _lock: File,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
impl Server {
    pub fn start(waker: rune::Waker) -> Result<(Self, mpsc::Receiver<Request>), String> {
        Self::start_at(endpoint_path()?, waker)
    }
    pub(super) fn start_at(
        path: PathBuf,
        waker: rune::Waker,
    ) -> Result<(Self, mpsc::Receiver<Request>), String> {
        let parent = path.parent().ok_or("Invalid agent endpoint path.")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let lock = options.open(path.with_extension("lock")).map_err(|_| {
            "Agent access is already enabled in another Nook window, or is still stopping."
                .to_string()
        })?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(|_| "Secure randomness is unavailable.")?;
        let token = random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let endpoint = Endpoint {
            version: 1,
            port: address.port(),
            token: token.clone(),
        };
        let sealed = crypt(
            &serde_json::to_vec(&endpoint).map_err(|e| e.to_string())?,
            true,
        )?;
        std::fs::write(&path, sealed).map_err(|e| e.to_string())?;
        let session = Session { path, _lock: lock };
        let (send, receive) = mpsc::sync_channel(8);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        thread::Builder::new().name("nook-agent".into()).spawn(move||{
            let _session=session;
            while !stopping.load(Ordering::Acquire) {
                let Ok((mut stream,peer))=listener.accept() else {break;};
                if stopping.load(Ordering::Acquire){break;}
                if !peer.ip().is_loopback(){continue;}
                let _=stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _=stream.set_write_timeout(Some(Duration::from_secs(2)));
                let reply=serve(&mut stream,&token,&send,&waker,&stopping);
                let wire=match reply {Ok(value)=>json!({"ok":true,"result":value}),Err(error)=>json!({"ok":false,"error":error})};
                let bytes=serde_json::to_vec(&wire).unwrap_or_default();
                if bytes.len()<=MAX_MESSAGE {let _=stream.write_all(&bytes);let _=stream.write_all(b"\n");}
                else {let _=stream.write_all(b"{\"ok\":false,\"error\":\"Response exceeds the automation size limit.\"}\n");}
            }
        }).map_err(|e|e.to_string())?;
        Ok((Self { stop, address }, receive))
    }
}
fn same_token(a: &str, b: &str) -> bool {
    if a.len() != 64 || b.len() != 64 {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |n, (a, b)| n | (a ^ b)) == 0
}
fn serve(
    stream: &mut TcpStream,
    token: &str,
    send: &mpsc::SyncSender<Request>,
    waker: &rune::Waker,
    stop: &AtomicBool,
) -> Reply {
    let mut input = Vec::new();
    BufReader::new(stream)
        .take((MAX_MESSAGE + 1) as u64)
        .read_until(b'\n', &mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > MAX_MESSAGE {
        return Err("Request exceeds the automation size limit.".into());
    }
    let wire: Wire = serde_json::from_slice(&input).map_err(|_| "Invalid automation request.")?;
    if !same_token(&wire.token, token) || stop.load(Ordering::Acquire) {
        return Err("Agent authentication failed.".into());
    }
    let (reply, receive) = mpsc::sync_channel(1);
    let cancelled = Arc::new(AtomicBool::new(false));
    let request = Request {
        command: wire.command,
        reply,
        cancelled: cancelled.clone(),
        deadline: Instant::now() + Duration::from_secs(5),
    };
    send.try_send(request)
        .map_err(|_| "Agent request queue is busy.")?;
    waker();
    match receive.recv_timeout(Duration::from_secs(5)) {
        Ok(reply) => reply,
        Err(_) => {
            cancelled.store(true, Ordering::Release);
            Err("Nook did not answer in time; retry after its window is ready.".into())
        }
    }
}
pub fn call(command: Command) -> Reply {
    call_at(&endpoint_path()?, command)
}
fn call_at(path: &Path, command: Command) -> Reply {
    let mut sealed = Vec::new();
    File::open(path)
        .map_err(|_| "Agent access is off. Open Nook's Agent access panel and enable it first.")?
        .take(8193)
        .read_to_end(&mut sealed)
        .map_err(|e| e.to_string())?;
    let endpoint: Endpoint = serde_json::from_slice(&crypt(&sealed, false)?)
        .map_err(|_| "Invalid agent endpoint metadata.")?;
    if endpoint.version != 1 || endpoint.port == 0 || endpoint.token.len() != 64 {
        return Err("Unsupported agent endpoint metadata.".into());
    }
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1))
        .map_err(|_| "Agent endpoint is unavailable. Re-enable Agent access in Nook.")?;
    stream
        .set_read_timeout(Some(Duration::from_secs(7)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&Wire {
        token: endpoint.token,
        command,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_MESSAGE {
        return Err("Request exceeds the automation size limit.".into());
    }
    stream
        .write_all(&bytes)
        .and_then(|_| stream.write_all(b"\n"))
        .map_err(|e| e.to_string())?;
    let mut input = Vec::new();
    BufReader::new(stream)
        .take((MAX_MESSAGE + 1) as u64)
        .read_until(b'\n', &mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > MAX_MESSAGE {
        return Err("Response exceeds the automation size limit.".into());
    }
    let response: Value =
        serde_json::from_slice(&input).map_err(|_| "Nook returned an invalid response.")?;
    if response["ok"] == true {
        Ok(response["result"].clone())
    } else {
        Err(response["error"]
            .as_str()
            .unwrap_or("Agent request failed.")
            .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_require_exact_length_and_value() {
        let token = "a".repeat(64);
        assert!(same_token(&token, &token));
        assert!(!same_token(&token, &"b".repeat(64)));
        assert!(!same_token(&token, ""));
    }
    #[cfg(windows)]
    #[test]
    fn bridge_authentication_roundtrip_single_instance_and_shutdown() {
        let root = std::env::temp_dir().join(format!(
            "nook-agent-test-{}-{}",
            std::process::id(),
            crate::clipboard::now()
        ));
        let path = root.join("endpoint");
        let (server, requests) = Server::start_at(path.clone(), Arc::new(|| {})).unwrap();
        assert!(Server::start_at(path.clone(), Arc::new(|| {})).is_err());
        let sealed = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("token"));
        let ep: Endpoint = serde_json::from_slice(&crypt(&sealed, false).unwrap()).unwrap();
        let endpoint = path.clone();
        let client = thread::spawn(move || call_at(&endpoint, Command::Status));
        let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        request.send(Ok(json!({"test":true})));
        assert_eq!(client.join().unwrap().unwrap()["test"], true);
        let mut bad = TcpStream::connect((Ipv4Addr::LOCALHOST, ep.port)).unwrap();
        bad.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        writeln!(
            bad,
            "{{\"token\":\"{}\",\"command\":{{\"op\":\"status\"}}}}",
            "0".repeat(64)
        )
        .unwrap();
        let mut text = String::new();
        BufReader::new(bad).read_line(&mut text).unwrap();
        assert!(text.contains("authentication failed"));
        assert!(requests.try_recv().is_err());
        drop(server);
        let until = Instant::now() + Duration::from_secs(3);
        while path.exists() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!path.exists());
        let _ = std::fs::remove_file(path.with_extension("lock"));
        let _ = std::fs::remove_dir(root);
    }
}
