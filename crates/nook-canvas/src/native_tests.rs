//! An explicit smoke test owns a hidden HWND and an isolated WebView profile.
use super::*;
use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::{
    num::NonZeroIsize,
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        LibraryLoader::GetModuleHandleW,
    },
    UI::WindowsAndMessaging::*,
};
struct Parent(HWND);
impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = Win32WindowHandle::new(NonZeroIsize::new(self.0 as isize).unwrap());
        // SAFETY: the test owns this live HWND until after Canvas has dropped.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}
impl Drop for Parent {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}
fn wait(canvas: &Canvas, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        unsafe {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for event in canvas.events() {
            assert!(!event.starts_with("error:"), "{event}");
            if event == expected {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _=canvas.view.evaluate_script_with_callback("JSON.stringify({url:location.href,ready:document.readyState,body:document.body?.innerText?.slice(0,800),html:document.documentElement?.outerHTML?.slice(0,800)})",|value|eprintln!("Canvas diagnostic: {value}"));
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        unsafe {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("Timed out waiting for native canvas event {expected}");
}
#[test]
#[ignore = "Explicit Windows WebView2 smoke test; creates only its own hidden window and temp profile"]
fn embedded_canvas_loads_offline_and_acknowledges_local_commit() {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    unsafe {
        assert!(CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED as u32) >= 0);
    }
    let _com = Com;
    let class: Vec<u16> = "NookCanvasSmoke\0".encode_utf16().collect();
    let parent = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let handle = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1000,
            760,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        assert!(!handle.is_null());
        Parent(handle)
    };
    let root = std::env::var_os("NOOK_CANVAS_SMOKE_PROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!(
                "nook-canvas-smoke-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
        });
    let canvas = Canvas::new(
        &parent,
        [0.0, 0.0, 900.0, 650.0],
        Arc::new(|| {}),
        root.clone(),
    )
    .unwrap();
    wait(&canvas, "ready");
    assert!(
        Canvas::new(
            &parent,
            [0.0, 0.0, 100.0, 100.0],
            Arc::new(|| {}),
            root.clone()
        )
        .is_err()
    );
    canvas.flush().unwrap();
    wait(&canvas, "close-ready");
    drop(canvas);
    drop(parent);
    // WebView2 can briefly retain profile handles after the controller closes.
    let canonical = root.canonicalize().unwrap();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    assert!(canonical.starts_with(&temp));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("nook-canvas-smoke-")
    );
    let _ = std::fs::remove_dir_all(&canonical);
}
