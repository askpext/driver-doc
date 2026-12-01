//! Synchronous WinHTTP on bounded streaming workers. TLS verification stays enabled.
use super::*;
use std::{
    ffi::c_void,
    io::{self, Read},
    os::windows::ffi::{OsStrExt, OsStringExt},
    ptr,
};
type Handle = *mut c_void;
// These signatures mirror winhttp.h; keep networking isolated from the Rune/window thread.
#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
    fn WinHttpSetTimeouts(
        handle: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connection: Handle,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetOption(handle: Handle, option: u32, buffer: *const c_void, length: u32) -> i32;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        length: u32,
        optional: *const c_void,
        optional_length: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        level: u32,
        name: *const u16,
        buffer: *mut c_void,
        length: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, length: u32, read: *mut u32) -> i32;
    fn WinHttpCrackUrl(url: *const u16, length: u32, flags: u32, parts: *mut Components) -> i32;
    fn WinHttpTimeToSystemTime(
        value: *const u16,
        time: *mut windows_sys::Win32::Foundation::SYSTEMTIME,
    ) -> i32;
}
#[repr(C)]
struct Components {
    size: u32,
    scheme: *mut u16,
    scheme_len: u32,
    scheme_id: i32,
    host: *mut u16,
    host_len: u32,
    port: u16,
    user: *mut u16,
    user_len: u32,
    password: *mut u16,
    password_len: u32,
    path: *mut u16,
    path_len: u32,
    extra: *mut u16,
    extra_len: u32,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub(super) fn parse(text: &str) -> Result<Url, String> {
    let text = text.trim();
    if text.len() > 16 * 1024 || text.chars().any(char::is_control) {
        return Err("Paste a valid HTTP or HTTPS file link.".into());
    }
    let text = text.split('#').next().unwrap_or(text);
    let buffer = wide(text);
    let mut c = Components {
        size: std::mem::size_of::<Components>() as u32,
        scheme: ptr::null_mut(),
        scheme_len: u32::MAX,
        scheme_id: 0,
        host: ptr::null_mut(),
        host_len: u32::MAX,
        port: 0,
        user: ptr::null_mut(),
        user_len: u32::MAX,
        password: ptr::null_mut(),
        password_len: u32::MAX,
        path: ptr::null_mut(),
        path_len: u32::MAX,
        extra: ptr::null_mut(),
        extra_len: u32::MAX,
    };
    if unsafe { WinHttpCrackUrl(buffer.as_ptr(), (buffer.len() - 1) as u32, 0, &mut c) } == 0 {
        return Err("Paste a valid HTTP or HTTPS file link.".into());
    }
    let take = |p: *const u16, n: u32| -> Result<String, String> {
        if n == 0 {
            return Ok(String::new());
        }
        let offset = (p as usize)
            .checked_sub(buffer.as_ptr() as usize)
            .ok_or("Invalid URL component.")?;
        if !offset.is_multiple_of(2) || offset / 2 + n as usize > buffer.len() - 1 {
            return Err("Invalid URL component.".into());
        }
        Ok(String::from_utf16_lossy(
            &buffer[offset / 2..offset / 2 + n as usize],
        ))
    };
    let scheme = take(c.scheme, c.scheme_len)?.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") || c.host_len == 0 || c.port == 0 {
        return Err("Only direct HTTP and HTTPS file links are supported.".into());
    }
    if c.user_len > 0 || c.password_len > 0 {
        return Err("Links with embedded usernames or passwords are not supported.".into());
    }
    let host = take(c.host, c.host_len)?;
    let path = take(c.path, c.path_len)?;
    let target = format!(
        "{}{}",
        if path.is_empty() { "/" } else { &path },
        take(c.extra, c.extra_len)?
    );
    Ok(Url {
        source: text.to_owned(),
        host,
        target,
        port: c.port,
        secure: scheme == "https",
    })
}
struct Owned(Handle);
impl Owned {
    fn new(handle: Handle) -> Result<Self, String> {
        if handle.is_null() {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
struct Body {
    request: Owned,
    _connection: Owned,
    _session: Owned,
}
impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let mut count = 0;
        let ok = unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len().min(u32::MAX as usize) as u32,
                &mut count,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else if count as usize > buffer.len() {
            Err(io::Error::other("Invalid network read size."))
        } else {
            Ok(count as usize)
        }
    }
}
fn header(request: Handle, name: &str) -> Result<Option<String>, String> {
    let name = wide(name);
    let mut size = 0;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            65535,
            name.as_ptr(),
            ptr::null_mut(),
            &mut size,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        let error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if error == 12150 {
            return Ok(None);
        }
        if error != 122 {
            return Err(format!("Could not read response headers ({error})."));
        }
    }
    if size == 0 {
        return Ok(None);
    }
    if size > 64 * 1024 {
        return Err("A response header is too large.".into());
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2) + 1];
    if unsafe {
        WinHttpQueryHeaders(
            request,
            65535,
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error().to_string());
    }
    let end = buffer.iter().position(|v| *v == 0).unwrap_or(buffer.len());
    let value = String::from_utf16_lossy(&buffer[..end]);
    Ok(Some(value.trim().to_owned()))
}
pub(super) struct Http;
impl Transport for Http {
    fn get(&mut self, url: &Url, range: Option<(u64, &str)>) -> Result<Response, String> {
        let session = Owned::new(unsafe {
            WinHttpOpen(
                wide("DriverDoc/0.1").as_ptr(),
                4,
                ptr::null(),
                ptr::null(),
                0,
            )
        })?;
        if unsafe { WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 5000) } == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        let connection = Owned::new(unsafe {
            WinHttpConnect(session.0, wide(&url.host).as_ptr(), url.port, 0)
        })?;
        let request = Owned::new(unsafe {
            WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(&url.target).as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                if url.secure { 0x00800000 } else { 0 },
            )
        })?;
        let policy = 1u32; // Reject HTTPS -> HTTP redirects; leave certificate checks at Windows defaults.
        if unsafe { WinHttpSetOption(request.0, 88, (&policy as *const u32).cast(), 4) } == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        let mut headers = "Accept-Encoding: identity\r\n".to_owned();
        let no_credentials = 2u32;
        if unsafe { WinHttpSetOption(request.0, 77, (&no_credentials as *const u32).cast(), 4) }
            == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        if let Some((offset, validator)) = range {
            if validator.len() > 2048 || validator.chars().any(char::is_control) {
                return Err("Invalid saved resume validator.".into());
            }
            headers.push_str(&format!(
                "Range: bytes={offset}-\r\nIf-Range: {validator}\r\n"
            ));
        }
        let headers = wide(&headers);
        if unsafe {
            WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                ptr::null(),
                0,
                0,
                0,
            )
        } == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        if unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) } == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        let mut status = 0u32;
        let mut size = 4;
        if unsafe {
            WinHttpQueryHeaders(
                request.0,
                19 | 0x20000000,
                ptr::null(),
                (&mut status as *mut u32).cast(),
                &mut size,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error().to_string());
        }
        let etag = header(request.0, "ETag")?;
        let modified = header(request.0, "Last-Modified")?;
        let date = header(request.0, "Date")?;
        let validator = etag
            .filter(|s| s.starts_with('"') && s.ends_with('"'))
            .or_else(|| {
                modified.filter(|m| {
                    date.as_deref()
                        .and_then(http_date)
                        .zip(http_date(m))
                        .is_some_and(|(d, m)| d >= m + 60)
                })
            })
            .filter(|s| !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control));
        let headers = Headers {
            status,
            length: header(request.0, "Content-Length")?.and_then(|s| s.parse().ok()),
            range: header(request.0, "Content-Range")?,
            validator,
            name: header(request.0, "Content-Disposition")?.and_then(|s| disposition(&s)),
            encoding: header(request.0, "Content-Encoding")?,
            no_ranges: header(request.0, "Accept-Ranges")?
                .is_some_and(|s| s.eq_ignore_ascii_case("none")),
        };
        Ok(Response {
            headers,
            body: Box::new(Body {
                request,
                _connection: connection,
                _session: session,
            }),
        })
    }
}
fn http_date(value: &str) -> Option<u64> {
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    if unsafe { WinHttpTimeToSystemTime(wide(value).as_ptr(), &mut t) } == 0 {
        return None;
    }
    let y = t.wYear as u64;
    let m = t.wMonth as usize;
    if y < 1601 || !(1..=12).contains(&m) || !(1..=31).contains(&t.wDay) {
        return None;
    }
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let months = [31u64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let previous = y - 1;
    let days = previous * 365 + previous / 4 - previous / 100
        + previous / 400
        + months[..m - 1].iter().sum::<u64>()
        + u64::from(leap && m > 2)
        + t.wDay as u64
        - 1;
    Some(days * 86400 + t.wHour as u64 * 3600 + t.wMinute as u64 * 60 + t.wSecond as u64)
}
pub(super) fn folder() -> PathBuf {
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath},
    };
    let mut p = ptr::null_mut();
    if unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, 0, ptr::null_mut(), &mut p) } >= 0
        && !p.is_null()
    {
        let mut n = 0;
        unsafe {
            while *p.add(n) != 0 {
                n += 1;
            }
            let path = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                p, n,
            )));
            CoTaskMemFree(p.cast());
            return path;
        }
    }
    std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads"))
        .unwrap_or_default()
}
pub(super) fn mark(path: &Path) -> Result<(), String> {
    let mut name = path.as_os_str().to_os_string();
    name.push(":Zone.Identifier");
    std::fs::write(PathBuf::from(name), b"[ZoneTransfer]\r\nZoneId=3\r\n").map_err(|_| {
        String::from(
            "Destination cannot store Windows' Internet-zone marker. Choose an NTFS folder.",
        )
    })?;
    let path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    use windows_sys::Win32::Storage::FileSystem::{GetFileAttributesW, SetFileAttributesW};
    let attrs = unsafe { GetFileAttributesW(path.as_ptr()) };
    if attrs != u32::MAX {
        unsafe {
            SetFileAttributesW(path.as_ptr(), attrs | 2);
        }
    }
    Ok(())
}
pub(super) fn unhide(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{GetFileAttributesW, SetFileAttributesW};
    let path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let attrs = unsafe { GetFileAttributesW(path.as_ptr()) };
    if attrs != u32::MAX {
        unsafe {
            SetFileAttributesW(path.as_ptr(), attrs & !2);
        }
    }
}
pub(super) fn rename(from: &Path, to: &Path, replace: bool) -> Result<(), std::io::Error> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let from = from
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let to = to
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), if replace { 1 | 8 } else { 0 }) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
pub(super) fn replace(from: &Path, to: &Path) -> Result<(), String> {
    rename(from, to, true).map_err(|e| e.to_string())
}
pub(super) fn crypt(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Download queue metadata is too large.".into());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("Windows could not protect or unlock the download queue.".into());
        }
        let result = if output.cbData as usize <= 4 * 1024 * 1024 && !output.pbData.is_null() {
            Ok(std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec())
        } else {
            Err("Download queue metadata is too large.".into())
        };
        LocalFree(output.pbData.cast());
        result
    }
}
