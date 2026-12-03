use rune::{Waker, WindowHandle};
use std::{cell::RefCell, path::PathBuf};
thread_local! {static WINDOW:RefCell<Option<WindowHandle>>=const{RefCell::new(None)};}
pub fn bind_window(window: &WindowHandle) {
    WINDOW.with(|w| *w.borrow_mut() = Some(window.clone()));
}
pub fn available() -> bool {
    WINDOW.with(|w| w.borrow().is_some())
}
pub struct Canvas {
    host: nook_canvas::Canvas,
}
impl Canvas {
    pub fn new(rect: [f32; 4], waker: Waker) -> Result<Self, String> {
        let root = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("DriverDoc").join("Excalidraw"))
            .ok_or("Local app data is unavailable.")?;
        let host = WINDOW.with(|w| {
            let borrow = w.borrow();
            let window = borrow
                .as_ref()
                .ok_or("Native window is unavailable.".to_string())?;
            window.with_raw_handle(|raw| nook_canvas::Canvas::new(&raw, rect, waker, root))?
        })?;
        Ok(Self { host })
    }
    pub fn bounds(&self, rect: [f32; 4]) -> Result<(), String> {
        self.host.bounds(rect)
    }
    pub fn visible(&self, value: bool) -> Result<(), String> {
        self.host.visible(value)
    }
    pub fn flush(&self) -> Result<(), String> {
        self.host.flush()
    }
    pub fn events(&self) -> Vec<String> {
        self.host.events()
    }
}
