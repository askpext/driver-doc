use super::*;
use std::{path::PathBuf, ptr};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND, LocalFree},
    Security::Cryptography::*,
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};
const CF_TEXT: u32 = 13;
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
const DISK_LIMIT: u64 = 48 * 1024 * 1024;
struct Board {
    window: HWND,
}
impl Board {
    fn open() -> Result<Self, String> {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        // SAFETY: built-in class, worker-owned message-only clipboard owner.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if window.is_null() {
            return Err("Could not open the clipboard owner.".into());
        }
        for _ in 0..4 {
            if unsafe { OpenClipboard(window) } != 0 {
                return Ok(Self { window });
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe {
            DestroyWindow(window);
        }
        Err("Clipboard is busy. Try again.".into())
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
            DestroyWindow(self.window);
        }
    }
}
fn format(name: &str) -> u32 {
    let name = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}
fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}
fn block(format: u32, limit: usize) -> Option<Vec<u8>> {
    // SAFETY: called only inside Board's clipboard lock; validate allocation before reading.
    unsafe {
        let h = GetClipboardData(format);
        if h.is_null() {
            return None;
        }
        let size = GlobalSize(h);
        if size == 0 || size > limit {
            return None;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(p.cast(), size).to_vec();
        GlobalUnlock(h);
        Some(data)
    }
}
fn read(sequence: u32) -> Result<Option<Content>, String> {
    let _board = Board::open()?;
    if unsafe { GetClipboardSequenceNumber() } != sequence {
        return Ok(None);
    }
    // Respect the standard exclusion markers emitted by cooperating password managers/apps.
    if available(format("ExcludeClipboardContentFromMonitorProcessing")) {
        return Ok(None);
    }
    let history = format("CanIncludeInClipboardHistory");
    if available(history)
        && block(history, 16).is_some_and(|b| b.len() >= 4 && b[..4] == [0, 0, 0, 0])
    {
        return Ok(None);
    }
    if available(15) {
        return Ok(None);
    } // File transfers stay in Files, never flatten cut/copy semantics.
    if available(CF_DIBV5) || available(CF_DIB) {
        let f = if available(CF_DIBV5) {
            CF_DIBV5
        } else {
            CF_DIB
        };
        if let Some(content) = block(f, MAX_IMAGE + 1024).and_then(|b| decode_dib(&b)) {
            return Ok(Some(content));
        }
    }
    if available(CF_TEXT) {
        if let Some(bytes) = block(CF_TEXT, MAX_TEXT * 2 + 2) {
            let units = bytes
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .take_while(|n| *n != 0)
                .collect::<Vec<_>>();
            let content = Content::Text(String::from_utf16_lossy(&units));
            if content.valid() {
                return Ok(Some(content));
            }
        }
    }
    Ok(None)
}
pub(super) fn decode_dib(bytes: &[u8]) -> Option<Content> {
    let u32_at = |i: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
    };
    let header = u32_at(0)? as usize;
    if !matches!(header, 40 | 52 | 56 | 108 | 124) || bytes.len() < header {
        return None;
    }
    let width = u32_at(4)? as i32;
    let signed_height = u32_at(8)? as i32;
    if width <= 0 || signed_height == 0 || width > 8192 || signed_height.unsigned_abs() > 8192 {
        return None;
    }
    if bytes.get(12..14)? != [1, 0] {
        return None;
    }
    let bits = u16::from_le_bytes(bytes.get(14..16)?.try_into().ok()?);
    let compression = u32_at(16)?;
    if !matches!(bits, 24 | 32) || !(compression == 0 || compression == 3 && bits == 32) {
        return None;
    }
    let mut offset = header;
    let mut alpha = false;
    if compression == 3 {
        let mask = if header == 40 {
            offset += 12;
            40
        } else {
            40
        };
        if u32_at(mask)? != 0xff0000 || u32_at(mask + 4)? != 0xff00 || u32_at(mask + 8)? != 0xff {
            return None;
        }
        if header >= 56 {
            let a = u32_at(52)?;
            if a != 0 && a != 0xff000000 {
                return None;
            }
            alpha = a != 0;
        }
    }
    let colors = u32_at(32)? as usize;
    if colors > 256 {
        return None;
    }
    offset = offset.checked_add(colors.checked_mul(4)?)?;
    let (w, h) = (width as usize, signed_height.unsigned_abs() as usize);
    let size = w.checked_mul(h)?.checked_mul(4)?;
    if size > MAX_IMAGE {
        return None;
    }
    let stride = (w.checked_mul(bits as usize)?).div_ceil(32) * 4;
    if offset.checked_add(stride.checked_mul(h)?)? > bytes.len() {
        return None;
    }
    let mut rgba = Vec::with_capacity(size);
    for y in 0..h {
        let source_y = if signed_height > 0 { h - 1 - y } else { y };
        for x in 0..w {
            let i = offset + source_y * stride + x * (bits as usize / 8);
            rgba.extend_from_slice(&[
                bytes[i + 2],
                bytes[i + 1],
                bytes[i],
                if alpha { bytes[i + 3] } else { 255 },
            ]);
        }
    }
    Some(Content::Image {
        width: w as u32,
        height: h as u32,
        rgba,
    })
}
fn encode_dib(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; 124];
    for (i, v) in [
        (0, 124),
        (4, width),
        (8, height),
        (16, 3),
        (20, rgba.len() as u32),
        (40, 0xff0000),
        (44, 0xff00),
        (48, 0xff),
        (52, 0xff000000),
        (56, 0x73524742),
    ] {
        bytes[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
    bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
    for y in (0..height as usize).rev() {
        for x in 0..width as usize {
            let i = (y * width as usize + x) * 4;
            bytes.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    bytes
}
fn write(content: &Content) -> Result<u32, String> {
    if !content.valid() {
        return Err("Invalid clipboard item.".into());
    }
    let (format, bytes) = match content {
        Content::Text(text) => (
            CF_TEXT,
            text.encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        ),
        Content::Image {
            width,
            height,
            rgba,
        } => (CF_DIBV5, encode_dib(*width, *height, rgba)),
    };
    // Allocate and fill before replacing clipboard. On success Windows owns the block.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if handle.is_null() {
            return Err("Not enough memory to copy.".into());
        }
        let p = GlobalLock(handle);
        if p.is_null() {
            GlobalFree(handle);
            return Err("Could not prepare clipboard.".into());
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
        GlobalUnlock(handle);
        let board = match Board::open() {
            Ok(b) => b,
            Err(e) => {
                GlobalFree(handle);
                return Err(e);
            }
        };
        if EmptyClipboard() == 0 || SetClipboardData(format, handle).is_null() {
            GlobalFree(handle);
            return Err("Windows refused the clipboard item.".into());
        }
        let sequence = GetClipboardSequenceNumber();
        drop(board);
        Ok(sequence)
    }
}
fn pins_path() -> Result<PathBuf, String> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Local app data is unavailable.")?)
            .join("DriverDoc")
            .join("clipboard-pins.dpapi"),
    )
}
fn crypt(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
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
            return Err("Windows could not encrypt or unlock pinned clipboard items.".into());
        }
        let data = if output.cbData as u64 <= DISK_LIMIT {
            Ok(std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec())
        } else {
            Err("Pinned clipboard data is too large.".into())
        };
        LocalFree(output.pbData.cast());
        data
    }
}
fn load_pins() -> Result<History, String> {
    let path = pins_path()?;
    if !path.exists() {
        return Ok(History::default());
    }
    if std::fs::metadata(&path)
        .map_err(|_| "Could not read pinned items.")?
        .len()
        > DISK_LIMIT
    {
        return Err("Pinned clipboard file is too large.".into());
    }
    use std::io::Read;
    let mut encrypted = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| "Could not read pinned items.")?
        .take(DISK_LIMIT + 1)
        .read_to_end(&mut encrypted)
        .map_err(|_| "Could not read pinned items.")?;
    if encrypted.len() as u64 > DISK_LIMIT {
        return Err("Pinned clipboard file is too large.".into());
    }
    decode_pins(&crypt(&encrypted, false)?)
        .ok_or_else(|| "Could not decode pinned clipboard items.".into())
}
fn save_pins(history: &History) -> Result<(), String> {
    let path = pins_path()?;
    let bytes = encode_pins(history);
    let encrypted = crypt(&bytes, true)?;
    std::fs::create_dir_all(path.parent().unwrap())
        .map_err(|_| "Could not create the pinned items folder.")?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, encrypted).map_err(|_| "Could not save pinned items.")?;
    let from = temp
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let to = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    // Atomic replacement retains the last successful pin set if a write fails.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(), to.as_ptr(), 1 | 8)
    } == 0
    {
        return Err("Could not replace saved pinned items.".into());
    }
    Ok(())
}
use std::os::windows::ffi::OsStrExt;
pub(super) fn run(rx: Receiver<Command>, tx: SyncSender<Update>, waker: Waker) {
    let (mut history, mut notice) = match load_pins() {
        Ok(h) => (h, None),
        Err(e) => (History::default(), Some(e)),
    };
    let mut cursor = CaptureCursor::default();
    let publish = |h: &History, capturing, notice| {
        let result = tx.send(Update {
            entries: h.entries.clone(),
            capturing,
            notice,
        });
        waker();
        result.is_ok()
    };
    if !publish(&history, cursor.enabled, notice.take()) {
        return;
    }
    loop {
        let mut changed = false;
        match rx.recv_timeout(if cursor.enabled {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(60)
        }) {
            Ok(Command::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::Capture(on)) => {
                cursor.set(on, unsafe { GetClipboardSequenceNumber() });
                changed = true;
            }
            Ok(Command::Copy(id)) => {
                if let Some(e) = history.entries.iter().find(|e| e.id == id) {
                    match write(&e.content) {
                        Ok(s) => {
                            cursor.acknowledge(s);
                            notice = Some("Copied. Paste wherever you need it.".into());
                        }
                        Err(e) => notice = Some(e),
                    }
                }
                changed = true;
            }
            Ok(command) => {
                let previous = history.entries.clone();
                let touches_pins = match command {
                    Command::Pin(id) => {
                        if let Some(e) = history.entries.iter_mut().find(|e| e.id == id) {
                            let e = Arc::make_mut(e);
                            e.pinned = !e.pinned;
                            true
                        } else {
                            false
                        }
                    }
                    Command::Remove(id) => {
                        let pinned = history.entries.iter().any(|e| e.id == id && e.pinned);
                        history.entries.retain(|e| e.id != id);
                        pinned
                    }
                    Command::Clear => {
                        history.entries.retain(|e| e.pinned);
                        false
                    }
                    _ => false,
                };
                if touches_pins {
                    if let Err(e) = save_pins(&history) {
                        history.entries = previous;
                        notice = Some(e);
                    }
                }
                changed = true;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        changed |= history.prune(now());
        if cursor.enabled {
            let current = unsafe { GetClipboardSequenceNumber() };
            if cursor.needs_read(current) {
                match read(current) {
                    Ok(content) => {
                        cursor.acknowledge(current);
                        if let Some(content) = content {
                            if !history.insert(content, now()) {
                                notice=Some("History is full of pinned items. Unpin or remove one to keep new copies.".into());
                            }
                            changed = true;
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        if changed && !publish(&history, cursor.enabled, notice.take()) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_round_trip_preserves_orientation_and_alpha_and_rejects_bad_headers() {
        let rgba = vec![255, 0, 0, 128, 0, 255, 0, 255, 0, 0, 255, 0, 1, 2, 3, 255];
        let bytes = encode_dib(2, 2, &rgba);
        assert_eq!(
            decode_dib(&bytes),
            Some(Content::Image {
                width: 2,
                height: 2,
                rgba
            })
        );
        for len in 0..bytes.len() {
            assert!(decode_dib(&bytes[..len]).is_none());
        }
        let mut invalid = bytes.clone();
        invalid[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_dib(&invalid).is_none());
        let mut invalid = bytes;
        invalid[40..44].copy_from_slice(&123u32.to_le_bytes());
        assert!(decode_dib(&invalid).is_none());
        let mut rgb = vec![0u8; 44];
        rgb[0..4].copy_from_slice(&40u32.to_le_bytes());
        rgb[4..8].copy_from_slice(&1i32.to_le_bytes());
        rgb[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        rgb[12] = 1;
        rgb[14] = 24;
        rgb[40..44].copy_from_slice(&[3, 2, 1, 0]);
        assert_eq!(
            decode_dib(&rgb),
            Some(Content::Image {
                width: 1,
                height: 1,
                rgba: vec![1, 2, 3, 255]
            })
        );
    }
    #[test]
    fn windows_account_encryption_round_trips_synthetic_data_without_clipboard_or_disk() {
        let data = b"synthetic clipboard fixture, not a real clipboard read";
        let encrypted = crypt(data, true).unwrap();
        assert_ne!(&encrypted, data);
        assert_eq!(crypt(&encrypted, false).unwrap(), data);
        assert!(crypt(b"not protected data", false).is_err());
    }
}
