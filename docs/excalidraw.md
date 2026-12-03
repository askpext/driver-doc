# Excalidraw

The permanent **Excalidraw** sidebar button hosts the actual 0.18.1 editor as a Windows WebView2 child view inside Rune's shell. It follows the canvas area's logical bounds on resize/DPI changes. The default canvas and controls use Nook's dark palette.

Scripts, fonts, and notices are bundled into the executable; there is no CDN, local HTTP server, account, or cloud backend. External navigation, remote embeds, collaboration, AI, and optional Mermaid conversion are disabled. The bundler checks that the optional Mermaid parser and its dependency graph are excluded. npm can still report advisories in that unused upstream development dependency graph; those modules are not shipped in the editor bundle.

## Local data

One current board and one shape library are stored in IndexedDB under `%LOCALAPPDATA%\DriverDoc\Excalidraw\WebView`. This is unencrypted local browser-profile storage, separate from Notes; the directory also contains WebView cache files. A lock permits only one canvas per Nook data profile.

Changes coalesce for 350 ms before a strict local transaction. Unchanged pointer hover/selection does not serialize or write the scene. Leaving hides the view and requests a final save; the controller is released only after acknowledgment. Save failure preserves the last valid record and retains unsaved content for retry. Normal window close waits for acknowledgment or offers an explicit close-without-saving confirmation after failure. Force-killing the process can lose pending changes. WebView2 may retain shared processes briefly after controller release.

Limits: a 16 MiB serialized scene, 20,000 elements, and 128 image records; a 4 MiB, 128-item shape library. Invalid/over-limit replacements are rejected. Corrupt existing data is preserved rather than replaced by an empty scene. Export a `.excalidraw` file when you need a portable copy.

The canvas menu provides **Open**, **Save drawing**, PNG/SVG image export, and **About / licenses**. Downloads use WebView2's download handling; their location can differ from a standalone browser. This version does not add a board gallery. Canvas contents are redacted from Nook's initial CLI/MCP inspection, and drawing mutations are not exposed through its action allowlist.

Windows WebView2 Runtime is required for this section. Initialization failure shows an error and Retry; the other sections remain usable. Nook does not install the runtime automatically. No fixed RAM/CPU claim is made: an active browser canvas costs more than a native Rune page.

## Build checks

The default Cargo feature `canvas` includes the Windows host. The checked-in compressed `assets/excalidraw/editor.bundle` keeps a regular Rust build independent of Node. To regenerate and test the editor:

```powershell
npm ci --prefix web/excalidraw --ignore-scripts
npm test --prefix web/excalidraw
npm run build --prefix web/excalidraw
node web/excalidraw/browser-test.mjs
```

The browser smoke test uses an installed Edge/Chrome executable and an isolated context against a loopback fixture serving the same bundle. Set `NOOK_BROWSER` if Chromium is installed elsewhere. It checks real drawing, a committed local save, reload, and scene export; it does not use your browser profile or files.

The Windows host is isolated for smaller checks:

```powershell
cargo check --manifest-path crates/nook-canvas/Cargo.toml --locked -j 1 --target-dir target
cargo test --manifest-path crates/nook-canvas/Cargo.toml --locked -j 1 --target-dir target
cargo test --manifest-path crates/nook-canvas/Cargo.toml --locked -j 1 --target-dir target embedded_canvas_loads_offline_and_acknowledges_local_commit -- --ignored --nocapture
```

The explicit smoke test owns a hidden HWND and temporary profile. It checks real child-view loading, host-side gzip decoding, page-origin IPC, profile exclusivity, and a completed local save before close acknowledgment. WebView2's synthetic protocol does not decode gzip as an ordinary HTTP response does.

On a constrained machine, `cargo test --locked --no-default-features -j 1` checks core UI/logic without the browser host. That is **not** verification of the default application build. CI runs the default app tests, browser tests, and native host test. No check publishes a release.

## Sources

[Excalidraw integration](https://docs.excalidraw.com/docs/@excalidraw/excalidraw/integration), [initial data](https://docs.excalidraw.com/docs/@excalidraw/excalidraw/api/props/initialdata), installed 0.18.1 TypeScript definitions, and [Wry's child-view builder](https://docs.rs/wry/0.58.2/wry/struct.WebViewBuilder.html).

Component/font notices are accessible inside the editor and merged into `THIRD_PARTY_NOTICES.txt`. They retain the original licenses: [Excalidraw](https://github.com/excalidraw/excalidraw/tree/v0.18.1), [Cascadia](https://github.com/microsoft/cascadia-code), and [legacy Liberation](https://github.com/liberationfonts/liberation-1.7-fonts). Font metadata remains unchanged.
