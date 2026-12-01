//! CF_HDROP plus Preferred DropEffect, so other Windows apps understand cut/copy.
use super::{Action, Clipboard, PathBuf};
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND},
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};
const FILES: u32 = 15; // CF_HDROP
const LIMIT: usize = 1024 * 1024;
struct Board {
    window: HWND,
}
impl Board {
    fn open() -> Result<Self, String> {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        // SAFETY: a built-in class and a message-only window, owned by this worker.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            return Err("Could not create a file-clipboard owner.".into());
        }
        for _ in 0..5 {
            if unsafe { OpenClipboard(window) } != 0 {
                return Ok(Self { window });
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe {
            DestroyWindow(window);
        }
        Err("The clipboard is busy. Try again.".into())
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
struct Block(HGLOBAL);
impl Block {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        // SAFETY: clipboard payloads require movable global memory. Copy before unlocking.
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len());
            if handle.is_null() {
                return Err("Not enough memory for the file clipboard.".into());
            }
            let block = Self(handle);
            let pointer = GlobalLock(handle);
            if pointer.is_null() {
                return Err("Could not lock the file clipboard buffer.".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast(), bytes.len());
            GlobalUnlock(handle);
            Ok(block)
        }
    }
    fn publish(&mut self, format: u32) -> Result<(), String> {
        if unsafe { SetClipboardData(format, self.0) }.is_null() {
            return Err("Windows refused the file clipboard data.".into());
        }
        self.0 = std::ptr::null_mut();
        Ok(()) // OS now owns the allocation.
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
fn effect_format() -> Result<u32, String> {
    let name = "Preferred DropEffect\0".encode_utf16().collect::<Vec<_>>();
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    if format == 0 {
        Err("File clipboard format registration failed.".into())
    } else {
        Ok(format)
    }
}
fn encode(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    if paths.is_empty() || paths.len() > super::super::MAX_SOURCES {
        return Err("Choose 1–256 files or folders.".into());
    }
    let mut bytes = vec![0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
    for path in paths {
        if !path.is_absolute() {
            return Err("Only absolute file paths can be copied.".into());
        }
        for value in path.as_os_str().encode_wide() {
            if value == 0 {
                return Err("Invalid clipboard path.".into());
            }
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        if bytes.len() > LIMIT - 2 {
            return Err("File clipboard paths are too large.".into());
        }
    }
    bytes.extend_from_slice(&[0, 0]);
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    if bytes.len() < 22 || bytes.len() > LIMIT {
        return Err("Invalid file clipboard size.".into());
    }
    let offset = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let wide = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
    if wide == 0 || offset < 20 || offset > bytes.len() - 2 || offset % 2 != 0 {
        return Err("Unsupported file clipboard format.".into());
    }
    let text = bytes[offset..]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect::<Vec<_>>();
    let mut paths = Vec::new();
    let mut start = 0;
    for i in 0..text.len() {
        if text[i] != 0 {
            continue;
        }
        if i == start {
            return if paths.is_empty() {
                Err("The clipboard has no files.".into())
            } else {
                Ok(paths)
            };
        }
        let path = PathBuf::from(OsString::from_wide(&text[start..i]));
        if !path.is_absolute() {
            return Err("The file clipboard contains a relative path.".into());
        }
        paths.push(path);
        if paths.len() > super::super::MAX_SOURCES {
            return Err("Paste supports up to 256 items at once.".into());
        }
        start = i + 1;
    }
    Err("The file clipboard is not terminated correctly.".into())
}
fn read_block(format: u32) -> Result<Vec<u8>, String> {
    // SAFETY: clipboard is open for this thread; read only inside GlobalSize, then unlock.
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return Err("The clipboard has no files to paste.".into());
        }
        let size = GlobalSize(handle);
        if size == 0 || size > LIMIT {
            return Err("Invalid file clipboard size.".into());
        }
        let pointer = GlobalLock(handle);
        if pointer.is_null() {
            return Err("Could not read file clipboard.".into());
        }
        let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), size).to_vec();
        GlobalUnlock(handle);
        Ok(bytes)
    }
}
pub fn write_clipboard(paths: &[PathBuf], action: Action) -> Result<u32, String> {
    let payload = encode(paths)?;
    let mut files = Block::new(&payload)?;
    let mut effect = Block::new(&(if action == Action::Move { 2u32 } else { 1u32 }).to_le_bytes())?;
    let format = effect_format()?;
    let _board = Board::open()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("Could not replace the clipboard.".into());
    }
    effect.publish(format)?;
    if let Err(e) = files.publish(FILES) {
        unsafe {
            EmptyClipboard();
        }
        return Err(e);
    }
    Ok(unsafe { GetClipboardSequenceNumber() })
}
pub fn read_clipboard() -> Result<Clipboard, String> {
    let format = effect_format()?;
    let _board = Board::open()?;
    let sources = decode(&read_block(FILES)?)?;
    let action = read_block(format)
        .ok()
        .filter(|b| b.len() >= 4)
        .map(|b| u32::from_le_bytes(b[0..4].try_into().unwrap()))
        .filter(|effect| *effect == 2)
        .map_or(Action::Copy, |_| Action::Move);
    Ok(Clipboard {
        sources,
        action,
        sequence: unsafe { GetClipboardSequenceNumber() },
    })
}
pub fn clear_clipboard_if_unchanged(sequence: u32) -> Result<(), String> {
    let _board = Board::open()?;
    if unsafe { GetClipboardSequenceNumber() } == sequence {
        unsafe {
            EmptyClipboard();
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_clipboard_codec_bounds_and_unicode_round_trip() {
        let paths = vec![
            PathBuf::from("C:\\Notes\\你好 🦀.txt"),
            PathBuf::from("D:\\Other"),
        ];
        assert_eq!(decode(&encode(&paths).unwrap()).unwrap(), paths);
        assert!(decode(&[0; 20]).is_err());
        let mut malformed = encode(&paths).unwrap();
        malformed[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&malformed).is_err());
        assert!(encode(&[PathBuf::from("relative")]).is_err());
        assert!(encode(&vec![PathBuf::from("C:\\file"); 257]).is_err());
    }
}
