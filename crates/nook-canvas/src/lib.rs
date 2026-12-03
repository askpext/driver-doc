#![cfg(windows)]
#![deny(unsafe_code)]
#[cfg(test)]
#[allow(unsafe_code)]
mod native_tests;
use raw_window_handle::HasWindowHandle;
use std::io::Read;
use std::sync::Arc;
type Waker = Arc<dyn Fn() + Send + Sync>;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs::{File, OpenOptions},
    path::PathBuf,
    sync::{OnceLock, mpsc},
};
use wry::{
    Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    dpi::{LogicalPosition, LogicalSize},
};
static BUNDLE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/excalidraw/editor.bundle"
));
fn asset(path: &str) -> Option<&'static [u8]> {
    static INDEX: OnceLock<(usize, BTreeMap<String, [usize; 2]>)> = OnceLock::new();
    let (start, index) = INDEX.get_or_init(|| {
        assert_eq!(&BUNDLE[..8], b"NOOKDRAW");
        let n = u32::from_le_bytes(BUNDLE[8..12].try_into().unwrap()) as usize;
        (
            12 + n,
            serde_json::from_slice(&BUNDLE[12..12 + n]).expect("compiled canvas asset index"),
        )
    });
    let [offset, len] = *index.get(path)?;
    BUNDLE.get(start.checked_add(offset)?..start.checked_add(offset)?.checked_add(len)?)
}
fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}
fn bounds(rect: [f32; 4]) -> Rect {
    Rect {
        position: LogicalPosition::new(rect[0] as f64, rect[1] as f64).into(),
        size: LogicalSize::new(rect[2] as f64, rect[3] as f64).into(),
    }
}
pub struct Canvas {
    view: WebView,
    _context: WebContext,
    _lock: File,
    receive: mpsc::Receiver<String>,
}
impl Canvas {
    pub fn new(
        parent: &impl HasWindowHandle,
        rect: [f32; 4],
        waker: Waker,
        root: PathBuf,
    ) -> Result<Self, String> {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .share_mode(0)
            .open(root.join("canvas.lock"))
            .map_err(|_| {
                "The canvas is open in another Nook window. Close it there first.".to_string()
            })?;
        let mut context = WebContext::new(Some(root.join("WebView")));
        let (send, receive) = mpsc::sync_channel(32);
        let builder=WebViewBuilder::new_with_web_context(&mut context)
            .with_https_scheme(true).with_url("nookdraw://localhost/index.html")
            .with_bounds(bounds(rect)).with_background_color((17,25,28,255))
            .with_navigation_handler(|url|{#[cfg(test)] eprintln!("Canvas navigation: {url}");url.starts_with("https://nookdraw.localhost/")||url.starts_with("nookdraw://localhost/")})
            .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
            .with_custom_protocol("nookdraw".into(),|_,request|{
                let path=request.uri().path();
                let response=wry::http::Response::builder().header("Content-Type",mime(path)).header("X-Content-Type-Options","nosniff").header("Content-Security-Policy","default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; worker-src 'self' blob:; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'");
                // WebView2's synthetic protocol responses do not decode HTTP gzip.
                if let Some(bytes)=asset(path){let mut decoded=Vec::new();match flate2::read::GzDecoder::new(bytes).take(32*1024*1024+1).read_to_end(&mut decoded){Ok(_)if decoded.len()<=32*1024*1024=>response.body(Cow::Owned(decoded)).unwrap(),_=>response.status(500).body(Cow::Borrowed(&b"Canvas asset could not be decoded"[..])).unwrap()}}else{response.status(404).body(Cow::Borrowed(&b"Not found"[..])).unwrap()}
            })
            .with_ipc_handler(move|request|{
                #[cfg(test)] eprintln!("Canvas IPC: {} {}",request.uri(),request.body());
                if request.body().len()>4096||!request.uri().to_string().starts_with("https://nookdraw.localhost/"){return;}
                let Ok(value)=serde_json::from_str::<serde_json::Value>(request.body())else{return;};
                let event=match value["type"].as_str().unwrap_or(""){t@("ready"|"dirty"|"saved"|"close-ready")=>t.to_string(),"save-error"=>format!("error:{}",value["message"].as_str().unwrap_or("The canvas could not be saved.").chars().take(600).collect::<String>()),_=>return};
                if send.try_send(event).is_ok(){waker();}
            });
        let view = builder.build_as_child(parent).map_err(|e| e.to_string())?;
        Ok(Self {
            view,
            _context: context,
            _lock: lock,
            receive,
        })
    }
    pub fn bounds(&self, rect: [f32; 4]) -> Result<(), String> {
        self.view
            .set_bounds(bounds(rect))
            .map_err(|e| e.to_string())
    }
    pub fn visible(&self, value: bool) -> Result<(), String> {
        self.view.set_visible(value).map_err(|e| e.to_string())
    }
    pub fn flush(&self) -> Result<(), String> {
        self.view
            .evaluate_script(
                "window.__nookCloseRequested=true;if(window.nookFlush)window.nookFlush();",
            )
            .map_err(|e| e.to_string())
    }
    pub fn events(&self) -> Vec<String> {
        self.receive.try_iter().take(32).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_bundle_routes_only_known_assets() {
        assert!(asset("/index.html").is_some());
        assert!(asset("/app.js").is_some());
        assert!(asset("/../../Cargo.toml").is_none());
        assert!(asset("/missing").is_none());
        assert_eq!(mime("/app.js"), "text/javascript; charset=utf-8");
    }
}
