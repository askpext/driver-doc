//! Real Excalidraw in a lazy child WebView. The native shell never receives scene contents.
use rune::Waker;
#[cfg(all(windows, feature = "canvas"))]
mod native;
#[cfg(all(windows, feature = "canvas"))]
pub use native::bind_window;
#[cfg(not(all(windows, feature = "canvas")))]
pub fn bind_window(_: &rune::WindowHandle) {}
#[derive(Default)]
pub struct Drawing {
    pub notice: Option<String>,
    pub ready: bool,
    pub dirty: bool,
    pub saving: bool,
    pub confirm_discard: bool,
    pub rect: [f32; 4],
    desired: bool,
    #[cfg(all(windows, feature = "canvas"))]
    quitting: bool,
    #[cfg(all(windows, feature = "canvas"))]
    native: Option<native::Canvas>,
}
impl Drawing {
    pub fn status(&self) -> &'static str {
        if self.notice.is_some() {
            "Save / canvas needs attention"
        } else if self.saving {
            "Saving before closing…"
        } else if self.dirty {
            "Saving locally…"
        } else if self.ready {
            "Saved on this PC"
        } else {
            "Opening your canvas…"
        }
    }
    pub fn place(&mut self, rect: [f32; 4], waker: Option<Waker>) {
        self.rect = rect;
        self.desired = true;
        if rect[2] < 1.0 || rect[3] < 1.0 {
            return;
        }
        #[cfg(all(windows, feature = "canvas"))]
        {
            if self.native.is_none() && self.notice.is_none() && native::available() {
                if let Some(w) = waker {
                    match native::Canvas::new(rect, w) {
                        Ok(c) => self.native = Some(c),
                        Err(e) => {
                            self.notice = Some(format!(
                                "Could not start Excalidraw: {e}. Windows WebView2 Runtime is required."
                            ))
                        }
                    }
                }
            }
            if let Some(c) = &self.native {
                let _ = c.bounds(rect);
                let _ = c.visible(true);
            }
        }
        #[cfg(not(all(windows, feature = "canvas")))]
        {
            let _ = waker;
            self.notice = Some("This build does not include the Windows canvas host. The normal build includes the canvas feature.".into());
        }
    }
    pub fn leave(&mut self) {
        self.desired = false;
        #[cfg(all(windows, feature = "canvas"))]
        if let Some(c) = &self.native {
            let _ = c.visible(false);
            if self.ready {
                self.saving = true;
                if let Err(e) = c.flush() {
                    self.notice = Some(e);
                }
            } else {
                self.native = None;
                self.ready = false;
            }
        }
    }
    pub fn visibility(&self, visible: bool) {
        #[cfg(not(all(windows, feature = "canvas")))]
        let _ = visible;
        #[cfg(all(windows, feature = "canvas"))]
        if let Some(c) = &self.native {
            let _ = c.visible(visible && self.desired);
        }
    }
    pub fn request_close(&mut self) -> bool {
        #[cfg(all(windows, feature = "canvas"))]
        if let Some(c) = &self.native {
            if self.ready {
                if self.notice.is_some() {
                    self.confirm_discard = true;
                    return true;
                }
                self.quitting = true;
                self.saving = true;
                if let Err(e) = c.flush() {
                    self.notice = Some(e);
                    self.quitting = false;
                }
                return true;
            }
        }
        false
    }
    pub fn poll(&mut self, tx: &mut rune::Tx) -> bool {
        #[cfg(all(windows, feature = "canvas"))]
        {
            let events = self.native.as_ref().map(|c| c.events()).unwrap_or_default();
            let changed = !events.is_empty();
            for event in events {
                match event.as_str() {
                    "ready" => self.ready = true,
                    "dirty" => self.dirty = true,
                    "saved" => {
                        self.dirty = false;
                        self.notice = None;
                        self.confirm_discard = false;
                    }
                    "close-ready" => {
                        self.saving = false;
                        self.dirty = false;
                        if self.quitting {
                            self.native = None;
                            self.ready = false;
                            tx.close_window();
                        } else if !self.desired {
                            self.native = None;
                            self.ready = false;
                        } else if let Some(c) = &self.native {
                            let _ = c.visible(true);
                        }
                    }
                    e => {
                        self.confirm_discard = self.quitting;
                        self.notice = Some(e.strip_prefix("error:").unwrap_or(e).to_string());
                        self.saving = false;
                        self.quitting = false;
                    }
                }
            }
            return changed;
        }
        #[cfg(not(all(windows, feature = "canvas")))]
        {
            let _ = tx;
            false
        }
    }
    pub fn retry(&mut self, waker: Option<Waker>) {
        self.notice = None;
        #[cfg(all(windows, feature = "canvas"))]
        if let Some(c) = &self.native {
            self.saving = true;
            let _ = c.flush();
            return;
        }
        self.place(self.rect, waker);
    }
    pub fn close(&mut self) {
        #[cfg(all(windows, feature = "canvas"))]
        {
            self.native = None;
        }
        self.ready = false;
        self.desired = false;
        self.confirm_discard = false;
        self.dirty = false;
        self.saving = false;
    }
}
