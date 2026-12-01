//! Small bounded icon extraction. No thumbnail index or application code is run.
use super::{PathBuf, expand};
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{
        Shell::ExtractIconExW,
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
    },
};
pub fn extract(value: &str) -> Option<Vec<u8>> {
    let value = expand(value).ok()?;
    let (path, index) = value
        .rsplit_once(',')
        .and_then(|(path, index)| {
            index
                .trim()
                .parse::<i32>()
                .ok()
                .map(|index| (path.trim(), index))
        })
        .unwrap_or((value.trim(), 0));
    let path = PathBuf::from(path.trim_matches('"'));
    if !path.is_absolute() || path.as_os_str().to_string_lossy().starts_with(r"\\") {
        return None;
    }
    let wide = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut icon = std::ptr::null_mut();
    if unsafe { ExtractIconExW(wide.as_ptr(), index, &mut icon, std::ptr::null_mut(), 1) } == 0
        || icon.is_null()
    {
        return None;
    }
    struct OwnedIcon(HICON);
    impl Drop for OwnedIcon {
        fn drop(&mut self) {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
    let icon = OwnedIcon(icon);
    let black = render(icon.0, 0)?;
    let white = render(icon.0, 255)?;
    let mut rgba = Vec::with_capacity(48 * 48 * 4);
    for (b, w) in black.chunks_exact(4).zip(white.chunks_exact(4)) {
        let difference = (0..3).map(|i| w[i].saturating_sub(b[i])).max().unwrap();
        let alpha = 255 - difference;
        for i in [2, 1, 0] {
            rgba.push(if alpha == 0 {
                0
            } else {
                ((b[i] as u32 * 255) / alpha as u32).min(255) as u8
            });
        }
        rgba.push(alpha);
    }
    Some(rgba)
}
fn render(icon: HICON, background: u8) -> Option<Vec<u8>> {
    // SAFETY: a private 48x48 top-down DIB is selected only into this private DC.
    // All GDI objects are restored/released before returning the copied bytes.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 48,
                biHeight: -48,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), 48 * 48 * 4);
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[background, background, background, 255]);
        }
        let drawn = DrawIconEx(dc, 0, 0, icon, 48, 48, 0, std::ptr::null_mut(), DI_NORMAL);
        GdiFlush();
        let result = if drawn != 0 {
            Some(std::slice::from_raw_parts(bits.cast::<u8>(), 48 * 48 * 4).to_vec())
        } else {
            None
        };
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        result
    }
}
