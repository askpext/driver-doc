//! Small HTTP/1.1 subset: fixed lengths, bounded headers/bodies and closed connections.
use super::*;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub peer: IpAddr,
}
pub fn read(stream: &mut TcpStream, stop: &AtomicBool) -> Result<Request, String> {
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_millis(500)))
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut raw = Vec::new();
    let end;
    loop {
        if raw.len() > 8192 {
            return Err("Headers too large".into());
        }
        if let Some(i) = raw.windows(4).position(|s| s == b"\r\n\r\n") {
            end = i + 4;
            break;
        }
        let mut b = [0u8; 1024];
        let n = read_some(stream, &mut b, stop, deadline)?;
        if n == 0 {
            return Err("Incomplete headers".into());
        }
        raw.extend_from_slice(&b[..n]);
    }
    if end > 8192 {
        return Err("Headers too large".into());
    }
    let text = std::str::from_utf8(&raw[..end]).map_err(|_| "Invalid headers")?;
    let mut lines = text.split("\r\n");
    let parts: Vec<_> = lines.next().ok_or("No request")?.split(' ').collect();
    if parts.len() != 3
        || !matches!(parts[0], "GET" | "POST" | "PUT")
        || parts[2] != "HTTP/1.1"
        || !parts[1].starts_with('/')
        || parts[1].len() > 512
        || parts[1].contains(['?', '#', '%', '\\'])
        || !parts[1].is_ascii()
    {
        return Err("Unsupported request".into());
    }
    let method = parts[0].to_owned();
    let path = parts[1].to_owned();
    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        let (key, value) = line.split_once(':').ok_or("Invalid header")?;
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.chars().any(|c| c.is_control() && c != '\t')
        {
            return Err("Invalid header".into());
        }
        let key = key.to_ascii_lowercase();
        if headers.insert(key, value.trim().into()).is_some() {
            return Err("Repeated headers are not supported".into());
        }
    }
    if headers.contains_key("transfer-encoding") || headers.contains_key("expect") {
        return Err("Use a fixed-length request".into());
    }
    let length = match headers.get("content-length") {
        Some(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            s.parse::<usize>().map_err(|_| "Invalid length")?
        }
        Some(_) => return Err("Invalid length".into()),
        None => 0,
    };
    if length > CHUNK || method == "GET" && length != 0 {
        return Err("Request body is too large".into());
    }
    let mut body = raw[end..].to_vec();
    if body.len() > length {
        return Err("Unexpected request data".into());
    }
    while body.len() < length {
        let mut buffer = [0u8; 16 * 1024];
        let want = buffer.len().min(length - body.len());
        let n = read_some(stream, &mut buffer[..want], stop, deadline)?;
        if n == 0 {
            return Err("Incomplete body".into());
        }
        body.extend_from_slice(&buffer[..n]);
    }
    Ok(Request {
        method,
        path,
        headers,
        body,
        peer: stream.peer_addr().map_err(|e| e.to_string())?.ip(),
    })
}
fn read_some(
    stream: &mut TcpStream,
    b: &mut [u8],
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<usize, String> {
    loop {
        if stop.load(Ordering::Relaxed) || Instant::now() > deadline {
            return Err("Request stopped or timed out".into());
        }
        match stream.read(b) {
            Ok(n) => return Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
pub enum Body {
    Bytes(Vec<u8>),
    File {
        offer: FileOffer,
        start: u64,
        length: u64,
    },
}
pub struct Response {
    pub status: u16,
    pub mime: &'static str,
    pub headers: Vec<(String, String)>,
    pub body: Body,
}
impl Response {
    pub fn bytes(status: u16, mime: &'static str, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            mime,
            headers: vec![],
            body: Body::Bytes(bytes.into()),
        }
    }
    pub fn json(status: u16, value: serde_json::Value) -> Self {
        Self::bytes(
            status,
            "application/json; charset=utf-8",
            serde_json::to_vec(&value).unwrap_or_default(),
        )
    }
    pub fn error(status: u16, text: &str) -> Self {
        Self::json(status, serde_json::json!({"error":text}))
    }
}
pub fn write(stream: &mut TcpStream, response: Response, stop: &AtomicBool) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    let length = match &response.body {
        Body::Bytes(v) => v.len() as u64,
        Body::File { length, .. } => *length,
    };
    let reason = match response.status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        410 => "Gone",
        413 => "Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        503 => "Unavailable",
        507 => "Insufficient Storage",
        _ => "Error",
    };
    let mut header = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {length}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' blob: data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'\r\n",
        response.status, response.mime
    );
    for (k, v) in response.headers {
        header.push_str(&format!("{k}: {v}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    match response.body {
        Body::Bytes(bytes) => stream.write_all(&bytes)?,
        Body::File {
            offer,
            start,
            length,
        } => {
            let mut file = offer
                .file
                .lock()
                .map_err(|_| std::io::Error::other("File unavailable"))?;
            file.seek(SeekFrom::Start(start))?;
            let mut left = length;
            let mut buffer = [0u8; 64 * 1024];
            while left > 0 {
                if stop.load(Ordering::Relaxed) || !offer.active.load(Ordering::Relaxed) {
                    return Err(std::io::Error::other("Share stopped"));
                }
                let want = buffer.len().min(left as usize);
                let count = file.read(&mut buffer[..want])?;
                if count == 0 {
                    return Err(std::io::Error::other("File ended early"));
                }
                stream.write_all(&buffer[..count])?;
                left -= count as u64;
            }
        }
    }
    Ok(())
}
